use super::*;

#[derive(Default)]
pub(super) struct FlagList {
    filter: String,
    searching: bool,
    scroll: f32,
    grab: Option<f32>,
    cursor: usize,
}

impl App {
    pub(super) fn player_page(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        if self.keys.ctrl_pressed(KeyCode::KeyJ) && self.commit_profile() {
            self.settings.page ^= 1;
            self.settings.flags = FlagList::default();
            self.keys.reset();
        }
        if self.settings.page == 1 {
            self.profile_page(r, m);
            return;
        }
        let c = &r.canvas;
        if self.player_tabs(c, m, left, right) {
            return;
        }
        self.player_fields(r, m, left, right);
    }

    pub(super) fn player_tabs(&mut self, c: &Canvas, m: Vec2, left: f32, right: f32) -> bool {
        let tr = language(self.locale);
        let w = (right - left - 24.) / 4.;
        for (i, label) in [tr("Player", "Игрок"), tr("Dummy", "Дамми")]
            .into_iter()
            .enumerate()
        {
            let b = Rect::new(left + i as f32 * w, 64., w, 24.);
            let hot = b.contains(m);
            let active = self.edit_dummy == (i == 1);
            c.rounded_corners(
                b,
                5.,
                if hot {
                    WHITE.with_alpha(0.2)
                } else {
                    BLACK.with_alpha(if active { 0.5 } else { 0.25 })
                },
                [i == 0, i == 1, i == 0, i == 1],
            );
            c.outlined(label, b.x + (w - c.width(label, 16)) / 2., 82., 16, WHITE);
            if (hot && self.keys.clicked() || !active && self.keys.pressed(KeyCode::F7))
                && self.commit_profile()
            {
                self.edit_dummy = i == 1;
                self.settings = Panel::default();
                return true;
            }
        }
        false
    }
    fn player_fields(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        let c = &r.canvas;
        let tr = language(self.locale);
        let cfg = &self.config;
        let (name, clan, code) = if self.edit_dummy {
            (
                &cfg.dummy_name,
                cfg.dummy_clan.as_ref().unwrap_or(&cfg.clan),
                cfg.dummy_country.unwrap_or(cfg.country),
            )
        } else {
            (&cfg.name, &cfg.clan, cfg.country)
        };
        let fields = [
            (tr("Name:", "Имя:"), name.clone(), 15),
            (tr("Clan:", "Клан:"), clan.clone(), 11),
        ];
        let clicked = self.keys.clicked();
        let mut in_field = false;
        for (i, (label, value, max)) in fields.iter().enumerate() {
            let b = Rect::new(left + 96., 100. + 30. * i as f32, 180., 24.);
            c.outlined(label, left, b.y + 18., 16, WHITE);
            if b.contains(m) && clicked {
                in_field = true;
                if self.settings.field != Some(i) && self.commit_profile() {
                    self.edit_profile(&fields, i);
                    self.settings.flags.cursor = value.len();
                    self.settings.flags.searching = false;
                }
            }
            let active = self.settings.field == Some(i);
            c.rounded(b, 4., WHITE.with_alpha(if active { 0.65 } else { 0.5 }));
            let line = if active {
                self.keys.edit_at(
                    &mut self.settings.draft,
                    &mut self.settings.flags.cursor,
                    *max,
                    &mut self.selected,
                );
                &self.settings.draft
            } else {
                value
            };
            c.menu_clip(Some(b));
            let caret = if active {
                c.width(&line[..self.settings.flags.cursor], 16)
            } else {
                0.
            };
            let x = b.x + 4. - (caret - b.w + 9.).max(0.);
            if active && self.selected {
                c.draw_rectangle(x, b.y + 2., c.width(line, 16), 20., BLUE);
            } else if active {
                c.draw_rectangle(x + caret, b.y + 3., 1., 18., WHITE);
            }
            if i == 0 && !active && line.is_empty() && !self.edit_dummy {
                c.outlined(
                    self.config.player_name(),
                    x,
                    b.y + 17.,
                    16,
                    WHITE.with_alpha(0.7),
                );
            } else {
                c.outlined(line, x, b.y + 17., 16, WHITE);
            }
            c.menu_clip(None);
        }
        if self.keys.pressed(KeyCode::Tab) && !self.settings.flags.searching {
            let next = self.settings.field.map_or(0, |i| 1 - i);
            if self.commit_profile() {
                self.edit_profile(&fields, next);
                self.settings.flags.cursor = fields[next].1.len();
            }
        }
        if self.settings.field.is_some() {
            if (clicked && !in_field || self.keys.enter() || self.keys.ctrl_pressed(KeyCode::KeyF))
                && !self.commit_profile()
            {
                return;
            }
            if self.keys.enter() {
                return;
            }
        }
        let list = &mut self.settings.flags;
        let search = Rect::new(left + 22., 660., 242., 24.);
        if clicked || self.keys.ctrl_pressed(KeyCode::KeyF) {
            list.searching = search.contains(m) || self.keys.ctrl_pressed(KeyCode::KeyF);
            if list.searching {
                self.selected = false;
            }
        }
        let clear = Rect::new(search.x + 218., 660., 24., 24.);
        if list.searching {
            let before = list.filter.clone();
            self.keys.edit(&mut list.filter, 24, &mut self.selected);
            if clicked && clear.contains(m) {
                list.filter.clear();
            }
            if before != list.filter {
                list.scroll = 0.;
            }
        }
        c.outlined("\u{f002}", left, 677., 13, WHITE);
        c.rounded(search, 4., WHITE.with_alpha(0.5));
        let hint = if list.filter.is_empty() && !list.searching {
            tr("Search", "Поиск")
        } else {
            &list.filter
        };
        c.outlined(&fit(c, hint, 207., 16), search.x + 4., 677., 16, WHITE);
        if list.searching {
            c.draw_rectangle(
                search.x + 4. + c.width(hint, 16).min(207.),
                663.,
                1.,
                18.,
                WHITE,
            );
        }
        c.draw_rectangle(clear.x, clear.y, clear.w, clear.h, BLACK.with_alpha(0.25));
        c.outlined("×", clear.x + 5., 677., 16, WHITE);

        let items: Vec<_> = r.flags.matching(&list.filter).collect();
        let grid = Rect::new(left, 166., right - left - 24., 488.);
        c.rounded(
            Rect::new(left, grid.y, right - left, grid.h),
            6.,
            BLACK.with_alpha(0.15),
        );
        if items.is_empty() {
            let mid = (left + right) / 2.;
            center(
                c,
                tr(
                    "No country flags match your filter criteria",
                    "Нет флагов, соответствующих фильтру",
                ),
                mid,
                402.,
                19,
                WHITE,
            );
            if appearance::small_button(
                c,
                Rect::new(mid - 120., 414., 240., 22.),
                tr("Reset filter", "Сбросить фильтр"),
                m,
            ) && clicked
            {
                list.filter.clear();
                list.scroll = 0.;
                list.searching = true;
            }
            return;
        }
        let query = list.filter.to_ascii_uppercase();
        let row = 57.6;
        let total = items.len().div_ceil(10) as f32 * row;
        let max = (total - grid.h).max(0.);
        let key = |key| isize::from(self.keys.pressed(key));
        let delta = key(KeyCode::ArrowRight) - key(KeyCode::ArrowLeft)
            + 10 * (key(KeyCode::ArrowDown) - key(KeyCode::ArrowUp));
        let current = items.iter().position(|&(_, id)| id == code);
        let mut choose = None;
        if delta != 0 && self.settings.field.is_none() && !items.is_empty() {
            let i = current.map_or(0, |i| i.saturating_add_signed(delta).min(items.len() - 1));
            choose = Some(items[i].1);
            let y = (i / 10) as f32 * row;
            list.scroll = list.scroll.clamp(y + row - grid.h, y);
        } else if self.keys.enter() && list.searching {
            choose = items.first().map(|&(_, id)| id);
        }
        list.scroll = (list.scroll - self.keys.wheel * row * 3.
            + (key(KeyCode::PageDown) - key(KeyCode::PageUp)) as f32 * 8. * row)
            .clamp(0., max);
        if !self.keys.left_down() {
            list.grab = None;
        }
        if max > 0. {
            let rail = Rect::new(right - 18., grid.y + 6., 12., grid.h - 12.);
            let height = rail.h * grid.h / total;
            let travel = rail.h - height;
            let y = rail.y + travel * list.scroll / max;
            if clicked && rail.contains(m) {
                list.grab = Some(if (y..=y + height).contains(&m.y) {
                    m.y - y
                } else {
                    height / 2.
                });
            }
            if let Some(grab) = list.grab {
                list.scroll = max * ((m.y - rail.y - grab) / travel).clamp(0., 1.);
            }
            c.rounded(rail, 6., WHITE.with_alpha(0.18));
            c.rounded(
                Rect::new(rail.x, y, rail.w, height),
                6.,
                WHITE.with_alpha(0.55),
            );
        }
        c.menu_clip(Some(grid));
        let w = grid.w / 10.;
        for (i, &(name, id)) in items.iter().enumerate() {
            let y = grid.y + (i / 10) as f32 * row - list.scroll;
            if y + row <= grid.y || y >= grid.y + grid.h {
                continue;
            }
            let b = Rect::new(left + (i % 10) as f32 * w, y, w, row);
            let hot = grid.contains(m) && b.contains(m);
            if hot && clicked {
                choose = Some(id);
            }
            if hot || id == code {
                c.rounded(b, 5., WHITE.with_alpha(if id == code { 0.5 } else { 0.15 }));
            }
            let x = b.x + w / 2.;
            r.flags.draw(c, id, vec2(x, y + 21.6), 62.4);
            let label_x = x - c.width(name, 12) / 2.;
            c.outlined(name, label_x, y + 50., 12, WHITE);
            if !query.is_empty()
                && let Some(start) = name.to_ascii_uppercase().find(&query)
            {
                c.outlined(
                    &name[start..start + query.len()],
                    label_x + c.width(&name[..start], 12),
                    y + 50.,
                    12,
                    Color::from_hex(0x6666ff),
                );
            }
        }
        c.menu_clip(None);
        if let Some(id) = choose {
            let key = if self.edit_dummy {
                "dummy_country"
            } else {
                "player_country"
            };
            self.set_row(key, id);
        }
    }
}
