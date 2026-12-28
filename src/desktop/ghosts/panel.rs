use super::*;
use crate::desktop::ui::{MUTED, button, fit};
use rivive::ghost::{Ghost, GhostHeader};
use std::thread::JoinHandle;

struct Entry {
    path: PathBuf,
    file: String,
    owner: String,
    time: i32,
    exact: bool,
    modified: Option<std::time::SystemTime>,
    date: String,
    search: String,
}
#[derive(Default)]
pub(in crate::desktop) struct Panel {
    generation: u64,
    items: Vec<Entry>,
    scan: Option<JoinHandle<Result<Vec<Entry>>>>,
    pending: Option<JoinHandle<Result<(PathBuf, Ghost)>>>,
    filter: String,
    select: bool,
    row: usize,
    offset: usize,
    error: String,
    active_only: bool,
    sorted: Option<(i32, i32)>,
    selected_path: Option<PathBuf>,
}

fn index(name: String, sha: [u8; 32], crc: u32) -> Result<Vec<Entry>> {
    let mut list = Vec::new();
    for file in files()? {
        let Ok(path) = ghost_path(&file) else {
            continue;
        };
        let Ok(h) = GhostHeader::open(&path) else {
            continue;
        };
        if h.map != name {
            continue;
        }
        let exact = h.sha.map_or(h.crc == crc, |v| v == sha);
        let modified = fs::metadata(&path).and_then(|f| f.modified()).ok();
        let date = modified
            .map(|t| {
                chrono::DateTime::<chrono::Local>::from(t)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        let search = format!(
            "{} {} {} {date}",
            h.owner,
            file,
            draw::race_time(i64::from(h.time_ms), true)
        )
        .to_lowercase();
        list.push(Entry {
            path,
            file,
            exact,
            modified,
            date,
            owner: h.owner,
            time: h.time_ms,
            search,
        });
    }
    Ok(list)
}

impl App {
    pub(in crate::desktop) fn prepare_ghost_panel(&mut self) -> bool {
        let Some(client) = self
            .client
            .as_ref()
            .filter(|c| c.state() == State::Online && c.playback().is_none())
        else {
            return false;
        };
        if self.dummy.as_ref().is_some_and(|d| d.active) {
            self.notice = Some((
                language(self.locale)(
                    "Switch to the main player first",
                    "Сначала переключитесь на основного игрока",
                )
                .into(),
                Instant::now(),
            ));
            return false;
        }
        self.ghost_panel = Panel {
            generation: client.map_generation(),
            ..Default::default()
        };
        self.ghost_panel.refresh(client);
        self.controls.release();
        self.keys.reset();
        true
    }
    pub fn ghosts_menu(&mut self, c: &Canvas) {
        let Some(client) = self.client.as_mut() else {
            return;
        };
        let g = &mut self.ghost_panel;
        if client.state() != State::Online
            || client.map_generation() != g.generation
            || !g.show(
                c,
                client,
                &self.keys,
                self.locale,
                self.config.ghosts && self.show_ghost && self.ghost_alpha > 0,
                &mut self.options,
            )
        {
            self.ghost_panel = Panel::default();
            self.keys.game_menu = false;
            self.keys.reset();
        }
    }
}

impl Panel {
    fn refresh(&mut self, client: &Client) {
        if self.scan.is_some() {
            return;
        }
        let name = client.map_name.clone();
        let Ok((sha, crc)) = client.ghost_map_identity() else {
            return;
        };
        self.scan = Some(std::thread::spawn(move || index(name, sha, crc)));
    }
    fn poll(&mut self, client: &mut Client) -> Result<()> {
        if self.scan.as_ref().is_some_and(JoinHandle::is_finished) {
            self.items = self
                .scan
                .take()
                .unwrap()
                .join()
                .map_err(|_| anyhow::anyhow!("ghost scan failed"))??;
            self.sorted = None;
        }
        if self.pending.as_ref().is_some_and(JoinHandle::is_finished) {
            let (path, g) = self
                .pending
                .take()
                .unwrap()
                .join()
                .map_err(|_| anyhow::anyhow!("ghost load failed"))??;
            client.add_ghost(&path, g)?;
        }
        Ok(())
    }
    fn show(
        &mut self,
        c: &Canvas,
        client: &mut Client,
        k: &Keys,
        locale: crate::desktop::Locale,
        visible: bool,
        opts: &mut settings::Options,
    ) -> bool {
        let tr = language(locale);
        let m = c.menu_layout(k.cursor);
        if k.pressed(KeyCode::Escape) {
            return false;
        }
        if let Err(e) = self.poll(client) {
            self.error = e.to_string();
        }
        let edge = (360. * c.size.x / c.size.y).max(512.) - 18.;
        let left = 512. - edge;
        let right = 512. + edge;
        let control = |x: f32, w: f32, title: &str| {
            let rect = Rect::new(x, 674., w, 22.);
            let hot = rect.contains(m);
            c.rounded(rect, 5., WHITE.with_alpha(if hot { 0.75 } else { 0.5 }));
            c.outlined(title, x + (w - c.width(title, 15)) * 0.5, 690., 15, WHITE);
            hot && k.clicked()
        };
        let top = 53.;
        let refresh = {
            c.rounded(
                Rect::new(left, top, edge * 2., 20.4),
                5.,
                WHITE.with_alpha(0.25),
            );
            c.draw_rectangle(
                left,
                top + 20.4,
                edge * 2.,
                648. - top,
                BLACK.with_alpha(0.15),
            );
            c.rounded(
                Rect::new(left, 668.4, edge * 2., 33.6),
                5.,
                WHITE.with_alpha(0.25),
            );
            if control(left + 42., 210., tr("Ghosts directory", "Папка призраков"))
                && let Err(e) = directory().and_then(settings::open_directory)
            {
                self.error = e.to_string();
            }
            control(left + 6., 30., "\u{f2f9}")
        };
        if refresh || k.pressed(KeyCode::F5) {
            self.error.clear();
            self.refresh(client);
        }
        let old = self.filter.clone();
        k.edit(&mut self.filter, 80, &mut self.select);
        let active = button(
            k,
            c,
            Rect::new(right - 150., top, 144., 20.),
            tr("Active only", "Активные"),
            m,
            self.active_only,
        ) || k.pressed(KeyCode::Tab);
        if active {
            self.active_only = !self.active_only;
        }
        let strict = button(
            k,
            c,
            Rect::new(right - 300., top, 144., 20.),
            tr("Exact version", "Точная версия"),
            m,
            opts.cl_race_ghost_strict_map != 0,
        );
        if strict {
            opts.cl_race_ghost_strict_map ^= 1;
            client.set_ghost_options(
                opts.cl_race_ghost_strict_map != 0,
                opts.cl_race_ghost_server_control != 0,
            );
        }
        if old != self.filter || active || strict {
            self.row = 0;
            self.offset = 0;
            self.selected_path = None;
        }
        if !k.draw_ime_tail(
            c,
            &self.filter,
            self.select,
            (left + 474., 690., edge * 2. - 882.),
            15,
        ) {
            c.outlined(
                &fit(c, &self.filter, edge * 2. - 882., 15),
                left + 474.,
                690.,
                15,
                WHITE,
            );
        }
        let loaded: std::collections::HashMap<_, _> = client
            .active_ghosts()
            .enumerate()
            .filter_map(|(i, (p, _))| Some((p?.to_owned(), i)))
            .collect();
        let query = self.filter.to_lowercase();
        let columns = [
            (left + 42., 240., tr("Name", "Имя")),
            (left + 285., 108., tr("Time", "Время")),
            (left + 395., 215., tr("Date", "Дата")),
        ];
        for (column, (x, w, title)) in columns.into_iter().enumerate() {
            let column = column as i32;
            let header = Rect::new(x, top, w, 20.4);
            let hot = header.contains(m);
            if hot && k.clicked() {
                opts.gh_sort_order = if opts.gh_sort == column {
                    opts.gh_sort_order ^ 1
                } else {
                    0
                };
                opts.gh_sort = column;
            }
            let active = opts.gh_sort == column;
            if active || hot {
                c.rounded(
                    header,
                    4.,
                    WHITE.with_alpha(if active { 0.5 } else { 0.25 }),
                );
            }
            c.outlined(title, x + 9., top + 16., 16, WHITE);
            if active {
                c.outlined(
                    if opts.gh_sort_order == 0 {
                        "↑"
                    } else {
                        "↓"
                    },
                    x + w - 21.,
                    top + 16.,
                    15,
                    WHITE,
                );
            }
        }
        {
            c.outlined(tr("File", "Файл"), left + 619., top + 16., 16, WHITE);
        }
        let sort = (opts.gh_sort, opts.gh_sort_order);
        let reorder = self.sorted != Some(sort);
        if reorder {
            self.items.sort_unstable_by(|a, b| {
                let order = match sort.0 {
                    0 => a.owner.cmp(&b.owner),
                    2 => a.modified.cmp(&b.modified),
                    _ => a.time.cmp(&b.time),
                }
                .then_with(|| a.file.cmp(&b.file));
                if sort.1 == 0 { order } else { order.reverse() }
            });
            self.sorted = Some(sort);
        }
        let rows: Vec<_> = self
            .items
            .iter()
            .filter(|e| {
                (!self.active_only || loaded.contains_key(&e.path))
                    && (opts.cl_race_ghost_strict_map == 0
                        || e.exact
                        || loaded.contains_key(&e.path))
                    && e.search.contains(&query)
            })
            .collect();
        if reorder
            && let Some(path) = self.selected_path.as_ref()
            && let Some(i) = rows.iter().position(|e| &e.path == path)
        {
            self.row = i;
        }
        let page = 28;
        let step = |a, b| isize::from(k.pressed(a)) - isize::from(k.pressed(b));
        let delta = step(KeyCode::ArrowDown, KeyCode::ArrowUp)
            + page as isize * step(KeyCode::PageDown, KeyCode::PageUp)
            + 3 * (isize::from(k.wheel < 0.) - isize::from(k.wheel > 0.));
        self.row = self
            .row
            .saturating_add_signed(delta)
            .min(rows.len().saturating_sub(1));
        self.offset = self.offset.clamp(
            (self.row + 1).saturating_sub(page),
            self.row.min(rows.len().saturating_sub(page)),
        );
        for (i, e) in rows.iter().enumerate().skip(self.offset).take(page) {
            let r = Rect::new(
                left,
                top + 20.4 + (i - self.offset) as f32 * 20.4,
                edge * 2.,
                20.4,
            );
            let y = r.y;
            if r.contains(m) && k.clicked() {
                self.row = i;
            }
            let on = loaded.contains_key(&e.path);
            if self.row == i || r.contains(m) {
                c.rounded(
                    r,
                    5.,
                    WHITE.with_alpha(if self.row == i { 0.5 } else { 0.2 }),
                );
            }
            if on {
                c.outlined("\u{f00c}", left + 14., y + 16., 15, WHITE);
            }
            c.outlined(&fit(c, &e.owner, 230., 15), left + 51., y + 16., 15, WHITE);
            c.outlined(
                &draw::race_time(i64::from(e.time), true),
                left + 294.,
                y + 16.,
                15,
                WHITE,
            );
            c.outlined(&e.date, left + 404., y + 16., 15, WHITE);
            {
                c.outlined(
                    &fit(c, &e.file, 2. * edge - 631., 15),
                    left + 619.,
                    y + 16.,
                    15,
                    if e.exact { MUTED } else { PINK },
                );
            }
        }
        self.selected_path = rows.get(self.row).map(|e| e.path.clone());
        let count = client.active_ghosts().count();
        let busy = self.pending.is_some() || self.scan.is_some();
        let note = if busy {
            tr("Loading…", "Загрузка…").into()
        } else if !self.error.is_empty() {
            self.error.clone()
        } else if rows.get(self.row).is_some_and(|e| !e.exact) {
            tr(
                "Different map version. The route may not match.",
                "Другая версия карты. Маршрут может отличаться.",
            )
            .into()
        } else if !visible {
            tr(
                "Enable ghost display and opacity first",
                "Проверьте настройки показа и прозрачности призраков",
            )
            .into()
        } else {
            format!(
                "{}  {count}     ·     {}  {}",
                tr("Active", "Активно"),
                tr("Found", "Найдено"),
                rows.len()
            )
        };
        {
            c.outlined(
                &fit(c, &note, edge * 2. - 24., 15),
                left + 12.,
                657.,
                15,
                if self.error.is_empty() { MUTED } else { PINK },
            );
        }
        if let Some(e) = rows.get(self.row) {
            let index = loaded.get(&e.path);
            let toggle = control(
                right - 150.,
                144.,
                if index.is_some() {
                    tr("Deactivate", "Отключить")
                } else {
                    tr("Activate", "Включить")
                },
            );
            if (toggle || k.enter()) && !busy {
                self.error.clear();
                if let Some(&id) = index {
                    if let Err(e) = client.remove_ghost(id) {
                        self.error = e.to_string();
                    }
                } else {
                    let path = e.path.clone();
                    self.pending = Some(std::thread::spawn(move || {
                        let g = Ghost::open(&path)?;
                        Ok((path, g))
                    }));
                }
            }
        }
        let clear = count > 0 && control(left + 258., 210., tr("Deactivate all", "Отключить всех"));
        if clear && !busy {
            client.unload_ghost();
            self.error.clear();
        }
        if (control(
            right - 400.,
            244.,
            tr("Play together   F4", "Показать вместе   F4"),
        ) || k.pressed(KeyCode::F4))
            && !busy
            && visible
        {
            match client.play_ghost() {
                Ok(()) => return false,
                Err(e) => self.error = e.to_string(),
            }
        }
        true
    }
}
