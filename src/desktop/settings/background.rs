use super::*;
use anyhow::{bail, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

const CURRENT: &str = "%current%";

#[derive(Default)]
pub(in crate::desktop) struct Background {
    pub(in crate::desktop) name: String,
    scene: Option<Scene>,
    choices: Vec<String>,
    dirty: bool,
}

fn roots(maps: Option<&Path>) -> impl Iterator<Item = PathBuf> {
    editor::directory()
        .ok()
        .into_iter()
        .chain(maps.map(Path::to_owned))
}

fn valid(name: &str) -> bool {
    name.len() <= 500
        && !name.contains(['\\', ':'])
        && !name.chars().any(char::is_control)
        && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

impl Background {
    pub(in crate::desktop) fn select(&mut self, value: &str) -> Result<()> {
        let name = value.strip_suffix(".map").unwrap_or(value);
        ensure!(
            value.is_empty() || valid(name),
            "invalid background map name"
        );
        self.name = name.to_owned();
        self.dirty = true;
        Ok(())
    }

    fn scan(&mut self, maps: Option<&Path>) {
        self.choices = vec![String::new(), CURRENT.into()];
        for dir in roots(maps) {
            if let Ok(files) = fs::read_dir(dir) {
                for entry in files.flatten().take(10000) {
                    if entry.file_type().is_ok_and(|t| t.is_file())
                        && let Some(file) = entry.file_name().to_str()
                        && let Some(name) = file.strip_suffix(".map").filter(|n| valid(n))
                    {
                        self.choices.push(name.into());
                    }
                }
            }
        }
        if !self.name.is_empty() && self.name != CURRENT {
            self.choices.push(self.name.clone());
        }
        self.choices[2..].sort_unstable();
        self.choices.dedup();
    }

    pub(super) fn cycle(&mut self, maps: Option<&Path>, draft: &mut String, step: isize) {
        if self.choices.is_empty() || !self.choices.contains(draft) {
            self.scan(maps);
        }
        let current = self
            .choices
            .iter()
            .position(|name| name == draft)
            .unwrap_or_default();
        let next = (current as isize + step).rem_euclid(self.choices.len() as isize) as usize;
        draft.clone_from(&self.choices[next]);
    }

    pub(in crate::desktop) fn prepare(
        &mut self,
        canvas: &Canvas,
        maps: Option<&Path>,
    ) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        self.choices.clear();
        self.dirty = false;
        self.scene = None;
        if self.name.is_empty() || self.name == CURRENT {
            return Ok(());
        }
        for dir in roots(maps) {
            let file = dir.join(format!("{}.map", self.name));
            if !file.is_file() {
                continue;
            }
            ensure!(
                file.canonicalize()?.starts_with(dir.canonicalize()?),
                "invalid background path"
            );
            let scene = Scene::load(canvas, &editor::read(&file)?)?;
            ensure!(scene.has_art(), "background map has no artwork");
            self.scene = Some(scene);
            return Ok(());
        }
        bail!("background map not found  {}", self.name)
    }

    pub(in crate::desktop) fn scene<'a>(&'a self, current: Option<&'a Scene>) -> Option<&'a Scene> {
        if self.name == CURRENT {
            current
        } else {
            self.scene.as_ref()
        }
    }
}
