//! File actions apply to the recording or directory shown in the confirmation.
use super::*;
use crate::desktop::ui::dialog;
use anyhow::ensure;

pub(super) struct Dialog {
    folder: bool,
    read_only: bool,
    path: PathBuf,
    modified: std::time::SystemTime,
    size: u64,
    rename: bool,
    name: String,
    selected: bool,
    error: String,
}
impl Dialog {
    pub fn new(entry: &Entry, rename: bool) -> Self {
        Self {
            folder: entry.folder,
            read_only: entry.ddnet.is_some(),
            path: entry.path.clone(),
            modified: entry.modified,
            size: entry.size,
            rename,
            name: entry.name.clone(),
            selected: false,
            error: String::new(),
        }
    }
    fn apply(&self) -> Result<Option<PathBuf>> {
        ensure!(!self.read_only, "DDNet demos are read-only");
        let meta = self.path.symlink_metadata()?;
        ensure!(
            (if self.folder {
                meta.is_dir()
            } else {
                meta.is_file()
            }) && meta.modified()? == self.modified
                && meta.len() == self.size,
            "Entry changed, refresh with F5"
        );
        if !self.rename {
            if self.folder {
                fs::remove_dir(&self.path)?;
            } else {
                fs::remove_file(&self.path)?;
            }
            return Ok(None);
        }
        let name = self.name.trim();
        let name = if !self.folder && name.to_ascii_lowercase().ends_with(".demo") {
            name[..name.len() - 5].trim()
        } else {
            name
        };
        ensure!(
            !name.is_empty()
                && name.len() <= 180
                && !matches!(name, "." | "..")
                && !name.contains(['/', '\\', ':'])
                && !name.chars().any(char::is_control),
            "Invalid name"
        );
        let destination = self.path.with_file_name(if self.folder {
            name.to_owned()
        } else {
            format!("{name}.demo")
        });
        if destination != self.path && self.folder {
            #[cfg(target_os = "linux")]
            {
                use rustix::fs::{CWD, RenameFlags, renameat_with};
                renameat_with(CWD, &self.path, CWD, &destination, RenameFlags::NOREPLACE)?;
            }
            #[cfg(not(target_os = "linux"))]
            {
                ensure!(
                    destination
                        .symlink_metadata()
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
                    "Destination already exists"
                );
                fs::rename(&self.path, &destination)?;
            }
        } else if destination != self.path {
            // Creating a link fails if the destination already exists, including symlinks.
            fs::hard_link(&self.path, &destination)?;
            fs::remove_file(&self.path)?;
        }
        Ok(Some(destination))
    }
    pub fn show(&mut self, c: &Canvas, app: &App, mouse: Vec2) -> Option<Option<PathBuf>> {
        let k = &app.keys;
        let tr = language(app.locale);
        let label = match (self.folder, self.rename) {
            (true, true) => tr("Rename folder", "Переименовать папку"),
            (true, false) => tr("Delete folder", "Удалить папку"),
            (false, true) => tr("Rename demo", "Переименовать демо"),
            (false, false) => tr("Delete demo", "Удалить демо"),
        };
        dialog::frame(c, label, BLACK.with_alpha(0.5));
        if self.rename {
            k.edit(&mut self.name, 185, &mut self.selected);
            c.outlined(tr("New name:", "Новое имя:"), 200., 397., 22, WHITE);
            c.rounded(Rect::new(368., 374., 456., 29.), 4., WHITE.with_alpha(0.4));
            if !k.draw_ime_tail(c, &self.name, self.selected, (372., 395., 447.), 15) {
                let (line, offset) = c.visible_input(&self.name, self.name.len(), 15, 447.);
                if self.selected {
                    c.draw_rectangle(372., 378., offset, 21., BLUE);
                } else if c.start.elapsed().as_millis() % 1000 < 650 {
                    c.draw_rectangle(372. + offset, 378., 1., 21., WHITE);
                }
                c.outlined(line, 372., 395., 15, WHITE);
            }
        } else {
            let file = self.path.file_name().unwrap_or_default().to_string_lossy();
            let msg = if self.folder && app.locale.is_russian() {
                format!("Вы уверены, что хотите удалить папку '{file}'?")
            } else if self.folder {
                format!("Are you sure that you want to delete the folder '{file}'?")
            } else if app.locale.is_russian() {
                format!("Вы уверены, что хотите удалить демо '{file}'?")
            } else {
                format!("Are you sure that you want to delete the demo '{file}'?")
            };
            let mut y = 290.;
            for line in chat::wrap(&msg, 714., |s| c.width(s, 23))
                .into_iter()
                .take(5)
            {
                c.outlined(line, 155., y, 23, WHITE);
                y += 23.;
            }
        }
        text(
            c,
            &fit(c, &self.error, 630., 16),
            155.,
            444.,
            16,
            Color::from_hex(0xffad97),
        );
        let choice = |area, label: &str| dialog::action(c, area, mouse, label) && k.clicked();
        if k.pressed(KeyCode::Escape)
            || choice(
                dialog::LEFT,
                if self.rename {
                    tr("Abort", "Отмена")
                } else {
                    tr("No", "Нет")
                },
            )
        {
            return Some(Some(self.path.clone()));
        }
        let confirm = if self.rename {
            tr("Ok", "Ок")
        } else {
            tr("Yes", "Да")
        };
        if k.enter() || choice(dialog::RIGHT, confirm) {
            match self.apply() {
                Ok(result) => return Some(result),
                Err(e) => self.error = e.to_string(),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn external_files_and_empty_folders_cannot_be_renamed_or_deleted() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("rivive-read-{}", uuid::Uuid::new_v4()));
        let external = dir.join("ddnet");
        fs::create_dir_all(external.join("empty"))?;
        fs::write(external.join("original.demo"), b"keep")?;
        let entries = combined(&dir.join("rivive"), Some(&external))?;
        assert_eq!(entries.len(), 2);
        for entry in &entries {
            let mut dialog = Dialog::new(entry, true);
            dialog.name = "renamed".into();
            assert!(dialog.apply().is_err());
            dialog.rename = false;
            assert!(dialog.apply().is_err());
        }
        assert!(external.join("empty").is_dir());
        assert_eq!(fs::read(external.join("original.demo"))?, b"keep");
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn folder_actions_preserve_contents_and_reject_collisions() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("rivive-folder-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(dir.join("a"))?;
        fs::create_dir(dir.join("b"))?;
        fs::write(dir.join("a/game.demo"), b"saved")?;
        let mut dialog = Dialog::new(&list(&dir)?[0], false);
        assert!(dialog.apply().is_err());
        dialog.rename = true;
        for invalid in ["b", "../outside", "..", "a/b", "a\\b", "D:dest"] {
            dialog.name = invalid.into();
            assert!(dialog.apply().is_err());
        }
        dialog.name = "runs.demo".into();
        assert_eq!(dialog.apply()?, Some(dir.join("runs.demo")));
        assert_eq!(fs::read(dir.join("runs.demo/game.demo"))?, b"saved");
        assert!(Dialog::new(&list(&dir)?[0], false).apply()?.is_none());
        assert!(!dir.join("b").exists());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn reject_replacements_escape_and_changed_recording() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("rivive-rename-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir)?;
        let path = dir.join("a.demo");
        fs::write(&path, b"source")?;
        fs::write(dir.join("b.demo"), b"existing")?;
        let mut dialog = Dialog::new(&list(&dir)?[0], true);
        for name in [
            "..",
            "../escape",
            "a/b",
            "a\\b",
            "b",
            "b.demo",
            ".demo",
            "\n",
        ] {
            dialog.name = name.into();
            assert!(dialog.apply().is_err(), "{name}");
        }
        assert_eq!(fs::read(dir.join("b.demo"))?, b"existing");
        assert_eq!(fs::read(&path)?, b"source");
        dialog.rename = false;
        fs::write(&path, b"replaced file")?;
        assert!(dialog.apply().is_err());
        assert_eq!(fs::read(path)?, b"replaced file");
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
