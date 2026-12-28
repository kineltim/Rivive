//! Opt-in local console input. Never open a pre-existing endpoint.
use super::*;
use rustix::fs::{self, AtFlags, Mode, OFlags};
use std::{
    fs::File,
    io::{ErrorKind, Read},
    os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt},
    path::Path,
};

struct Pipe {
    dir: File,
    name: String,
    reader: File,
    pending: Vec<u8>,
    discard: bool,
}

impl Pipe {
    fn open(root: &Path, name: &str) -> Result<Self> {
        ensure!(
            !name.is_empty()
                && name.len() < 128
                && !name.starts_with('.')
                && !name.contains('/')
                && !name.chars().any(char::is_control),
            "expected a file name in the Rivive config pipes directory"
        );
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(root)?;
        let dir = File::from(fs::open(
            root,
            OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?);
        let meta = dir.metadata()?;
        ensure!(
            meta.mode() & 0o077 == 0 && meta.uid() == rustix::process::geteuid().as_raw(),
            "unsafe console pipe directory"
        );
        fs::mkfifoat(&dir, name, Mode::RUSR | Mode::WUSR)?;
        let reader = File::from(fs::openat(
            &dir,
            name,
            OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )?);
        ensure!(
            reader.metadata()?.file_type().is_fifo(),
            "invalid console pipe"
        );
        Ok(Self {
            dir,
            name: name.into(),
            reader,
            pending: Vec::new(),
            discard: false,
        })
    }

    fn read(&mut self) -> Result<Vec<String>> {
        let mut bytes = [0; 8192];
        let len = match self.reader.read(&mut bytes) {
            Ok(n) => n,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                return Ok(vec![]);
            }
            Err(e) => return Err(e.into()),
        };
        let mut lines = vec![];
        for &b in &bytes[..len] {
            if b == b'\n' {
                if !self.discard
                    && let Ok(line) = std::str::from_utf8(&self.pending)
                    && !line.trim().is_empty()
                {
                    lines.push(line.trim().to_owned());
                }
                self.discard = false;
                self.pending.clear();
            } else if b == 0 || self.pending.len() >= 8192 {
                self.discard = true;
            } else if !self.discard {
                self.pending.push(b);
            }
        }
        Ok(lines)
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        if let Ok(stat) = fs::statat(&self.dir, self.name.as_str(), AtFlags::SYMLINK_NOFOLLOW)
            && let Ok(meta) = self.reader.metadata()
            && stat.st_ino == meta.ino()
            && stat.st_dev == meta.dev()
        {
            let _ = fs::unlinkat(&self.dir, self.name.as_str(), AtFlags::empty());
        }
    }
}

#[derive(Default)]
pub(super) struct Input(Option<Pipe>);

impl Console {
    pub(in crate::desktop) fn input_fifo(&self) -> &str {
        self.fifo.0.as_ref().map_or("", |pipe| &pipe.name)
    }
    pub(in crate::desktop) fn set_input_fifo(&mut self, name: &str) -> Result<()> {
        if name != self.input_fifo() {
            self.fifo.0 = if name.is_empty() {
                None
            } else {
                let path = prefs::path().ok_or_else(|| anyhow::anyhow!("no config directory"))?;
                Some(Pipe::open(&path.with_file_name("pipes"), name)?)
            };
        }
        Ok(())
    }
}

impl App {
    pub(in crate::desktop) fn poll_input_fifo(&mut self) {
        let Some(pipe) = &mut self.console.fifo.0 else {
            return;
        };
        match pipe.read() {
            Ok(lines) => {
                for line in lines {
                    if let Err(e) = self.local_line(&line) {
                        self.console.error(e.to_string());
                    }
                    if self.console.quit || self.console.fifo.0.is_none() {
                        break;
                    }
                }
            }
            Err(e) => {
                self.console.fifo.0 = None;
                self.console.error(e.to_string());
            }
        }
    }
}

#[test]
fn fifo_is_private_nonblocking_and_preserves_replacements() -> Result<()> {
    use std::{fs, io::Write};
    let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let path = root.join("commands");
    assert!(Pipe::open(&root, "../commands").is_err());
    let mut pipe = Pipe::open(&root, "commands")?;
    assert!(Pipe::open(&root, "commands").is_err());
    assert!(pipe.read()?.is_empty());
    let mut sender = File::options().write(true).open(&path)?;
    sender.write_all(b"player_na")?;
    assert!(pipe.read()?.is_empty());
    sender.write_all("me Тест\r\nstatus\n".as_bytes())?;
    assert_eq!(pipe.read()?, ["player_name Тест", "status"]);
    fs::remove_file(&path)?;
    fs::write(&path, "keep")?;
    drop(pipe);
    assert_eq!(fs::read_to_string(&path)?, "keep");
    fs::remove_file(&path)?;
    drop(Pipe::open(&root, "commands")?);
    assert!(!path.exists());
    fs::remove_dir(root)?;
    Ok(())
}
