//! File actions always apply to the recording displayed in the confirmation.
use super::*;
use anyhow::ensure;

pub(super) struct Dialog {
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
            path: entry.path.clone(),
            modified: entry.modified,
            size: entry.size,
            rename,
            name: entry.name.clone(),
            selected: true,
            error: String::new(),
        }
    }
    fn apply(&self) -> Result<Option<PathBuf>> {
        let meta = self.path.symlink_metadata()?;
        ensure!(
            meta.is_file() && meta.modified()? == self.modified && meta.len() == self.size,
            "Recording changed, refresh with F5"
        );
        if !self.rename {
            fs::remove_file(&self.path)?;
            return Ok(None);
        }
        let name = self.name.trim();
        let name = if name.to_ascii_lowercase().ends_with(".demo") {
            name[..name.len() - 5].trim()
        } else {
            name
        };
        ensure!(
            !name.is_empty()
                && name.len() <= 180
                && !matches!(name, "." | "..")
                && !name.contains(['/', '\\'])
                && !name.chars().any(char::is_control),
            "Invalid recording name"
        );
        let destination = self.path.with_file_name(format!("{name}.demo"));
        if destination != self.path {
            // Creating a link fails if the destination already exists, including symlinks.
            fs::hard_link(&self.path, &destination)?;
            fs::remove_file(&self.path)?;
        }
        Ok(Some(destination))
    }
    pub fn show(&mut self, c: &Canvas, app: &App, mouse: Vec2) -> Option<Option<PathBuf>> {
        let k = &app.keys;
        let tr = language(app.ru);
        c.rounded(
            Rect::new(128., 192., 768., 336.),
            19.,
            BLACK.with_alpha(0.5),
        );
        let label = if self.rename {
            tr("Rename demo", "Переименовать демо")
        } else {
            tr("Delete demo", "Удалить демо")
        };
        c.outlined(label, 512. - c.width(label, 29) / 2., 241., 29, WHITE);
        if self.rename {
            k.edit(&mut self.name, 185, &mut self.selected);
            c.outlined(tr("New name:", "Новое имя:"), 200., 397., 22, WHITE);
            c.rounded(Rect::new(368., 374., 456., 29.), 4., WHITE.with_alpha(0.4));
            let (line, offset) = c.visible_input(&self.name, self.name.len(), 15, 447.);
            if self.selected {
                c.draw_rectangle(372., 378., offset, 21., BLUE);
            } else if c.start.elapsed().as_millis() % 1000 < 650 {
                c.draw_rectangle(372. + offset, 378., 1., 21., WHITE);
            }
            c.outlined(line, 372., 395., 15, WHITE);
        } else {
            let file = self.path.file_name().unwrap_or_default().to_string_lossy();
            let msg = if app.ru {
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
                y += 28.;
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
        let choice = |x, label: &str| {
            let area = Rect::new(x, 475., 240., 29.);
            let hot = area.contains(mouse);
            c.rounded(area, 5., WHITE.with_alpha(if hot { 0.75 } else { 0.5 }));
            c.outlined(label, x + 120. - c.width(label, 19) / 2., 497., 19, WHITE);
            hot && k.clicked()
        };
        if k.pressed(KeyCode::Escape)
            || choice(
                248.,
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
        if k.enter() || choice(536., confirm) {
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
