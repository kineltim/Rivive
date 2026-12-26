use super::*;
use crate::desktop::ui::{INK, MINT, MUTED, button, center, fit, text};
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
const PAGE: usize = 9;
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
    pub fn ghosts_input(&mut self) {
        if self.keys.overlay_open()
            || self.controls.chat.is_some()
            || !self.keys.hit(Action::GhostMenu)
        {
            return;
        }
        self.keys.ghost_open = self.prepare_ghost_panel();
    }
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
                language(self.ru)(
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
            self.keys.ghost_open = false;
            return;
        };
        let g = &mut self.ghost_panel;
        if client.state() != State::Online
            || client.map_generation() != g.generation
            || !g.show(
                c,
                client,
                &self.keys,
                self.ru,
                self.config.ghosts && self.show_ghost && self.ghost_alpha > 0,
                &mut self.options,
            )
        {
            self.keys.ghost_open = false;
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
        ru: bool,
        visible: bool,
        opts: &mut settings::Options,
    ) -> bool {
        let tr = language(ru);
        let m = c.menu_layout(k.cursor);
        if k.pressed(KeyCode::Escape) {
            return false;
        }
        if let Err(e) = self.poll(client) {
            self.error = e.to_string();
        }
        let embedded = k.game_menu;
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
        let refresh = if embedded {
            c.rounded(
                Rect::new(left, 53., edge * 2., 20.4),
                5.,
                WHITE.with_alpha(0.25),
            );
            c.draw_rectangle(left, 73.4, edge * 2., 595., BLACK.with_alpha(0.15));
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
        } else {
            c.draw_rectangle(58., 48., 908., 624., INK.with_alpha(0.98));
            c.draw_rectangle(58., 48., 908., 4., MINT);
            text(
                c,
                tr("Race ghosts", "Призраки заездов"),
                82.,
                102.,
                30,
                WHITE,
            );
            text(c, &fit(c, &client.map_name, 235., 19), 435., 100., 19, MINT);
            if button(
                k,
                c,
                Rect::new(789., 70., 149., 42.),
                tr("Close  Esc", "Закрыть  Esc"),
                m,
                false,
            ) {
                return false;
            }
            button(k, c, Rect::new(689., 70., 86., 42.), "F5", m, false)
        };
        if refresh || k.pressed(KeyCode::F5) {
            self.error.clear();
            self.refresh(client);
        }
        let old = self.filter.clone();
        k.edit(&mut self.filter, 80, &mut self.select);
        let active = !embedded
            && button(
                k,
                c,
                Rect::new(681., 132., 257., 41.),
                tr("Active only   Tab", "Только активные   Tab"),
                m,
                self.active_only,
            )
            || k.pressed(KeyCode::Tab);
        if active {
            self.active_only = !self.active_only;
        }
        let strict = !embedded
            && button(
                k,
                c,
                Rect::new(483., 132., 185., 41.),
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
        if !embedded {
            c.draw_rectangle(82., 132., 389., 41., Color::from_hex(0x223650));
            let clipped = fit(c, &self.filter, 360., 18);
            let hint = tr(
                "Search player, file, time or date",
                "Игрок, файл, время или дата",
            );
            text(
                c,
                if self.filter.is_empty() {
                    hint
                } else {
                    &clipped
                },
                96.,
                159.,
                18,
                if self.filter.is_empty() { MUTED } else { WHITE },
            );
        } else if !self.filter.is_empty() || self.active_only {
            let label = if self.active_only {
                tr("Active", "Активные")
            } else {
                tr("Search", "Поиск")
            };
            c.outlined(
                &fit(c, &format!("{label}: {}", self.filter), 300., 15),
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
        let columns = if embedded {
            [
                (left + 42., 240., tr("Name", "Имя")),
                (left + 285., 108., tr("Time", "Время")),
                (left + 395., 215., tr("Date", "Дата")),
            ]
        } else {
            [
                (133., 220., tr("Player", "Игрок")),
                (353., 139., tr("Time", "Время")),
                (492., 174., tr("Date", "Дата")),
            ]
        };
        for (column, (x, w, title)) in columns.into_iter().enumerate() {
            let column = column as i32;
            let header = if embedded {
                Rect::new(x, 53., w, 20.4)
            } else {
                Rect::new(x, 178., w, 36.)
            };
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
            if embedded {
                if active || hot {
                    c.rounded(
                        header,
                        4.,
                        WHITE.with_alpha(if active { 0.5 } else { 0.25 }),
                    );
                }
                c.outlined(title, x + 9., 69., 16, WHITE);
                continue;
            }
            text(
                c,
                title,
                x,
                204.,
                16,
                if active || hot { MINT } else { MUTED },
            );
            if active {
                text(
                    c,
                    if opts.gh_sort_order == 0 {
                        "↑"
                    } else {
                        "↓"
                    },
                    x + c.width(title, 16) + 8.,
                    204.,
                    16,
                    MINT,
                );
            }
        }
        if !embedded {
            text(c, tr("File", "Файл"), 666., 204., 16, MUTED);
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
        let page = if embedded { 29 } else { PAGE };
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
            let r = if embedded {
                Rect::new(
                    left,
                    73.4 + (i - self.offset) as f32 * 20.4,
                    edge * 2.,
                    20.4,
                )
            } else {
                Rect::new(82., 216. + (i - self.offset) as f32 * 36., 856., 34.)
            };
            let y = r.y;
            if r.contains(m) && k.clicked() {
                self.row = i;
            }
            let on = loaded.contains_key(&e.path);
            if embedded {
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
                continue;
            }
            c.draw_rectangle(
                r.x,
                r.y,
                r.w,
                r.h,
                if self.row == i {
                    MINT.with_alpha(0.19)
                } else {
                    WHITE.with_alpha(if r.contains(m) { 0.15 } else { 0.055 })
                },
            );
            c.draw_circle(
                106.,
                y + 17.,
                5.,
                if on { MINT } else { MUTED.with_alpha(0.3) },
            );
            text(
                c,
                &fit(c, &e.owner, 208., 17),
                133.,
                y + 23.,
                17,
                if on { MINT } else { WHITE },
            );
            text(
                c,
                &draw::race_time(i64::from(e.time), true),
                353.,
                y + 23.,
                17,
                WHITE,
            );
            text(c, &e.date, 492., y + 23., 15, MUTED);
            text(
                c,
                &fit(c, &e.file, 258., 16),
                666.,
                y + 23.,
                16,
                if e.exact { MUTED } else { PINK },
            );
        }
        self.selected_path = rows.get(self.row).map(|e| e.path.clone());
        if !embedded && rows.is_empty() && self.scan.is_none() {
            center(
                c,
                tr(
                    "No matching recordings on this map",
                    "На этой карте нет подходящих записей",
                ),
                512.,
                367.,
                21,
                MUTED,
            );
        }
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
        if embedded {
            if busy || !self.error.is_empty() || rows.get(self.row).is_some_and(|e| !e.exact) {
                c.outlined(
                    &fit(c, &note, edge * 2. - 40., 15),
                    left + 12.,
                    662.,
                    15,
                    WHITE,
                );
            }
        } else {
            text(
                c,
                &fit(c, &note, 848., 17),
                84.,
                570.,
                17,
                if self.error.is_empty() { MUTED } else { PINK },
            );
        }
        if let Some(e) = rows.get(self.row) {
            let index = loaded.get(&e.path);
            let label = if index.is_some() {
                tr("Remove   Enter", "Убрать   Enter")
            } else {
                tr("Add   Enter", "Добавить   Enter")
            };
            let toggle = if embedded {
                control(
                    right - 150.,
                    144.,
                    if index.is_some() {
                        tr("Deactivate", "Отключить")
                    } else {
                        tr("Activate", "Включить")
                    },
                )
            } else {
                button(k, c, Rect::new(82., 593., 266., 48.), label, m, false)
            };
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
        let clear = if embedded {
            count > 0 && control(left + 258., 210., tr("Deactivate all", "Отключить всех"))
        } else {
            button(
                k,
                c,
                Rect::new(362., 593., 241., 48.),
                tr("Clear all", "Убрать всех"),
                m,
                false,
            )
        };
        if clear && !busy {
            client.unload_ghost();
            self.error.clear();
        }
        if (!embedded
            && button(
                k,
                c,
                Rect::new(617., 593., 321., 48.),
                tr("Play together   F4", "Показать вместе   F4"),
                m,
                true,
            )
            || k.pressed(KeyCode::F4))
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
