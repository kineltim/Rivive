use super::*;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

fn save_path() -> Result<PathBuf> {
    Ok(demos::directory()?.with_file_name("ddnet-saves.txt"))
}
fn journal(path: &Path, record: Option<&rivive::TeamSave>) -> Result<()> {
    fs::create_dir_all(path.parent().context("missing saves directory")?)?;
    let mut opts = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.create(true).append(true).open(path)?;
    if f.metadata()?.len() == 0 {
        f.write_all(b"Time,Players,Map,Code\n")?;
    }
    if let Some(save) = record {
        let time = chrono::Local::now();
        let quote = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        writeln!(
            f,
            "{},{},{},{}",
            time.format("%Y-%m-%d %H:%M:%S"),
            quote(&save.players),
            quote(&save.map),
            quote(&save.code)
        )?;
    }
    Ok(())
}
pub(in crate::desktop) fn open(target: impl AsRef<std::ffi::OsStr>) -> Result<()> {
    #[cfg(windows)]
    let launcher = "explorer.exe";
    #[cfg(not(windows))]
    let launcher = "xdg-open";
    let mut child = std::process::Command::new(launcher).arg(target).spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
pub(in crate::desktop) fn directory(path: PathBuf) -> Result<()> {
    fs::create_dir_all(&path)?;
    open(path)
}
impl App {
    pub(in crate::desktop) fn store_team_saves(&mut self) {
        for c in self
            .client
            .iter_mut()
            .chain(self.dummy.iter_mut().map(|d| &mut d.client))
        {
            while let Some(record) = c.take_team_save() {
                let now = Instant::now();
                if self.last_team_save.as_ref().is_some_and(|(t, prev)| {
                    now.duration_since(*t) < Duration::from_secs(2) && prev == &record
                }) {
                    continue;
                }
                let result = save_path().and_then(|p| journal(&p, Some(&record)));
                if let Err(e) = result {
                    self.console.error(format!("ddnet-saves.txt  {e}"));
                }
                self.last_team_save = Some((now, record));
            }
        }
    }
    pub(super) fn open_file(&self, i: usize) -> Result<()> {
        match i {
            0 => {
                let file = prefs::path().context("missing config directory")?;
                if !file.exists() {
                    prefs::Preferences::load().save(self)?;
                }
                open(file)
            }
            1 => {
                let path = save_path()?;
                journal(&path, None)?;
                open(path)
            }
            2 => directory(
                prefs::path()
                    .context("missing config directory")?
                    .parent()
                    .context("missing config directory")?
                    .to_owned(),
            ),
            _ => directory(demos::directory()?.with_file_name("skins")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn team_save_file_quotes_names_and_codes() -> Result<()> {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let path = dir.join("ddnet-saves.txt");
        let s = rivive::TeamSave {
            players: "A, B".into(),
            map: "Tee".into(),
            code: "Ni\"ce".into(),
        };
        journal(&path, None)?;
        journal(&path, Some(&s))?;
        let data = fs::read_to_string(&path)?;
        fs::remove_dir_all(dir)?;
        assert_eq!(data.lines().count(), 2);
        assert!(data.ends_with(",\"A, B\",\"Tee\",\"Ni\"\"ce\"\n"));
        Ok(())
    }
}
