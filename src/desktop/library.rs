mod details;
mod files;
mod order;
use super::{
    ui::{MUTED, center, fit, text},
    *,
};
pub(super) use order::Options;
use rivive::demo::DemoHeader;
use std::{
    fs,
    path::{Path, PathBuf},
    thread::JoinHandle,
};
const ROWS: usize = 27;

struct Info {
    header: DemoHeader,
    markers: u32,
    sha: Option<[u8; 32]>,
}
impl Info {
    fn read(path: &Path) -> Result<Self> {
        let mut file = std::io::BufReader::new(fs::File::open(path)?);
        let meta = rivive::demo::DemoMetadata::read(&mut file)?;
        Ok(Self {
            header: meta.header,
            markers: meta.markers.len() as u32,
            sha: meta.sha,
        })
    }
}
struct Entry {
    folder: bool,
    path: PathBuf,
    // DDNet entries keep the real read path and a second path in the
    // merged tree for navigation. Only Rivive entries can be edited.
    ddnet: Option<PathBuf>,
    name: String,
    auto: bool,
    race: bool,
    filename: String,
    loaded: bool,
    info: Option<Info>,
    search: String,
    modified: std::time::SystemTime,
    date: String,
    size: u64,
}
impl Entry {
    fn location(&self) -> &Path {
        self.ddnet.as_deref().unwrap_or(&self.path)
    }
}

fn combined(root: &Path, other: Option<&Path>) -> Result<Vec<Entry>> {
    let mut entries = list(root)?;
    let Some(other) = other else {
        return Ok(entries);
    };
    let folders: std::collections::HashSet<_> = entries
        .iter()
        .filter(|e| e.folder)
        .map(|e| e.path.as_path())
        .collect();
    let mut external = match list(other) {
        Ok(items) => items,
        Err(e) => {
            eprintln!("DDNet demos: {e:#}");
            return Ok(entries);
        }
    };
    external.retain_mut(|e| {
        let location = root.join(e.path.strip_prefix(other).unwrap());
        if e.folder && folders.contains(location.as_path()) {
            return false;
        }
        e.ddnet = Some(location);
        e.name.insert_str(0, "[DDNet] ");
        e.search.push_str(" ddnet");
        true
    });
    entries.extend(external);
    Ok(entries)
}

fn list(root: &Path) -> Result<Vec<Entry>> {
    let mut list = Vec::new();
    let mut pending = vec![root.to_owned()];
    let mut budget = 40000;
    while let Some(dir) = pending.pop() {
        let relative = dir.strip_prefix(root)?;
        let auto = relative.starts_with("auto");
        let race = relative.starts_with("auto/race");
        if !ddnet::is_directory(&dir) {
            continue;
        }
        let items = match fs::read_dir(&dir) {
            Ok(items) => items,
            Err(_) if dir != root => continue,
            Err(e) => return Err(e.into()),
        };
        for item in items.flatten().take(budget) {
            budget -= 1;
            let path = item.path();
            let folder = item.file_type().is_ok_and(|t| t.is_dir());
            if !folder
                && (!item.file_type().is_ok_and(|t| t.is_file())
                    || !path
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("demo")))
            {
                continue;
            }
            let Ok(metadata) = item.metadata() else {
                continue;
            };
            if !ddnet::ordinary(&metadata) {
                continue;
            }
            let filename = item.file_name().to_string_lossy().into_owned();
            let name = if folder {
                pending.push(path.clone());
                filename.clone()
            } else {
                path.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string()
            };
            let search = name.to_lowercase();
            let modified = metadata.modified().unwrap_or(std::time::UNIX_EPOCH);
            let date = chrono::DateTime::<chrono::Local>::from(modified)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string();
            list.push(Entry {
                folder,
                path,
                ddnet: None,
                name,
                auto,
                race,
                filename,
                loaded: folder,
                info: None,
                search,
                modified,
                date,
                size: metadata.len(),
            });
        }
    }
    list.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(list)
}

#[derive(Default)]
pub(super) struct Library {
    directory: Option<PathBuf>,
    details: bool,
    action: Option<files::Dialog>,
    after_refresh: Option<PathBuf>,
    missing: usize,
    job: Option<JoinHandle<Result<Vec<Entry>>>>,
    reading: Option<std::sync::mpsc::Receiver<(usize, Option<Info>)>>,
    options: Options,
    entries: Vec<Entry>,
    indices: Vec<usize>,
    query: String,
    export: Option<export::Dialog>,
    selected: bool,
    auto_only: bool,
    row: usize,
    offset: usize,
    error: String,
    last_click: Option<(usize, Instant)>,
}
impl Library {
    pub(super) fn modal(&self) -> bool {
        self.action.is_some() || self.export.is_some() || self.details
    }
    pub(super) fn render_cut(app: &App, path: PathBuf) -> Self {
        let mut library = Self::open();
        library.directory = path.parent().map(Path::to_owned);
        library.after_refresh = Some(path.clone());
        library.export = Some(export::Dialog::new(app, path));
        library
    }
    pub fn open() -> Self {
        let mut library = Self {
            directory: demos::directory().ok(),
            ..Self::default()
        };
        library.refresh();
        library
    }
    fn refresh(&mut self) {
        if self.job.is_none() {
            self.error.clear();
            self.reading = None;
            self.job = Some(std::thread::spawn(|| {
                combined(&demos::directory()?, ddnet::demos().as_deref())
            }));
        }
    }
    fn selected_path(&self) -> Option<PathBuf> {
        self.indices
            .get(self.row)
            .map(|&i| self.entries[i].path.clone())
    }
    fn open_folder(&self) -> Result<()> {
        let folder = self
            .selected_path()
            .and_then(|path| path.parent().map(Path::to_owned))
            .or_else(|| {
                let dir = self.directory.as_deref()?;
                self.entries
                    .iter()
                    .find(|e| e.folder && e.location() == dir)
                    .map(|e| e.path.clone())
            })
            .or_else(|| self.directory.clone())
            .context("missing demo folder")?;
        anyhow::ensure!(ddnet::is_directory(&folder), "missing demo folder");
        settings::open_link(folder)
    }
    fn filter(&mut self, keep: Option<&Path>) {
        let query = self.query.to_lowercase();
        self.indices = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                if self.auto_only || !query.is_empty() || self.directory.is_none() {
                    !e.folder && (!self.auto_only || e.auto) && e.search.contains(&query)
                } else {
                    e.location().parent() == self.directory.as_deref()
                }
            })
            .map(|(i, _)| i)
            .collect();
        self.indices.sort_by(|&a, &b| {
            self.entries[b]
                .folder
                .cmp(&self.entries[a].folder)
                .then_with(|| self.options.compare(&self.entries[a], &self.entries[b]))
        });
        self.row = keep
            .and_then(|path| {
                self.indices.iter().position(|&i| {
                    let entry = &self.entries[i];
                    entry.path == path || entry.folder && entry.location() == path
                })
            })
            .unwrap_or(0);
        self.offset = self
            .offset
            .clamp((self.row + 1).saturating_sub(ROWS), self.row);
        self.error.clear();
        self.last_click = None;
    }
    fn fetch(&mut self) {
        if self.job.is_some() || self.reading.is_some() || self.missing == 0 {
            return;
        }
        let mut paths = Vec::new();
        let selected = self.indices.get(self.row).copied();
        if let Some(i) = selected
            && !self.entries[i].loaded
        {
            paths.push((i, self.entries[i].path.clone()));
        }
        if self.options.needs_all() || !self.query.is_empty() {
            for (i, e) in self.entries.iter().enumerate() {
                if !e.loaded && Some(i) != selected {
                    paths.push((i, e.path.clone()));
                }
            }
        }
        if paths.is_empty() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::sync_channel(64);
        self.reading = Some(rx);
        std::thread::spawn(move || {
            for (i, path) in paths {
                if tx.send((i, Info::read(&path).ok())).is_err() {
                    break;
                }
            }
        });
    }
    fn poll_headers(&mut self) {
        let Some(rx) = self.reading.as_ref() else {
            return;
        };
        let mut changed = false;
        for _ in 0..128 {
            match rx.try_recv() {
                Ok((i, info)) => {
                    let e = &mut self.entries[i];
                    self.missing -= 1;
                    e.loaded = true;
                    if let Some(info) = &info {
                        e.search.push(' ');
                        e.search.push_str(&info.header.map_name.to_lowercase());
                    }
                    e.info = info;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.reading = None;
                    break;
                }
            }
        }
        if changed && (!self.query.is_empty() || matches!(self.options.key, 1 | 2)) {
            self.filter(self.selected_path().as_deref());
        }
    }
    pub fn show(&mut self, c: &Canvas, app: &mut App, mouse: Vec2) -> bool {
        if let Some(dialog) = &mut self.action {
            if let Some(result) = dialog.show(c, app, mouse) {
                let previous = self.selected_path();
                self.action = None;
                if result != previous {
                    if let Some(path) = &result {
                        self.directory = path.parent().map(Path::to_owned);
                        self.query.clear();
                    }
                    self.after_refresh = result;
                    self.refresh();
                }
            }
            return true;
        }
        if let Some(dialog) = &mut self.export {
            if !dialog.show(c, app, mouse) {
                self.export = None;
            }
            return true;
        }
        let tr = language(app.locale);
        let k = &app.keys;
        if self.job.as_ref().is_some_and(|job| job.is_finished()) {
            match self
                .job
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("demo reader stopped")))
            {
                Ok(items) => {
                    let keep = self.after_refresh.take().or_else(|| self.selected_path());
                    self.missing = items.iter().filter(|e| !e.loaded).count();
                    self.entries = items;
                    self.filter(keep.as_deref());
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        self.poll_headers();
        if self.details {
            if let Some(&index) = self.indices.get(self.row) {
                self.details = details::show(c, app, mouse, &self.entries[index]);
                self.fetch();
                return true;
            }
            self.details = false;
        }
        let edge = (360. * c.size.x / c.size.y).max(512.) - 24.;
        let left = 512. - edge;
        let right = 512. + edge;
        let side = right - 246.;
        let list_end = side - 6.;
        let column = list_end - 336.;
        c.rounded(
            Rect::new(left - 12., 40., right - left + 24., 668.),
            12.,
            BLACK.with_alpha(0.5),
        );
        for (x, w) in [(left, list_end - left), (side, 246.)] {
            c.rounded(Rect::new(x, 53., w, 584.), 6., BLACK.with_alpha(0.15));
            c.rounded(Rect::new(x, 53., w, 20.), 4., WHITE.with_alpha(0.25));
        }
        let action = |b: Rect, label: &str| {
            let hot = b.contains(mouse);
            c.rounded(b, 5., WHITE.with_alpha(if hot { 0.75 } else { 0.5 }));
            c.outlined(
                label,
                b.x + (b.w - c.width(label, 16)) / 2.,
                b.y + 18.,
                16,
                WHITE,
            );
            hot && k.clicked()
        };
        let nested = self
            .directory
            .as_ref()
            .is_some_and(|p| Some(p) != demos::directory().ok().as_ref());
        if nested
            && (k.pressed(KeyCode::Escape)
                || (self.query.is_empty() && k.pressed(KeyCode::Backspace))
                || action(Rect::new(left + 504., 643., 60., 24.), "↑"))
        {
            let prev = self.directory.take().unwrap();
            self.directory = prev.parent().map(Path::to_owned);
            self.query.clear();
            self.filter(Some(&prev));
            return true;
        }
        if k.pressed(KeyCode::Escape) {
            return false;
        }
        if action(Rect::new(left, 672., 70., 24.), "\u{f01e}")
            || k.pressed(KeyCode::F5)
            || k.ctrl_pressed(KeyCode::KeyR)
        {
            self.refresh();
        }
        let old = self.query.clone();
        k.edit(&mut self.query, 80, &mut self.selected);
        let clear = Rect::new(left + 468., 643., 24., 24.);
        if clear.contains(mouse) && k.clicked() {
            self.query.clear();
        }
        let switch = k.pressed(KeyCode::Tab);
        if switch {
            self.auto_only = !self.auto_only;
        }
        if switch || old != self.query {
            self.filter(None);
        }
        c.outlined("\u{f002}", left, 660., 13, WHITE);
        c.rounded(
            Rect::new(left + 21., 643., 471., 24.),
            4.,
            WHITE.with_alpha(0.5),
        );
        c.draw_rectangle(clear.x, clear.y, clear.w, clear.h, BLACK.with_alpha(0.25));
        c.outlined("×", clear.x + 5., 660., 16, WHITE);
        let query = if !self.query.is_empty() {
            &self.query
        } else if self.auto_only {
            tr("Automatic only", "Только автозаписи")
        } else {
            tr("Search", "Поиск")
        };
        if !k.draw_ime_tail(c, &self.query, self.selected, (left + 25., 660., 437.), 16) {
            c.outlined(&fit(c, query, 437., 16), left + 25., 660., 16, WHITE);
        }
        let fetch_area = Rect::new(left + 82., 672., 184., 24.);
        if fetch_area.contains(mouse) && k.clicked() {
            app.demo_options.fetch ^= true;
        }
        ui::checkbox(c, vec2(left + 94., 684.), 9., app.demo_options.fetch);
        c.outlined(
            tr("Fetch Info", "Загрузить данные"),
            left + 112.,
            690.,
            15,
            WHITE,
        );
        for (x, w, key, label) in [
            (left + 26., column - left - 26., 0, tr("Demo", "Демо")),
            (column, 39., 1, "\u{f02e}"),
            (column + 39., 92., 2, tr("Length", "Длина")),
            (column + 131., 205., 3, tr("Date", "Дата")),
        ] {
            let area = Rect::new(x, 53., w, 20.);
            if area.contains(mouse) && k.clicked() {
                app.demo_options.select(key);
            }
            if app.demo_options.key == key || area.contains(mouse) {
                c.rounded(
                    area,
                    4.,
                    WHITE.with_alpha(if app.demo_options.key == key {
                        0.5
                    } else {
                        0.2
                    }),
                );
            }
            let label_x = match key {
                1 => x + (w - c.width(label, 16)) * 0.5,
                2 => x + w - 7. - c.width(label, 16),
                3 => list_end - 30. - c.width(label, 16),
                _ => x + 7.,
            };
            c.outlined(label, label_x, 69., 16, WHITE);
        }
        if self.options != app.demo_options {
            self.options = app.demo_options;
            self.filter(self.selected_path().as_deref());
        }
        let count = self.indices.len();
        let delta = i32::from(k.pressed(KeyCode::ArrowDown))
            - i32::from(k.pressed(KeyCode::ArrowUp))
            + (i32::from(k.pressed(KeyCode::PageDown)) - i32::from(k.pressed(KeyCode::PageUp)))
                * ROWS as i32
            - k.wheel.signum() as i32 * i32::from(k.wheel != 0.);
        self.row = self
            .row
            .saturating_add_signed(delta as isize)
            .min(count.saturating_sub(1));
        self.offset = self
            .offset
            .clamp((self.row + 1).saturating_sub(ROWS), self.row);
        if k.pressed(KeyCode::Home) {
            self.row = 0;
            self.offset = 0;
        }
        if k.pressed(KeyCode::End) {
            self.row = count.saturating_sub(1);
            self.offset = count.saturating_sub(ROWS);
        }
        let mut play = k.enter();
        for (local, &index) in self.indices.iter().skip(self.offset).take(ROWS).enumerate() {
            let row = self.offset + local;
            let e = &self.entries[index];
            let y = 73. + local as f32 * 20.4;
            let rect = Rect::new(left, y, list_end - left - 24., 20.4);
            let hover = rect.contains(mouse);
            if hover && k.clicked() {
                play = self.last_click.is_some_and(|(prev, t)| {
                    prev == row && t.elapsed() < Duration::from_millis(450)
                });
                self.last_click = Some((row, Instant::now()));
                self.error.clear();
                self.row = row;
            }
            if self.row == row || hover {
                c.rounded(
                    rect,
                    5.,
                    WHITE.with_alpha(if self.row == row { 0.5 } else { 0.15 }),
                );
            }
            let name = if e.folder {
                format!("{}/", e.name)
            } else if e.location().parent() == self.directory.as_deref()
                && !self.auto_only
                && self.query.is_empty()
            {
                e.name.clone()
            } else if e.race {
                format!("RACE   {}", e.name)
            } else if e.auto {
                format!("AUTO  {}", e.name)
            } else {
                e.name.clone()
            };
            c.outlined(
                if e.folder { "\u{f07b}" } else { "\u{f008}" },
                left + 6.,
                y + 16.,
                14,
                if e.folder || e.info.is_some() {
                    WHITE
                } else {
                    Color::from_hex(0x999999)
                },
            );
            c.outlined(
                &fit(c, &name, column - left - 31., 15),
                left + 27.,
                y + 16.,
                15,
                WHITE,
            );
            if e.folder {
                continue;
            }
            if let Some(info) = &e.info {
                let h = &info.header;
                let markers = info.markers.to_string();
                let duration = format!("{:02}:{:02}", h.seconds / 60, h.seconds % 60);
                c.outlined(
                    &markers,
                    column + (39. - c.width(&markers, 15)) * 0.5,
                    y + 16.,
                    15,
                    WHITE,
                );
                c.outlined(
                    &duration,
                    column + 124. - c.width(&duration, 15),
                    y + 16.,
                    15,
                    WHITE,
                );
            }
            c.outlined(
                &e.date,
                list_end - 30. - c.width(&e.date, 15),
                y + 16.,
                15,
                WHITE,
            );
        }
        let rail = Rect::new(list_end - 18., 79., 12., 552.);
        c.rounded(rail, 6., WHITE.with_alpha(0.25));
        if count > ROWS {
            let h = (rail.h * ROWS as f32 / count as f32).max(18.);
            let max = count - ROWS;
            if rail.contains(mouse) && k.left_down() {
                self.offset = (((mouse.y - rail.y - h / 2.) / (rail.h - h)).clamp(0., 1.)
                    * max as f32)
                    .round() as usize;
                self.row = self.row.clamp(self.offset, self.offset + ROWS - 1);
            }
            c.rounded(
                Rect::new(
                    rail.x,
                    rail.y + (rail.h - h) * self.offset as f32 / max as f32,
                    rail.w,
                    h,
                ),
                6.,
                WHITE.with_alpha(0.7),
            );
        }
        self.fetch();
        if count == 0 {
            center(
                c,
                if self.job.is_some() || self.reading.is_some() {
                    tr("Loading…", "Загрузка…")
                } else {
                    tr("No recordings found", "Нет подходящих записей")
                },
                (left + list_end) / 2.,
                373.,
                22,
                MUTED,
            );
        }
        if let Some(&index) = self.indices.get(self.row) {
            let e = &self.entries[index];
            let title = if e.folder {
                tr("Folder", "Папка")
            } else if e.loaded && e.info.is_none() {
                tr("Invalid Demo", "Ошибка чтения демо")
            } else {
                tr("Demo", "Демо")
            };
            c.outlined(
                title,
                side + (246. - c.width(title, 16)) / 2.,
                69.,
                16,
                WHITE,
            );
            if !e.folder {
                details::sidebar(c, app, side, e);
            }
            if e.info.is_some()
                && (action(Rect::new(right - 70., 643., 70., 24.), "\u{f03d}")
                    || k.pressed(KeyCode::F4))
            {
                self.export = Some(export::Dialog::new(app, e.path.clone()));
                return true;
            }
            play |= action(
                Rect::new(right - 70., 672., 70., 24.),
                if e.folder { "\u{f07c}" } else { "\u{f04b}" },
            );
            if play {
                if e.folder {
                    self.directory = Some(e.location().to_owned());
                    self.filter(None);
                    return true;
                }
                match app.open_demo(&e.path) {
                    Ok(()) => self.error.clear(),
                    Err(e) => self.error = e.to_string(),
                }
                return true;
            }
        }
        if let Some(&index) = self.indices.get(self.row)
            && self.job.is_none()
            && self.entries[index].ddnet.is_none()
        {
            let rename = action(Rect::new(right - 158., 672., 70., 24.), "\u{f303}")
                || k.pressed(KeyCode::F2);
            let delete = action(Rect::new(right - 246., 672., 70., 24.), "\u{f2ed}")
                || (old.is_empty() && self.query.is_empty() && k.pressed(KeyCode::Delete));
            if rename || delete {
                self.action = Some(files::Dialog::new(&self.entries[index], rename));
            }
        }
        if action(
            Rect::new(left + 278., 672., 214., 24.),
            tr("Demos directory", "Папка демо"),
        ) && let Err(e) = self.open_folder()
        {
            self.error = e.to_string();
        }
        if self
            .indices
            .get(self.row)
            .is_some_and(|&index| !self.entries[index].folder)
            && (Rect::new(side, 53., 246., 584.).contains(mouse) && k.clicked()
                || k.pressed(KeyCode::F6))
        {
            self.details = true;
        }
        if !self.error.is_empty() {
            c.rounded(Rect::new(83., 552., 385., 59.), 5., BLACK.with_alpha(0.96));
            text(
                c,
                &fit(c, &self.error, 365., 16),
                93.,
                588.,
                16,
                Color::from_hex(0xffad97),
            );
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rivive::demo::DemoMetadata;
    use std::io::Cursor;

    fn header(version: u8, count: u32, duration: u32) -> Vec<u8> {
        let mut h = vec![0; 176];
        h[..7].copy_from_slice(b"TWDEMO\0");
        h[7] = version;
        h[8..11].copy_from_slice(b"0.6");
        h[72..80].copy_from_slice(b"Tutorial");
        h[152..156].copy_from_slice(&duration.to_be_bytes());
        if version >= 4 {
            h.extend(count.to_be_bytes());
            for t in 0..64i32 {
                h.extend((t * 50).to_be_bytes());
            }
        }
        h
    }

    #[test]
    fn timelines_versions_missing_extension_and_bad_counts() -> Result<()> {
        for version in 3..=6 {
            let mut data = header(version, 2, 120);
            let end = data.len();
            data.extend([7; 32]);
            let mut f = Cursor::new(data);
            let meta = DemoMetadata::read(&mut f)?;
            assert_eq!(meta.header.net_version, "0.6");
            assert_eq!(meta.header.seconds, 120);
            assert_eq!(
                meta.markers,
                if version >= 4 { vec![0, 50] } else { vec![] }
            );
            assert_eq!(f.position(), end as u64);
            assert!(meta.sha.is_none());
        }
        let mut data = header(6, 64, 99);
        data.extend([
            0x6b, 0xe6, 0xda, 0x4a, 0xce, 0xbd, 0x38, 0x0c, 0x9b, 0x5b, 0x12, 0x89, 0xc8, 0x42,
            0xd7, 0x80,
        ]);
        data.extend([42; 32]);
        let mut f = Cursor::new(data);
        let meta = DemoMetadata::read(&mut f)?;
        assert_eq!(meta.sha, Some([42; 32]));
        assert_eq!(meta.markers.len(), 64);
        assert_eq!(f.position(), 484);
        assert!(DemoMetadata::read(&mut Cursor::new(header(5, 65, 1))).is_err());
        assert!(DemoMetadata::read(&mut Cursor::new(&header(4, 3, 1)[..201])).is_err());
        Ok(())
    }

    #[test]
    fn both_demo_roots_share_folders_and_keep_identical_filenames_distinct() -> Result<()> {
        let temp = std::env::temp_dir().join(format!("rivive-both-{}", uuid::Uuid::new_v4()));
        let local = temp.join("rivive/demos");
        let external = temp.join("ddnet/demos");
        for dir in [&local, &external] {
            fs::create_dir_all(dir.join("auto/race"))?;
            fs::write(dir.join("auto/race/Same.demo"), header(4, 0, 25))?;
        }
        fs::create_dir_all(external.join("season/final"))?;
        fs::write(external.join("season/final/Time.DEMO"), header(4, 0, 11))?;
        fs::write(external.join("Run10.demo"), header(4, 0, 42))?;
        fs::write(local.join("Run2.demo"), header(4, 0, 10))?;
        let mut lib = Library {
            directory: Some(local.clone()),
            entries: combined(&local, Some(&external))?,
            ..Default::default()
        };
        lib.filter(None);
        let rows: Vec<_> = lib
            .indices
            .iter()
            .map(|&i| lib.entries[i].name.as_str())
            .collect();
        assert_eq!(rows, ["auto", "[DDNet] season", "Run2", "[DDNet] Run10"]);
        lib.directory = Some(local.join("auto/race"));
        let target = external.join("auto/race/Same.demo");
        lib.filter(Some(&target));
        assert_eq!(lib.indices.len(), 2);
        assert_eq!(lib.selected_path().as_deref(), Some(target.as_path()));
        assert!(lib.entries[lib.indices[lib.row]].ddnet.is_some());
        lib.auto_only = true;
        lib.filter(None);
        assert_eq!(lib.indices.len(), 2);
        assert!(lib.indices.iter().all(|&i| lib.entries[i].race));
        lib.auto_only = false;
        lib.query = "sAmE".into();
        lib.filter(Some(&target));
        assert_eq!(lib.indices.len(), 2);
        assert_eq!(lib.selected_path().as_deref(), Some(target.as_path()));
        lib.query.clear();
        lib.directory = Some(local.join("season"));
        lib.filter(Some(&local.join("season/final")));
        let folder = &lib.entries[lib.indices[lib.row]];
        assert_eq!(folder.path, external.join("season/final"));
        lib.directory = Some(folder.location().to_owned());
        lib.filter(None);
        assert_eq!(
            lib.selected_path(),
            Some(external.join("season/final/Time.DEMO"))
        );
        assert!(!local.join("season").exists());
        fs::write(external.join("New.demo"), b"new")?;
        assert!(
            combined(&local, Some(&external))?
                .iter()
                .any(|e| e.name == "[DDNet] New")
        );
        fs::remove_dir_all(&external)?;
        assert_eq!(
            combined(&local, Some(&external))?.len(),
            list(&local)?.len()
        );
        fs::remove_dir_all(temp)?;
        Ok(())
    }

    #[test]
    fn browse_nested_folders_and_search_across_directories() -> Result<()> {
        let root = std::env::temp_dir().join(format!("rivive-nested-{}", uuid::Uuid::new_v4()));
        let folder = root.join("season.2/runs");
        fs::create_dir_all(&folder)?;
        let path = folder.join("Run.demo");
        fs::write(&path, header(4, 1, 95))?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(&root, folder.join("loop"))?;
        let mut library = Library {
            entries: list(&root)?,
            directory: Some(root.clone()),
            ..Default::default()
        };
        library.filter(None);
        assert_eq!(library.indices.len(), 1);
        assert_eq!(library.entries[library.indices[0]].name, "season.2");
        library.query = "run".into();
        library.filter(None);
        assert_eq!(library.selected_path(), Some(path.clone()));
        library.query.clear();
        library.directory = Some(folder);
        library.filter(None);
        assert_eq!(library.indices.len(), 1);
        assert_eq!(library.selected_path(), Some(path));
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn async_browse_search_sort_and_keep_selection() -> Result<()> {
        let root = std::env::temp_dir().join(format!("rivive-library-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("auto/race"))?;
        fs::write(root.join("Run2.demo"), header(4, 1, 95))?;
        fs::write(root.join("Run10.demo"), header(4, 2, 19))?;
        fs::write(root.join("auto/race/Run3.demo"), header(4, 0, 25))?;
        fs::write(root.join("zzz.demo"), b"broken")?;
        let entries = list(&root)?;
        let mut l = Library {
            missing: entries.iter().filter(|e| !e.loaded).count(),
            entries,
            ..Default::default()
        };
        l.filter(None);
        let selected = root.join("Run2.demo");
        assert_eq!(l.selected_path().as_ref(), Some(&selected));
        let drain = |l: &mut Library| {
            l.fetch();
            let start = Instant::now();
            while l.reading.is_some() {
                l.poll_headers();
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        drain(&mut l);
        assert_eq!(l.missing, 3);
        l.options.select(1);
        drain(&mut l);
        assert_eq!(l.missing, 0);
        assert_eq!(l.selected_path().as_ref(), Some(&selected));
        let names = |l: &Library| {
            l.indices
                .iter()
                .map(|&i| l.entries[i].name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&l), ["Run3", "Run2", "Run10", "zzz"]);
        l.options.select(2);
        l.filter(Some(&selected));
        assert_eq!(names(&l), ["Run10", "Run3", "Run2", "zzz"]);
        l.options.select(2);
        l.filter(Some(&selected));
        assert_eq!(names(&l), ["Run2", "Run3", "Run10", "zzz"]);
        l.query = "tuTORial".into();
        l.filter(None);
        assert_eq!(l.indices.len(), 3);
        l.auto_only = true;
        l.filter(None);
        assert_eq!(names(&l), ["Run3"]);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
