use super::*;
use appearance::{check, small_button};

#[derive(Default)]
pub(super) struct SkinList {
    scroll: f32,
    grab: Option<f32>,
    editing: Option<usize>,
    draft: String,
}

impl App {
    fn apply_skin_field(&mut self, field: usize, value: &str) {
        let key = if field == 1 {
            "cl_skin_prefix"
        } else if self.edit_dummy {
            "dummy_skin"
        } else {
            "player_skin"
        };
        self.settings.error = self
            .command(&format!("{key} \"{value}\""))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
    }

    pub(super) fn tee_page(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        let c = &r.canvas;
        if self.keys.pressed(KeyCode::PageDown) {
            self.settings.sub = 1;
        }
        if self.keys.pressed(KeyCode::PageUp) {
            self.settings.sub = 0;
        }
        if self.settings.sub == 1 || self.use_skin7() {
            self.option_page(r, m, 3);
            return;
        }
        if self.player_tabs(c, m, left, right) {
            return;
        }
        if self.keys.pressed(KeyCode::F6) {
            self.skin_picker = Some(skin::Picker::default());
            return;
        }
        let tr = language(self.ru);
        let click = self.keys.clicked();
        let main = right - left - 156.;
        let end = left + main * 0.4 - 24.;
        let prefix = left + main * 0.75;
        let items = rows(self, 3, 0);
        let (skin, colors) = if self.edit_dummy {
            (self.config.dummy_skin.clone(), self.config.dummy_colors)
        } else {
            (self.config.skin.clone(), self.config.colors)
        };
        let eye = i32::from(self.config.join.eyes[usize::from(self.edit_dummy)]);
        c.outlined(tr("Your skin:", "Ваш скин:"), left, 118., 16, WHITE);
        let p = vec2(left + 39., 155.);
        r.tee(
            (&skin, colors.packed(), 1.),
            p,
            1.14,
            (m - p).to_angle(),
            Default::default(),
            eye,
        );
        let shuffle = Rect::new(end - 36., 184., 36., 24.);
        if small_button(c, shuffle, "\u{f522}", m) && click {
            self.settings.error = self
                .random_skin(*uuid::Uuid::new_v4().as_bytes())
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        let custom = Rect::new(left, 184., end - left - 40., 24.);
        check(
            c,
            custom,
            items[0].label,
            colors.enabled,
            custom.contains(m),
        );
        if custom.contains(m) && click {
            self.set_row(items[0].key, i32::from(!colors.enabled));
        }
        for (i, (key, label)) in [
            ("cl_download_skins", tr("Download skins", "Загружать скины")),
            (
                "cl_download_community_skins",
                tr("Download community skins", "Скины сообщества"),
            ),
            (
                "cl_vanilla_skins_only",
                tr("Vanilla skins only", "Стандартные скины"),
            ),
            (
                "cl_fat_skins",
                tr("Fat skins (DDFat)", "Широкие скины (DDFat)"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let row = items.iter().find(|row| row.key == key).unwrap();
            self.appearance_row(
                c,
                m,
                row,
                Rect::new(end + 24., 100. + 24. * i as f32, prefix - end - 29., 24.),
                label,
            );
        }
        let pw = right - 180. - prefix;
        c.outlined(tr("Skin prefix", "Префикс скина"), prefix, 118., 16, WHITE);
        for (i, name) in ["kitty", "santa"].into_iter().enumerate() {
            if small_button(
                c,
                Rect::new(prefix, 153. + 24. * i as f32, pw, 19.),
                name,
                m,
            ) && click
            {
                self.apply_skin_field(1, name);
            }
        }
        for i in 0..6 {
            let b = Rect::new(
                right - 156. + 54. * (i % 3) as f32,
                100. + 54. * (i / 3) as f32,
                48.,
                48.,
            );
            c.rounded(
                b,
                6.,
                WHITE.with_alpha(if b.contains(m) || eye == i { 0.5 } else { 0.25 }),
            );
            if b.contains(m) && click {
                self.set_row(items[3].key, i);
            }
            r.tee(
                (&skin, colors.packed(), 1.),
                vec2(b.x + 24., b.y + 25.),
                0.94,
                0.,
                Default::default(),
                i,
            );
        }
        let mut top = 220.;
        if colors.enabled {
            let w = (right - left - 24.) / 2.;
            for (i, value) in [colors.body, colors.feet].into_iter().enumerate() {
                let area = Rect::new(left + i as f32 * (w + 24.), 214., w, 114.);
                self.tee_color(c, m, area, &items[i + 1], value);
            }
            top += 114.;
        }
        if small_button(
            c,
            Rect::new(left + 276., 660., 180., 24.),
            tr("Skin Database", "База скинов"),
            m,
        ) && click
        {
            self.settings.error = files::open("https://ddnet.org/skins/")
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        if small_button(
            c,
            Rect::new(right - 210., 660., 168., 24.),
            tr("Skins directory", "Папка скинов"),
            m,
        ) && click
        {
            self.settings.error = self
                .open_file(3)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        if small_button(c, Rect::new(right - 30., 660., 30., 24.), "\u{f01e}", m) && click
            || self.keys.pressed(KeyCode::F5)
        {
            self.reload_skins = true;
        }
        c.outlined("\u{f002}", left, 677., 13, WHITE);
        let fields = [
            Rect::new(left + 84., 142., end - left - 84., 24.),
            Rect::new(prefix, 124., pw, 24.),
            Rect::new(left + 22., 660., 242., 24.),
        ];
        let target = fields.iter().position(|b| b.contains(m));
        let focus = if self.keys.ctrl_pressed(KeyCode::KeyF) {
            Some(2)
        } else if click {
            target
        } else {
            self.settings.skins.editing
        };
        if focus != self.settings.skins.editing || self.keys.enter() {
            if let Some(i @ 0..=1) = self.settings.skins.editing {
                let value = self.settings.skins.draft.clone();
                self.apply_skin_field(i, &value);
            }
            self.settings.skins.editing = if self.keys.enter() { None } else { focus };
            self.selected = focus.is_some();
            self.settings.skins.draft = match focus {
                Some(0) => skin.clone(),
                Some(1) => self.skin_settings.prefix.clone(),
                _ => self.skin_filter.clone(),
            };
        }
        for (i, b) in fields.into_iter().enumerate() {
            let clear = Rect::new(b.x + b.w - 24., b.y, 24., 24.);
            let active = self.settings.skins.editing == Some(i);
            if active {
                if click && clear.contains(m) {
                    self.settings.skins.draft.clear();
                }
                self.keys.edit(
                    &mut self.settings.skins.draft,
                    [23, 11, 24][i],
                    &mut self.selected,
                );
                if i == 2 && self.skin_filter != self.settings.skins.draft {
                    self.skin_filter.clone_from(&self.settings.skins.draft);
                    self.settings.skins.scroll = 0.;
                }
            }
            let line = if active {
                &self.settings.skins.draft
            } else {
                match i {
                    0 => &skin,
                    1 => &self.skin_settings.prefix,
                    _ if self.skin_filter.is_empty() => tr("Search", "Поиск"),
                    _ => &self.skin_filter,
                }
            };
            c.rounded(b, 4., WHITE.with_alpha(if active { 0.65 } else { 0.5 }));
            let label = fit(c, line, b.w - 32., 16);
            if active {
                c.draw_rectangle(b.x + 4. + c.width(&label, 16), b.y + 3., 1., 18., WHITE);
            }
            c.outlined(&label, b.x + 4., b.y + 17., 16, WHITE);
            c.draw_rectangle(clear.x, clear.y, 24., 24., BLACK.with_alpha(0.25));
            c.outlined("×", clear.x + 5., clear.y + 17., 16, WHITE);
        }
        self.skin_grid(
            r,
            m,
            Rect::new(left, top, right - left, 654. - top),
            &skin,
            colors.packed(),
            eye,
        );
    }

    fn tee_color(&mut self, c: &Canvas, m: Vec2, area: Rect, row: &Row, value: i32) {
        c.outlined(row.label, area.x, area.y + 18., 16, WHITE);
        let tr = language(self.ru);
        for (j, label) in [tr("Hue", "Тон"), tr("Sat.", "Насыщ."), tr("Lht.", "Ярк.")]
            .into_iter()
            .enumerate()
        {
            let shift = 16 - 8 * j;
            let n = (value >> shift) & 255;
            let y = area.y + 30. + j as f32 * 30.;
            let bar = Rect::new(area.x + 108., y, area.w - 108., 20.);
            c.outlined(&format!("{label}: {n}"), area.x, y + 16., 15, WHITE);
            let pack = |v| value & !(255 << shift) | v << shift;
            for step in 0..64 {
                c.draw_rectangle(
                    bar.x + step as f32 * bar.w / 64.,
                    y,
                    bar.w / 64. + 0.5,
                    20.,
                    skin::tint(pack(step * 255 / 63)),
                );
            }
            let x = bar.x + n as f32 * bar.w / 255.;
            c.draw_rectangle(x - 2., y, 4., 20., BLACK);
            c.draw_rectangle(x - 1., y, 2., 20., WHITE);
            if bar.contains(m) && self.keys.clicked() {
                self.settings.drag = Some((row.key, j));
            }
            if self.settings.drag == Some((row.key, j)) {
                let next = (((m.x - bar.x) / bar.w).clamp(0., 1.) * 255.).round() as i32;
                if next != n {
                    self.set_row(row.key, pack(next));
                }
            }
        }
    }

    fn skin_grid(
        &mut self,
        r: &Renderer,
        m: Vec2,
        mut area: Rect,
        skin: &str,
        colors: Option<[i32; 2]>,
        eye: i32,
    ) {
        let c = &r.canvas;
        let query = self.skin_filter.to_lowercase();
        let mut names: Vec<_> = self
            .skin_names
            .iter()
            .filter(|s| self.skin_settings.allows(s) && s.to_lowercase().contains(&query))
            .collect();
        names.sort_unstable_by_key(|s| (!self.favorite_skins.contains(*s), *s));
        let total = names.len().div_ceil(4) as f32 * 60.;
        let list = &mut self.settings.skins;
        let max = (total - area.h).max(0.);
        list.scroll = (list.scroll - self.keys.wheel * 120.).clamp(0., max);
        if max > 0. {
            let rail = Rect::new(area.x + area.w - 18., area.y + 6., 12., area.h - 12.);
            area.w -= 24.;
            let h = (rail.h * area.h / total).max(18.);
            let y = rail.y + (rail.h - h) * list.scroll / max;
            if !self.keys.left_down() {
                list.grab = None;
            }
            if self.keys.clicked() && rail.contains(m) {
                list.grab = Some(if (y..=y + h).contains(&m.y) {
                    m.y - y
                } else {
                    h / 2.
                });
            }
            if let Some(grab) = list.grab {
                list.scroll = max * ((m.y - rail.y - grab) / (rail.h - h)).clamp(0., 1.);
            }
            c.rounded(rail, 6., WHITE.with_alpha(0.25));
            c.rounded(Rect::new(rail.x, y, rail.w, h), 6., WHITE.with_alpha(0.7));
        }
        let w = area.w / 4.;
        let mut pick = None;
        c.menu_clip(Some(area));
        for (i, name) in names.into_iter().enumerate() {
            let y = area.y + (i / 4) as f32 * 60. - list.scroll;
            if y + 60. <= area.y || y >= area.y + area.h {
                continue;
            }
            let x = area.x + (i % 4) as f32 * w;
            let b = Rect::new(x, y, w, 60.);
            let hot = area.contains(m) && b.contains(m);
            if hot || name == skin {
                c.rounded(
                    b,
                    6.,
                    WHITE.with_alpha(if name == skin { 0.5 } else { 0.2 }),
                );
            }
            r.tee(
                (name, colors, 1.),
                vec2(x + 36., y + 31.),
                0.99,
                0.,
                Default::default(),
                eye,
            );
            c.outlined(&fit(c, name, w - 76., 14), x + 72., y + 35., 14, WHITE);
            let favorite = self.favorite_skins.contains(name);
            if hot || favorite {
                let star = Rect::new(x + w - 24., y, 24., 24.);
                ui::Icon::Star.draw(
                    c,
                    vec2(star.x + 12., y + 12.),
                    14,
                    if favorite {
                        Color::from_hex(0xffcc44)
                    } else {
                        WHITE
                    },
                );
                if hot && self.keys.clicked() {
                    if star.contains(m) {
                        if favorite {
                            self.favorite_skins.remove(name);
                        } else {
                            self.favorite_skins.insert(name.clone());
                        }
                    } else {
                        pick = Some(name.clone());
                    }
                }
            }
        }
        c.menu_clip(None);
        if let Some(name) = pick {
            self.apply_skin_field(0, &name);
        }
    }
}
