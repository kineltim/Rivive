//! Route client messages independently of prompt history and RCON input.
use super::*;
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Error = -2,
    Warn = -1,
    Info = 0,
    Debug = 1,
    Trace = 2,
}

impl Level {
    fn label(self) -> char {
        match self {
            Self::Error => 'E',
            Self::Warn => 'W',
            Self::Info => 'I',
            Self::Debug => 'D',
            Self::Trace => 'T',
        }
    }
}

#[derive(Default)]
pub(super) struct Output {
    name: String,
    file: Option<File>,
    terminal: bool,
    stdout_level: i32,
    file_level: i32,
    console_level: i32,
}

fn open(dir: &Path, name: &str, append: bool) -> Result<File> {
    fs::create_dir_all(dir)?;
    let path = dir.join(name);
    if let Ok(meta) = path.symlink_metadata() {
        ensure!(meta.is_file(), "log target is not a regular file");
    }
    let mut options = File::options();
    options.write(true).create(true).append(append);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file(), "invalid log file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(meta.nlink() == 1, "log target has multiple links");
    }
    if !append {
        file.set_len(0)?;
    }
    Ok(file)
}

impl Output {
    fn write(&mut self, level: Level, text: &str) -> std::io::Result<()> {
        let terminal = self.terminal && level as i32 <= self.stdout_level;
        let file = self.file.is_some() && level as i32 <= self.file_level;
        if !terminal && !file {
            return Ok(());
        }
        // Server strings and listed binds can contain control codes or secrets.
        let lower = text.to_ascii_lowercase();
        if text.starts_with("[chat/whisper]:")
            || remote::sensitive(text)
            || chat::contains_code(text)
            || [
                "password",
                "cl_timeout_seed",
                "/login ",
                "/register ",
                "/timeout ",
                "/save ",
                "/load ",
            ]
            .iter()
            .any(|key| lower.contains(key))
        {
            return Ok(());
        }
        let stamp = chrono::Local::now();
        for line in text.lines() {
            let clean: String = line.chars().filter(|c| !c.is_control()).collect();
            let entry = format!(
                "{} {} client: {clean}\n",
                stamp.format("%Y-%m-%d %H:%M:%S"),
                level.label()
            );
            if terminal {
                let _ = std::io::stdout().lock().write_all(entry.as_bytes());
            }
            if file && let Some(out) = &mut self.file {
                out.write_all(entry.as_bytes())?;
            }
        }
        Ok(())
    }
}

impl App {
    pub(in crate::desktop) fn sync_log_levels(&mut self) {
        let o = &self.options;
        crate::desktop::diagnostics::set_log_levels(o.dbg_gfx, o.dbg_http != 0);
        self.console.log.stdout_level = o.stdout_output_level;
        self.console.log.file_level = o.loglevel;
        self.console.log.console_level = o.console_output_level;
        self.remote.console.log.console_level = o.console_output_level;
    }
}

impl Console {
    pub(in crate::desktop) fn set_logfile(&mut self, name: &str) -> Result<()> {
        ensure!(
            name.is_empty()
                || (name.len() < 128
                    && !name.starts_with('.')
                    && !name.ends_with(['.', ' '])
                    && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
                    && !name.chars().any(char::is_control)
                    && matches!(
                        Path::new(name).extension().and_then(|v| v.to_str()),
                        Some("log" | "txt")
                    )),
            "logfile: use a .log or .txt filename inside logs/"
        );
        name.clone_into(&mut self.log.name);
        Ok(())
    }
    pub(in crate::desktop) fn logfile(&self) -> &str {
        &self.log.name
    }
    pub(in crate::desktop) fn start_logging(&mut self, append: bool) {
        self.log.terminal = true;
        if !self.log.name.is_empty() {
            match demos::directory()
                .and_then(|p| open(&p.with_file_name("logs"), &self.log.name, append))
            {
                Ok(file) => self.log.file = Some(file),
                Err(e) => self.error(format!("Cannot open logfile: {e}")),
            }
        }
    }
    pub(super) fn tracing(&self) -> bool {
        self.log.console_level == 2
            || self.log.terminal && self.log.stdout_level == 2
            || self.log.file.is_some() && self.log.file_level == 2
    }
    pub(super) fn message(&mut self, level: Level, line: String) {
        if let Err(e) = self.log.write(level, &line) {
            self.log.file = None;
            self.error(format!("Log write failed: {e}"));
        }
        if level as i32 <= self.log.console_level {
            let color = match level {
                Level::Error => Color::from_hex(0xffaf9b),
                Level::Warn => Color::from_hex(0xffda82),
                Level::Info => WHITE,
                _ => MUTED,
            };
            self.push(line, color);
        }
    }
    pub(in crate::desktop) fn warn(&mut self, line: &str) {
        self.message(Level::Warn, line.into());
    }
    pub(in crate::desktop) fn debug(&mut self, line: impl Into<String>) {
        self.message(Level::Debug, line.into());
    }
    pub(super) fn trace(&mut self, line: String) {
        self.message(Level::Trace, line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filter_and_rotate_without_exporting_secrets() -> Result<()> {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let mut a = super::super::tests::app();
        for invalid in [
            "../other.log",
            "settings.json",
            "/etc/test.txt",
            "test.log:stream",
            "a\\b.log",
        ] {
            assert!(a.console.set_logfile(invalid).is_err());
        }
        a.command("logfile \"game log.txt\"")?;
        a.command("console_output_level -2")?;
        a.command("loglevel 2")?;
        a.console.clear();
        let name = a.console.logfile().to_owned();
        a.console.log.file = Some(open(&dir, &name, false)?);
        a.command("echo hello")?;
        a.console.warn("slow");
        a.console.debug("connected");
        a.console.print("say /login secret");
        a.console.print("[chat/whisper]: ← Player: secret");
        a.command("password secret")?;
        a.console.error("lost".into());
        assert_eq!(a.console.lines.len(), 1);
        let path = dir.join(&name);
        let text = fs::read_to_string(&path)?;
        for tag in [
            "T client: command: echo",
            "I client: hello",
            "W client: slow",
            "D client: connected",
            "E client: lost",
        ] {
            assert!(text.contains(tag), "{text}");
        }
        assert!(!text.contains("secret"));
        a.console.log.file = Some(open(&dir, &name, true)?);
        a.command("toggle loglevel -3 2")?;
        a.console.error("hidden".into());
        assert!(!fs::read_to_string(&path)?.contains("hidden"));
        assert!(fs::read_to_string(&path)?.starts_with(&text));
        a.console.log.file = Some(open(&dir, &name, false)?);
        assert_eq!(path.metadata()?.len(), 0);
        a.command("reset logfile")?;
        assert!(a.console.logfile().is_empty());
        drop(a);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
