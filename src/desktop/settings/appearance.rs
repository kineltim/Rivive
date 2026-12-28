use super::*;
use crate::desktop::draw::{game_rect, weapon};

pub(in crate::desktop) fn check(c: &Canvas, rect: Rect, label: &str, checked: bool, hot: bool) {
    let x = rect.x + 12.;
    let y = rect.y + 12.;
    c.rounded(
        Rect::new(x - 10., y - 10., 20., 20.),
        3.,
        WHITE.with_alpha(if hot { 0.5 } else { 0.25 }),
    );
    if checked {
        for d in [-5., 5.] {
            c.draw_line(x - 5., y - d, x + 5., y + d, 2., WHITE);
        }
    }
    let size = if c.width(label, 16) > rect.w - 30. {
        14
    } else {
        16
    };
    c.outlined(
        &fit(c, label, rect.w - 30., size),
        x + 18.,
        y + 6.,
        size,
        WHITE,
    );
}

pub(super) fn small_button(c: &Canvas, rect: Rect, label: &str, m: Vec2) -> bool {
    let hot = rect.contains(m);
    c.rounded(rect, 5., WHITE.with_alpha(if hot { 0.5 } else { 0.25 }));
    let size = (11..=15)
        .rev()
        .find(|&n| c.width(label, n) <= rect.w - 6.)
        .unwrap_or(11);
    let label = fit(c, label, rect.w - 6., size);
    c.outlined(
        &label,
        rect.x + (rect.w - c.width(&label, size)) * 0.5,
        rect.y + rect.h * 0.5 + f32::from(size) / 3.,
        size,
        WHITE,
    );
    hot
}

const HUD_LEFT: &[(&str, &str)] = &[
    ("cl_showhud", "Show ingame HUD"),
    ("cl_showhud_healthammo", "Show health, shields and ammo"),
    ("cl_showhud_score", "Show score"),
    ("cl_show_local_time_always", "Show local time always"),
    ("cl_spec_cursor", "Show spectator cursor"),
    (
        "cl_show_votes_after_voting",
        "Show votes window after voting",
    ),
];
const HUD_RIGHT: &[(&str, &str)] = &[
    (
        "cl_show_ids",
        "Show client IDs (scoreboard, chat, spectator)",
    ),
    ("cl_showhud_ddrace", "Show DDRace HUD"),
    ("cl_showhud_jumps_indicator", "Show jumps indicator"),
    ("cl_showhud_spectator_count", "Show number of spectators"),
    ("cl_showhud_dummy_actions", "Show dummy actions"),
    ("cl_showhud_player_position", "Show player position"),
    ("cl_showhud_player_speed", "Show player speed"),
    ("cl_showhud_player_angle", "Show player target angle"),
    ("cl_show_freeze_bars", "Show freeze bars"),
    (
        "cl_freezebars_alpha_inside_freeze",
        "Opacity of freeze bars inside freeze",
    ),
];

impl App {
    fn number_label(&self, c: &Canvas, label: &str, (x, y, width): (f32, f32, f32), size: u16) {
        let draft = &self.settings.draft;
        let remaining = width - c.width(": ", size) - c.width(draft, size).max(64.);
        let prefix = format!("{}: ", fit(c, label, remaining.max(0.), size));
        let start = c.width(&prefix, size);
        c.outlined(&prefix, x, y, size, MINT);
        if !self
            .keys
            .draw_ime_tail(c, draft, self.selected, (x + start, y, width - start), size)
        {
            c.outlined(draft, x + start, y, size, MINT);
        }
    }

    pub(super) fn sound_page(&mut self, c: &Canvas, m: Vec2, left: f32, right: f32) {
        let editing = self.settings.number.is_some();
        if !editing {
            if self.keys.pressed(KeyCode::KeyM) {
                self.set_row("snd_enable", i32::from(self.muted));
            }
            if self.keys.pressed(KeyCode::Tab) || self.keys.pressed(KeyCode::ArrowDown) {
                self.settings.volume_row = (self.settings.volume_row + 1) % 5;
            } else if self.keys.pressed(KeyCode::ArrowUp) {
                self.settings.volume_row = (self.settings.volume_row + 4) % 5;
            }
        }
        let mut y = 64.;
        let mut index = 0;
        for row in rows(self, 7, 0) {
            if row.max > 1 {
                y += 6.;
            }
            let rect = Rect::new(left, y, right - left, 24.);
            if row.key.ends_with("_volume") {
                let hot = rect.contains(m);
                if hot && (self.keys.clicked() || self.keys.wheel != 0.) {
                    self.settings.volume_row = index;
                }
                if !editing && self.settings.volume_row == index {
                    c.rounded(rect, 4., WHITE.with_alpha(0.08));
                    let delta = i32::from(self.keys.pressed(KeyCode::ArrowRight))
                        - i32::from(self.keys.pressed(KeyCode::ArrowLeft))
                        + if hot && self.keys.wheel != 0. {
                            5 * self.keys.wheel.signum() as i32
                        } else {
                            0
                        };
                    if delta != 0 {
                        let value =
                            prefs::Preferences::panel(self)[row.key].as_i64().unwrap() as i32;
                        self.set_row(row.key, (value + delta).clamp(0, 100));
                    }
                }
                index += 1;
                let preview = Rect::new(left + rect.w * 0.5 - 90., y, 72., 24.);
                if index <= 3
                    && small_button(c, preview, language(self.locale)("Test", "Тест"), m)
                    && self.keys.clicked()
                {
                    self.settings.preview_sound = Some(if index == 3 { 33 } else { 10 });
                    y += 24.;
                    continue;
                }
            }
            self.sound_row(c, m, &row, rect);
            if self.muted {
                break;
            }
            y += 24.;
        }
    }

    fn sound_row(&mut self, c: &Canvas, m: Vec2, row: &Row, rect: Rect) {
        if self.settings.values.is_null() {
            self.settings.values = prefs::Preferences::panel(self);
        }
        let data = &self.settings.values[row.key];
        let Some(value) = data
            .as_i64()
            .map(|n| n as i32)
            .or_else(|| data.as_bool().map(i32::from))
        else {
            return;
        };
        if row.max == 1 {
            if self.option_check(c, m, rect, row.label, value != 0) {
                self.set_row(row.key, 1 - value);
            }
            return;
        }
        let Rect { x, y, w, .. } = rect;
        let editing = self
            .settings
            .number
            .is_some_and(|(key, _, _)| key == row.key);
        let title = if editing {
            format!("{}: {}", row.label, self.settings.draft)
        } else {
            let suffix = if row.max == 100 { "%" } else { "" };
            format!("{}: {value}{suffix}", row.label)
        };
        let half = w * 0.5
            - if row.key.ends_with("_volume") {
                96.
            } else {
                6.
            };
        if editing {
            self.number_label(c, row.label, (x, y + 17., half), 15);
        } else {
            c.outlined(&fit(c, &title, half, 15), x, y + 17., 15, WHITE);
        }
        self.option_slider(c, m, row, rect, value);
    }

    // DDNet's 600-unit UI is rendered on a 720-unit canvas.
    fn option_check(&self, c: &Canvas, m: Vec2, rect: Rect, label: &str, checked: bool) -> bool {
        let Rect { x, y, w, .. } = rect;
        let hot = rect.contains(m);
        let alpha = if hot && self.keys.left_down() {
            0.125
        } else if hot {
            0.375
        } else {
            0.25
        };
        c.rounded(
            Rect::new(x + 2.4, y + 2.4, 19.2, 19.2),
            3.6,
            WHITE.with_alpha(alpha),
        );
        if checked {
            for (width, color) in [(4., BLACK.with_alpha(0.5)), (2.4, WHITE)] {
                for d in [-5., 5.] {
                    c.draw_line(x + 7., y + 12. - d, x + 17., y + 12. + d, width, color);
                }
            }
        }
        let size = (11..=15)
            .rev()
            .find(|&n| c.width(label, n) <= w - 30.)
            .unwrap_or(11);
        c.outlined(&fit(c, label, w - 30., size), x + 30., y + 17., size, WHITE);
        hot && self.keys.clicked()
    }

    fn option_slider(&mut self, c: &Canvas, m: Vec2, row: &Row, rect: Rect, value: i32) {
        let Rect { x, w, h, .. } = rect;
        let y = rect.y + h - 24.;
        let rail_width = if h == 24. { w * 0.5 - 6. } else { w };
        let rail = Rect::new(x + w - rail_width, y + 6., rail_width, 12.);
        let width = 39.6;
        let travel = rail.w - width;
        let handle_x = rail.x + travel * row.fraction(value);
        let over_handle = Rect::new(handle_x - 3.6, y + 1.2, width + 7.2, 21.6).contains(m);
        let over_rail = rail.contains(m);
        if self.keys.clicked() {
            if over_handle || over_rail {
                // Keep the grab point when dragging; center on clicks elsewhere on the rail.
                let offset = if over_handle {
                    m.x - handle_x
                } else {
                    width * 0.5
                };
                self.settings.slider_grab_offset = offset;
                self.settings.drag = Some((row.key, 0));
            } else if rect.contains(m) && (m.y < y || m.x < rail.x - 12.) {
                self.keys.ime_prompt_changed();
                self.settings.number = Some((row.key, row.min, row.max));
                self.settings.draft = value.to_string();
                self.selected = true;
            }
        }
        let drag = self.settings.drag.filter(|&(key, _)| key == row.key);
        if drag.is_some() {
            let next = row.absolute((m.x - rail.x - self.settings.slider_grab_offset) / travel);
            if next != value {
                self.set_row(row.key, next);
            }
        }
        let grow = if over_handle || drag.is_some() {
            1.8
        } else {
            0.
        };
        let shade = if drag.is_some() {
            0.9
        } else if over_rail || over_handle {
            1.
        } else {
            0.8
        };
        c.rounded(rail, 6., WHITE.with_alpha(0.25));
        c.rounded(
            Rect::new(handle_x, rail.y - grow, width, rail.h + 2. * grow),
            6.,
            Color([shade, shade, shade, 1.]),
        );
    }

    pub(super) fn appearance_row(
        &mut self,
        c: &Canvas,
        m: Vec2,
        row: &Row,
        rect: Rect,
        label: &str,
    ) {
        if self.settings.values.is_null() {
            self.settings.values = prefs::Preferences::panel(self);
        }
        let data = &self.settings.values[row.key];
        let Some(value) = data
            .as_i64()
            .map(|n| n as i32)
            .or_else(|| data.as_bool().map(i32::from))
        else {
            return;
        };
        let hot = rect.contains(m);
        let clicked = self.keys.clicked();
        let Rect { x, y, w, .. } = rect;
        if row.max == 1 && row.min == 0 {
            let toggle = if self.options.ui_settings_page == 4 {
                self.option_check(c, m, rect, label, value != 0)
            } else {
                check(c, rect, label, value != 0, hot);
                hot && clicked
            };
            if toggle {
                self.set_row(row.key, 1 - value);
            }
        } else if row.max >= 0xffffff {
            let swatch = Rect::new(x + w - 111.6, y, 30., 30.);
            c.outlined(&fit(c, label, w - 121.2, 15), x + 1., y + 21., 15, WHITE);
            c.rounded(
                swatch,
                4.8,
                WHITE.with_alpha(if swatch.contains(m) { 0.375 } else { 0.25 }),
            );
            let alpha = if row.max == i32::MAX {
                (value as u32 >> 24) as f32 / 255.
            } else {
                1.
            };
            c.rounded(
                Rect::new(swatch.x + 3.6, y + 3.6, 22.8, 22.8),
                4.8,
                color(value).with_alpha(alpha),
            );
            if clicked && swatch.contains(m) {
                self.settings.swatch = Some(row.key);
            }
            if small_button(
                c,
                Rect::new(x + w - 72., y + 2.4, 72., 25.2),
                language(self.locale)("Reset", "Сброс"),
                m,
            ) && clicked
            {
                self.set_row(row.key, default_color(row.key));
            }
        } else {
            let editing = self
                .settings
                .number
                .is_some_and(|(key, _, _)| key == row.key);
            let percent_label = label.strip_suffix(" (%)");
            let suffix = if percent_label.is_some()
                || row.key == "cl_text_entities_size"
                || row.max == 100
                    && row.min == 0
                    && !matches!(row.key, "cl_motd_time" | "cl_overlay_entities")
            {
                "%"
            } else {
                ""
            };
            let number = if editing {
                self.settings.draft.clone()
            } else if row.infinite_min().is_some() && value == 0 {
                "∞".into()
            } else if matches!(row.key, "cl_refresh_rate" | "gfx_refresh_rate") {
                format!("{value} {}", language(self.locale)("Hz", "Гц"))
            } else {
                format!("{value}{suffix}")
            };
            let appearance = self.options.ui_settings_page == 4;
            let split = if matches!(row.key, "cl_race_ghost_alpha" | "cl_show_others_alpha") {
                w * 0.6
            } else {
                w * 0.5
            };
            let width = if rect.h == 24. { split - 6. } else { w };
            // Keep the value visible even when the translated label needs shortening.
            let label = percent_label.unwrap_or(label);
            let title = format!("{label}: {number}");
            let min = if appearance { 10 } else { 13 };
            let size = (min..=if appearance { 15 } else { 16 })
                .rev()
                .find(|&size| c.width(&title, size) <= width)
                .unwrap_or(min);
            let label = fit(
                c,
                label,
                width - c.width(&format!(": {number}"), size),
                size,
            );
            let label_x = if appearance { x + 1. } else { x };
            if editing {
                self.number_label(c, &label, (label_x, y + 18., width), size);
            } else {
                c.outlined(&format!("{label}: {number}"), label_x, y + 18., size, WHITE);
            }
            if appearance {
                self.option_slider(c, m, row, rect, value);
                return;
            }
            let track = if rect.h == 24. {
                Rect::new(x + split + 6., y, w - split - 6., 24.)
            } else {
                Rect::new(x, y + 24., w, 24.)
            };
            c.rounded(
                Rect::new(track.x, track.y + 6., track.w, 12.),
                6.,
                WHITE.with_alpha(0.25),
            );
            c.rounded(
                Rect::new(
                    track.x + (track.w - 39.) * row.fraction(value),
                    track.y + 6.,
                    39.,
                    12.,
                ),
                6.,
                WHITE.with_alpha(if hot { 1. } else { 0.75 }),
            );
            if clicked && hot {
                if track.contains(m) {
                    self.settings.drag = Some((row.key, 0));
                } else {
                    self.keys.ime_prompt_changed();
                    self.settings.number = Some((row.key, row.min, row.max));
                    self.settings.draft = value.to_string();
                    self.selected = true;
                }
            }
            if self.settings.drag == Some((row.key, 0)) {
                let next = row.absolute(((m.x - track.x - 19.5) / (track.w - 39.)).clamp(0., 1.));
                if next != value {
                    self.set_row(row.key, next);
                }
            }
        }
    }

    pub(super) fn appearance_page(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        let c = &r.canvas;
        let tr = language(self.locale);
        let width = (right - left) / 6.;
        for (i, label) in [
            "HUD",
            tr("Chat", "Чат"),
            tr("Name Plate", "Имена"),
            tr("Hook Collisions", "Линии хука"),
            tr("Info Messages", "События"),
            tr("Laser", "Лазер"),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::new(left + i as f32 * width, 64.8, width, 24.);
            let hot = rect.contains(m);
            if hot && self.keys.clicked() {
                self.settings.sub = i;
                self.settings.drag = None;
            }
            let background = if self.settings.sub == i {
                BLACK.with_alpha(0.5)
            } else if hot {
                WHITE.with_alpha(0.25)
            } else {
                BLACK.with_alpha(0.25)
            };
            c.rounded_corners(rect, 4.8, background, [i == 0, i == 5, i == 0, i == 5]);
            let size = if c.width(label, 15) > width - 4. {
                14
            } else {
                15
            };
            c.outlined(
                label,
                rect.x + (width - c.width(label, size)) * 0.5,
                82.8,
                size,
                WHITE,
            );
        }
        let sub = self.settings.sub;
        let items = rows(self, 4, sub);
        let w = (right - left - 24.) / 2.;
        let mid = right - w;
        let title = |x, y, label: &str| c.outlined(label, x, y, 24, WHITE);
        let main_hud = |row: &&Row| {
            HUD_LEFT
                .iter()
                .chain(HUD_RIGHT)
                .any(|&(key, _)| key == row.key)
                || row.max >= 0xffffff
        };
        if sub == 0 {
            title(left, 128., "HUD");
            title(mid, 128., "DDRace HUD");
            title(left, 338., tr("Scoreboard", "Таблица счёта"));
            for (x, list) in [(left, HUD_LEFT), (mid, HUD_RIGHT)] {
                for (i, &(key, en)) in list.iter().enumerate() {
                    // Keep the reserved line when a parent option is off.
                    if (key == "cl_showhud_jumps_indicator" && self.hud.cl_showhud_ddrace == 0)
                        || (key == "cl_freezebars_alpha_inside_freeze"
                            && self.hud.cl_show_freeze_bars == 0)
                    {
                        continue;
                    }
                    if let Some(row) = items.iter().find(|r| r.key == key) {
                        self.appearance_row(
                            c,
                            m,
                            row,
                            Rect::new(
                                x,
                                142.8 + 24. * i as f32,
                                w,
                                if row.max > 1 { 48. } else { 24. },
                            ),
                            if !self.locale.is_english() {
                                row.label
                            } else {
                                en
                            },
                        );
                    }
                }
            }
            for (i, row) in items.iter().filter(|row| row.max >= 0xffffff).enumerate() {
                let en = if row.key == "cl_authed_player_color" {
                    "Authed name color in scoreboard"
                } else {
                    "Same clan color in scoreboard"
                };
                self.appearance_row(
                    c,
                    m,
                    row,
                    Rect::new(left, 352.8 + 36. * i as f32, w, 30.),
                    if !self.locale.is_english() {
                        row.label
                    } else {
                        en
                    },
                );
            }
            let extra: Vec<_> = items.iter().filter(|row| !main_hud(row)).collect();
            let lines = extra.len().div_ceil(2);
            let mut area = Rect::new(left, 430., right - left, 254.);
            let offset =
                self.settings
                    .content
                    .update(c, &self.keys, m, &mut area, lines as f32 * 24., 72.);
            let m = if area.contains(m) {
                m
            } else {
                Vec2::splat(-2000.)
            };
            c.menu_clip(Some(area));
            for (i, row) in extra.into_iter().enumerate() {
                let x = if i < lines { left } else { mid };
                let width = if i < lines { w } else { area.x + area.w - mid };
                self.appearance_row(
                    c,
                    m,
                    row,
                    Rect::new(x, area.y + (i % lines) as f32 * 24. - offset, width, 24.),
                    row.label,
                );
            }
            c.menu_clip(None);
            return;
        }
        if sub == 3 {
            title(left, 128., tr("Hook collision line", "Линия хука"));
            title(mid, 128., tr("Preview", "Предпросмотр"));
            self.hook_settings(r, m, &items, Rect::new(left, 142.8, w, 540.));
            return;
        }
        let heading = match sub {
            1 => tr("Chat", "Чат"),
            2 => tr("Name Plate", "Имена"),
            4 => tr("Info Messages", "События"),
            _ => tr("Weapons", "Оружие"),
        };
        title(left, 128., heading);
        if sub == 1 || sub == 2 || sub == 4 {
            self.appearance_details(r, m, &items, Rect::new(left, 142.8, w, 540.));
            return;
        }
        if sub == 5 {
            title(left, 326., tr("Entities", "Объекты"));
            let names = [
                "Rifle Laser",
                "Shotgun Laser",
                "Door Laser",
                "Freeze Laser",
                "Dragger",
            ];
            for (i, (pair, name)) in items.as_chunks::<2>().0.iter().zip(names).enumerate() {
                for (j, row) in pair.iter().rev().enumerate() {
                    let y = 142.8 + 72. * i as f32 + 36. * j as f32 + if i >= 2 { 54. } else { 0. };
                    let part = if j == 0 { "Outline" } else { "Inner" };
                    let label = format!("{name} {part} Color");
                    self.appearance_row(
                        c,
                        m,
                        row,
                        Rect::new(left, y, w, 36.),
                        if !self.locale.is_english() {
                            row.label
                        } else {
                            &label
                        },
                    );
                }
            }
            title(mid, 128., tr("Preview", "Предпросмотр"));
            let tick = c.start.elapsed().as_secs_f64() * 50.;
            for i in 0..5 {
                let y = 178.8 + i as f32 * 84.;
                let colors = self.options.laser(i, 0);
                let a = vec2(mid + 36., y);
                let b = vec2(right - 24., y);
                r.laser_body([a, b], colors, 0.65, 0.9, i == 2);
                match i {
                    0 | 1 => {
                        r.laser_head(b, 1.2, colors, tick);
                        let src = weapon(if i == 0 { 4 } else { 2 });
                        let size = vec2(src.w, src.h).normalize() * 72.;
                        c.sprite(&r.game, src, a, size, 0., false, WHITE);
                    }
                    2 => {
                        for p in [a, b] {
                            for (d, tint) in [(9.6, colors.0), (7.2, colors.1)] {
                                c.draw_rectangle(p.x - d, p.y - d, 2. * d, 2. * d, tint);
                            }
                        }
                    }
                    3 => {
                        let pulse = 1.2 + 0.1 * (tick * 0.5).sin() as f32;
                        for (x, scale, tint) in [(6, 1.2, colors.0), (0, 1., WHITE)] {
                            c.sprite(
                                &r.extras,
                                game_rect(x, 0, 2, 2),
                                b,
                                Vec2::splat(28.8 * pulse * scale),
                                0.,
                                false,
                                tint,
                            );
                        }
                        let skin = if self.hud.cl_show_ninja != 0 {
                            "x_ninja"
                        } else {
                            &self.config.skin
                        };
                        r.tee((skin, None, 1.), a, 1.25, 0., Default::default(), 1);
                    }
                    _ => {
                        for (scale, tint) in [(1., colors.0), (0.8, colors.1)] {
                            let pulley = |pos, size: f32, angle| {
                                c.sprite(
                                    &r.extras,
                                    game_rect(4, 0, 1, 1),
                                    pos,
                                    Vec2::splat(16.97 * size),
                                    angle,
                                    false,
                                    tint,
                                )
                            };
                            pulley(a, scale, 0.);
                            for j in 0..3 {
                                let angle = tick as f32 + j as f32 * std::f32::consts::TAU / 3.;
                                pulley(a + Vec2::from_angle(angle) * 12., scale - 0.25, angle);
                            }
                        }
                        r.tee(
                            (&self.config.skin, self.config.colors.packed(), 1.),
                            b,
                            1.25,
                            std::f32::consts::PI,
                            Default::default(),
                            0,
                        );
                    }
                }
            }
            for (i, label) in [
                tr("Set all to Rifle", "Все как у лазера"),
                tr("Reset to defaults", "По умолчанию"),
            ]
            .into_iter()
            .enumerate()
            {
                let rect = Rect::new(left, 580.8 + 36. * i as f32, w, 24.);
                let hot = rect.contains(m);
                c.rounded(rect, 6., WHITE.with_alpha(if hot { 0.75 } else { 0.5 }));
                c.outlined(
                    label,
                    left + (w - c.width(label, 15)) * 0.5,
                    rect.y + 17.,
                    15,
                    WHITE,
                );
                if hot && self.keys.clicked() {
                    self.set_lasers(&items, i == 0);
                }
            }
        }
    }

    fn appearance_details(&mut self, r: &Renderer, m: Vec2, items: &[Row], area: Rect) {
        let c = &r.canvas;
        let tr = language(self.locale);
        let Rect { x, y, w, .. } = area;
        let mid = x + w + 24.;
        let sub = self.settings.sub;
        let field = |a: &mut App, key: &str, en: &'static str, x: f32, y: f32| {
            if let Some(row) = items.iter().find(|r| r.key == key) {
                a.appearance_row(
                    c,
                    m,
                    row,
                    Rect::new(
                        x,
                        y,
                        w,
                        if key == "cl_nameplates_strong_size" {
                            48.
                        } else if row.max >= 0xffffff {
                            30.
                        } else {
                            24.
                        },
                    ),
                    if en.is_empty() {
                        row.label
                    } else {
                        tr(en, row.label)
                    },
                );
            }
        };
        if sub == 4 {
            for (i, key) in [
                "cl_show_broadcasts",
                "cl_motd_time",
                "cl_print_motd",
                "cl_print_broadcasts",
            ]
            .into_iter()
            .enumerate()
            {
                field(self, key, "", x, y + 120. + 24. * i as f32);
            }
            field(self, "cl_showkillmessages", "Show kill messages", x, y);
            field(
                self,
                "cl_show_finish_messages",
                "Show finish messages",
                x,
                y + 24.,
            );
            field(
                self,
                "cl_kill_message_normal_color",
                "Normal Color",
                x,
                y + 48.,
            );
            field(
                self,
                "cl_kill_message_highlight_color",
                "Highlight Color",
                x,
                y + 84.,
            );
            return;
        }
        if sub == 1 {
            let mode = self.hud.cl_showchat;
            for (i, label) in [
                tr("Show chat", "Показывать чат"),
                tr("Always show chat", "Всегда показывать чат"),
            ]
            .into_iter()
            .enumerate()
            {
                if mode == 0 && i == 1 {
                    continue;
                }
                let rect = Rect::new(x, y + i as f32 * 24., w, 24.);
                if self.option_check(c, m, rect, label, mode > i as u8) {
                    self.set_row(
                        "cl_showchat",
                        if i == 0 {
                            i32::from(mode == 0)
                        } else {
                            3 - i32::from(mode)
                        },
                    );
                }
            }
            for (i, (key, label)) in [
                ("cl_chat_teamcolors", "Show names in chat in team colors"),
                (
                    "cl_show_chat_friends",
                    "Show only chat messages from friends",
                ),
                (
                    "cl_show_chat_team_members_only",
                    "Show only chat messages from team members",
                ),
                ("cl_chat_old", "Use old chat style"),
                ("cl_chat_size", "Chat font size"),
                ("cl_chat_width", "Chat width"),
                ("cl_chat_background_color", "Chat background color"),
            ]
            .into_iter()
            .enumerate()
            {
                field(self, key, label, x, y + 48. + 24. * i as f32);
            }
            c.outlined(tr("Messages", "Сообщения"), mid, 128., 24, WHITE);
            for (i, (key, label)) in [
                ("cl_message_system_color", "System message"),
                ("cl_message_highlight_color", "Highlighted message"),
                ("cl_message_team_color", "Team message"),
                ("cl_message_friend_color", "Friend message"),
                ("cl_message_color", "Normal message"),
                ("cl_message_client_color", "Client message (echo)"),
            ]
            .into_iter()
            .enumerate()
            {
                let top = y + i as f32 * 36.;
                if i == 0 || i == 3 {
                    let (toggle, value) = if i == 0 {
                        ("cl_show_chat_system", self.hud.cl_show_chat_system != 0)
                    } else {
                        ("cl_message_friend", self.options.cl_message_friend != 0)
                    };
                    let rect = Rect::new(mid, top + 3., w - 120., 24.);
                    if self.option_check(c, m, rect, "", value) {
                        self.set_row(toggle, i32::from(!value));
                    }
                }
                if let Some(row) = items.iter().find(|r| r.key == key) {
                    self.appearance_row(
                        c,
                        m,
                        row,
                        Rect::new(mid + 34., top, w - 34., 30.),
                        if !self.locale.is_english() {
                            row.label
                        } else {
                            label
                        },
                    );
                }
            }
            c.outlined(tr("Preview", "Предпросмотр"), x, 448., 24, WHITE);
            c.rounded(
                Rect::new(x, 462., 2. * w + 24., 222.),
                6.,
                WHITE.with_alpha(0.1),
            );
            chat::preview(r, self, Rect::new(x, 462., 2. * w + 24., 222.));
            return;
        }
        c.outlined(tr("Preview", "Предпросмотр"), mid, 128., 24, WHITE);
        c.outlined(tr("Hook Strength", "Приоритет хука"), x, 436.4, 24, WHITE);
        c.outlined(tr("Key Presses", "Нажатия клавиш"), x, 598.4, 24, WHITE);
        let plates_top = y + 2.4;
        let strength_top = plates_top + 10. * 24. + 66.;
        let keys_top = strength_top + 4. * 24. + 66. + 2.4;
        for (key, label, line) in [
            ("cl_nameplates_size", "Name plates size", 1.),
            ("cl_nameplates_offset", "Name plates offset", 2.),
            ("cl_nameplates_clan", "Show clan above name plates", 3.),
            (
                "cl_nameplates_teamcolors",
                "Use team colors for name plates",
                5.,
            ),
            (
                "cl_nameplates_friendmark",
                "Show friend icon in name plates",
                6.,
            ),
            ("cl_nameplates_ids", "Show client IDs in name plates", 7.),
        ] {
            field(self, key, label, x, plates_top + line * 24.);
        }
        if self.hud.cl_nameplates_clan != 0 {
            field(
                self,
                "cl_nameplates_clan_size",
                "Clan plates size",
                x,
                plates_top + 4. * 24.,
            );
        }
        if self.hud.cl_nameplates_ids != 0 {
            field(
                self,
                "cl_nameplates_ids_seperate_line",
                "Show client IDs on a separate line",
                x,
                plates_top + 8. * 24.,
            );
            if self.hud.plates.cl_nameplates_ids_seperate_line != 0 {
                field(
                    self,
                    "cl_nameplates_ids_size",
                    "Client IDs size",
                    x,
                    plates_top + 9. * 24.,
                );
            }
        }
        field(self, "cl_nameplates_always", "", x, plates_top + 10. * 24.);
        let strength = self.hud.plates.cl_nameplates_strong;
        for (i, label) in [
            tr(
                "Show hook strength icon indicator",
                "Значок приоритета хука",
            ),
            tr(
                "Show hook strength number indicator",
                "Номер приоритета хука",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if strength == 0 && i == 1 {
                break;
            }
            let rect = Rect::new(x, strength_top + 24. * i as f32, w, 24.);
            if self.option_check(c, m, rect, label, strength > i as i32) {
                self.set_row(
                    "cl_nameplates_strong",
                    if i == 0 {
                        i32::from(strength == 0)
                    } else {
                        3 - strength
                    },
                );
            }
        }
        if strength != 0 {
            field(
                self,
                "cl_nameplates_strong_size",
                "Size of hook strength icon and number indicator",
                x,
                strength_top + 48.,
            );
        }
        for (top, context, ru, mode) in [
            (
                plates_top,
                "Show name plates",
                "Показывать имена",
                self.hud.cl_nameplates * 2 + self.hud.cl_nameplates_own,
            ),
            (
                keys_top,
                "Show players' key presses",
                "Нажатия игроков",
                [0, 2, 3, 1][self.hud.plates.cl_show_direction as usize],
            ),
        ] {
            let title = tr(context, ru);
            let width = w * 0.5 - 6.;
            let font = (9..=15)
                .rev()
                .find(|&n| c.width(title, n) <= width)
                .unwrap_or(9);
            c.outlined(&fit(c, title, width, font), x + 1., top + 17., font, WHITE);
            let segment = (w * 0.5 - 6.) / 4.;
            let tr = self.locale.in_context(context);
            for (i, label) in [
                tr("None", "Нет"),
                tr("Own", "Свои"),
                tr("Others", "Чужие"),
                tr("All", "Все"),
            ]
            .into_iter()
            .enumerate()
            {
                let rect = Rect::new(
                    x + w * 0.5 + 6. + i as f32 * segment,
                    top + 2.4,
                    segment,
                    19.2,
                );
                c.rounded_corners(
                    rect,
                    4.8,
                    WHITE.with_alpha(if i == mode as usize {
                        0.25
                    } else if rect.contains(m) {
                        0.75
                    } else {
                        0.5
                    }),
                    [i == 0, i == 3, i == 0, i == 3],
                );
                let font = (9..=13)
                    .rev()
                    .find(|&n| c.width(label, n) <= rect.w - 3.)
                    .unwrap_or(9);
                let label = fit(c, label, rect.w - 3., font);
                c.outlined(
                    &label,
                    rect.x + (rect.w - c.width(&label, font)) * 0.5,
                    top + 17.,
                    font,
                    WHITE,
                );
                if rect.contains(m) && self.keys.clicked() {
                    if top == plates_top {
                        self.set_row("cl_nameplates", i as i32 / 2);
                        self.set_row("cl_nameplates_own", i as i32 % 2);
                    } else {
                        self.set_row("cl_show_direction", [0, 3, 1, 2][i]);
                    }
                }
            }
        }
        if self.hud.plates.cl_show_direction != 0 {
            field(
                self,
                "cl_direction_size",
                "Size of key press icons",
                x,
                keys_top + 24.,
            );
        }
        let rect = Rect::new(mid, 660., w, 24.);
        if self.option_check(
            c,
            m,
            rect,
            tr("Preview dummy's name plate", "Показать имя Dummy"),
            self.settings.preview_dummy,
        ) {
            self.settings.preview_dummy = !self.settings.preview_dummy;
        }
        r.preview_plate(self, vec2(mid + w / 2., 463.), self.settings.preview_dummy);
    }

    fn hook_settings(&mut self, r: &Renderer, m: Vec2, items: &[Row], area: Rect) {
        let c = &r.canvas;
        let tr = language(self.locale);
        let Rect { x, y, w, .. } = area;
        let mid = x + w + 24.;
        let p = &self.hud.plates;
        for (i, (key, value, label, always)) in [
            (
                "cl_show_hook_coll_own",
                p.cl_show_hook_coll_own,
                tr(
                    "Show own player's hook collision line",
                    "Показывать свою линию хука",
                ),
                tr(
                    "Always show own player's hook collision line",
                    "Всегда показывать свою линию хука",
                ),
            ),
            (
                "cl_show_hook_coll_other",
                p.cl_show_hook_coll_other,
                tr(
                    "Show other players' hook collision lines",
                    "Показывать чужие линии хука",
                ),
                tr(
                    "Always show other players' hook collision lines",
                    "Всегда показывать чужие линии хука",
                ),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            for (j, label) in [label, always].into_iter().enumerate() {
                if j == 1 && value == 0 {
                    continue;
                }
                let rect = Rect::new(x, y + 48. * i as f32 + 24. * j as f32, w, 24.);
                if self.option_check(c, m, rect, label, value > j as i32) {
                    self.set_row(
                        key,
                        if j == 0 {
                            i32::from(value == 0)
                        } else {
                            3 - value
                        },
                    );
                }
            }
        }
        c.outlined(
            tr("Colors of the hook collision line:", "Цвета линии хука:"),
            x + 1.,
            407.,
            15,
            WHITE,
        );
        let mut top = y + 96.;
        for row in items {
            let label = match row.key {
                "cl_hook_coll_size" => "Width of your own hook collision line",
                "cl_hook_coll_size_other" => "Width of others' hook collision line",
                "cl_hook_coll_alpha" => "Hook collision line opacity",
                "cl_hook_coll_color_no_coll" => "When nothing is hookable",
                "cl_hook_coll_color_hookable_coll" => "When something is hookable",
                "cl_hook_coll_color_tee_coll" => "When a Tee is hookable",
                "cl_hook_coll_tip_color" => "Hook collision line tip",
                _ => continue,
            };
            let h = if row.max >= 0xffffff {
                top = top.max(y + 276.);
                36.
            } else {
                48.
            };
            self.appearance_row(
                c,
                m,
                row,
                Rect::new(x, top, w, h),
                if row.max >= 0xffffff {
                    self.locale.in_context("Hook collision line color")(label, row.label)
                } else if !self.locale.is_english() {
                    row.label
                } else {
                    label
                },
            );
            top += h;
        }
        let p = &self.hud.plates;
        let alpha = p.cl_hook_coll_alpha as f32 / 100.;
        let tee = |x, y, dummy| {
            let cfg = &self.config;
            let (skin, colors) = if dummy {
                (&cfg.dummy_skin, cfg.dummy_colors)
            } else {
                (&cfg.skin, cfg.colors)
            };
            r.tee(
                (skin, colors.packed(), 1.),
                vec2(x, y),
                1.25 * 50. / 64.,
                0.,
                Default::default(),
                0,
            );
        };
        for (i, index) in [0, 1, 2, 2, 0].into_iter().enumerate() {
            let y = 178.8 + 84. * i as f32;
            let start = mid + 36.;
            let end = start + w - 180.;
            let other = i == 3;
            let size = if other {
                p.cl_hook_coll_size_other
            } else {
                p.cl_hook_coll_size
            };
            let thickness = if size == 0 {
                1.
            } else {
                0.6 * (size + 1) as f32
            };
            let tint = |idx: usize| {
                let packed = self.hud.packed_colors[idx];
                let mut col = color(packed as i32);
                if self.settings.hook_pressed && !other && idx != 3 {
                    for v in &mut col.0[..3] {
                        *v = 1. - *v;
                    }
                }
                col.with_alpha(if idx == 3 {
                    alpha * (packed >> 24) as f32 / 255.
                } else {
                    alpha
                })
            };
            c.draw_line(
                start,
                y,
                if i < 2 { end } else { end - 18. },
                y,
                thickness,
                tint(index),
            );
            tee(start, y, other);
            match i {
                0 | 1 => r.editor_tile(
                    if i == 0 { 3 } else { 1 },
                    0,
                    vec2(end - 4.8, y + 1.2),
                    38.4,
                    1.,
                ),
                2 | 3 => tee(end - 6., y, !other),
                _ => c.draw_line(end - 18., y, end, y, thickness, tint(3)),
            }
        }
        let rect = Rect::new(mid, 568.8, w, 24.);
        if self.option_check(
            c,
            m,
            rect,
            tr(
                "Preview 'Hook collisions' being pressed",
                "Инверсия при нажатии S",
            ),
            self.settings.hook_pressed,
        ) {
            self.settings.hook_pressed = !self.settings.hook_pressed;
        }
    }
}
