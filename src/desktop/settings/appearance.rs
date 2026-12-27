use super::*;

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
    c.outlined(
        label,
        rect.x + (rect.w - c.width(label, 15)) * 0.5,
        rect.y + rect.h * 0.5 + 5.,
        15,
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
    pub(super) fn sound_page(&mut self, c: &Canvas, m: Vec2, left: f32, right: f32) {
        if self.muted || self.keys.pressed(KeyCode::PageUp) {
            self.settings.page = 0;
        } else if self.keys.pressed(KeyCode::PageDown) {
            self.settings.page = 1;
        }
        let mut y = 64.;
        for row in rows(self, 7, 0) {
            let extra = matches!(
                row.key,
                "cl_threadsoundloading" | "snd_rate" | "snd_buffer_size"
            );
            if extra != (self.settings.page == 1) {
                continue;
            }
            if row.max > 1 {
                y += 6.;
            }
            self.sound_row(c, m, &row, Rect::new(left, y, right - left, 24.));
            if self.muted {
                self.settings.page = 0;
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
        // DDNet's 600-unit UI is rendered on a 720-unit canvas.
        let Rect { x, y, w, .. } = rect;
        let hot = rect.contains(m);
        if row.max == 1 {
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
            if value != 0 {
                for (width, color) in [(4., BLACK.with_alpha(0.5)), (2.4, WHITE)] {
                    for d in [-5., 5.] {
                        c.draw_line(x + 7., y + 12. - d, x + 17., y + 12. + d, width, color);
                    }
                }
            }
            c.outlined(&fit(c, row.label, w - 30., 15), x + 30., y + 17., 15, WHITE);
            if hot && self.keys.clicked() {
                self.set_row(row.key, 1 - value);
            }
            return;
        }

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
        let half = w * 0.5 - 6.;
        c.outlined(
            &fit(c, &title, half, 15),
            x,
            y + 17.,
            15,
            if editing { MINT } else { WHITE },
        );
        let rail = Rect::new(x + w - half, y + 6., half, 12.);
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
                self.settings.sound_grab_offset = offset;
                self.settings.drag = Some((row.key, 0));
            } else if hot && m.x < x + half {
                self.settings.number = Some((row.key, row.min, row.max));
                self.settings.draft = value.to_string();
                self.selected = true;
            }
        }
        let drag = self.settings.drag.filter(|&(key, _)| key == row.key);
        if drag.is_some() {
            let next = row.absolute((m.x - rail.x - self.settings.sound_grab_offset) / travel);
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
            check(c, rect, label, value != 0, hot);
            if hot && clicked {
                self.set_row(row.key, 1 - value);
            }
        } else if row.max >= 0xffffff {
            let swatch = Rect::new(x + w - 112., y, 30., 30.);
            c.outlined(&fit(c, label, w - 120., 16), x, y + 21., 16, WHITE);
            c.rounded(
                swatch,
                4.,
                WHITE.with_alpha(if swatch.contains(m) { 0.6 } else { 0.25 }),
            );
            let alpha = if row.max == i32::MAX {
                (value as u32 >> 24) as f32 / 255.
            } else {
                1.
            };
            c.rounded(
                Rect::new(swatch.x + 4., y + 4., 22., 22.),
                3.,
                color(value).with_alpha(alpha),
            );
            if clicked && swatch.contains(m) {
                self.settings.swatch = Some(row.key);
            }
            if small_button(
                c,
                Rect::new(x + w - 72., y + 3., 72., 24.),
                language(self.ru)("Reset", "Сброс"),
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
            let suffix = if row.key == "cl_text_entities_size"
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
                format!("{value} {}", language(self.ru)("Hz", "Гц"))
            } else {
                format!("{value}{suffix}")
            };
            let title = format!("{label}: {number}");
            c.outlined(
                &fit(c, &title, if rect.h == 24. { w * 0.51 } else { w }, 16),
                x,
                y + 18.,
                16,
                if editing { MINT } else { WHITE },
            );
            let track = if rect.h == 24. {
                Rect::new(x + w * 0.5 + 6., y, w * 0.5 - 6., 24.)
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
        let tr = language(self.ru);
        let width = (right - left) / 6.;
        c.rounded(
            Rect::new(left, 64., right - left, 24.),
            5.,
            BLACK.with_alpha(0.25),
        );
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
            let rect = Rect::new(left + i as f32 * width, 64., width, 24.);
            let hot = rect.contains(m);
            if hot && self.keys.clicked() {
                self.settings.sub = i;
                self.settings.page = 0;
                self.settings.drag = None;
            }
            if hot || self.settings.sub == i {
                c.draw_rectangle(
                    rect.x,
                    64.,
                    width,
                    24.,
                    if hot { WHITE } else { BLACK }.with_alpha(0.25),
                );
            }
            let size = if c.width(label, 16) > width - 4. {
                14
            } else {
                16
            };
            c.outlined(
                label,
                rect.x + (width - c.width(label, size)) * 0.5,
                82.,
                size,
                WHITE,
            );
        }
        let sub = self.settings.sub;
        let mut items = rows(self, 4, sub);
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
            if self.settings.page != 0 || m.y >= 620. {
                paginate(c, &self.keys, m, &mut self.settings.page, 2, left, 640.);
            } else if self.keys.pressed(KeyCode::PageDown) || self.keys.wheel < 0. {
                self.settings.page = 1;
            }
            if self.settings.page == 0 {
                title(left, 128., "HUD");
                title(mid, 128., "DDRace HUD");
                title(left, 338., tr("Scoreboard", "Таблица счёта"));
                for (x, list) in [(left, HUD_LEFT), (mid, HUD_RIGHT)] {
                    for (i, &(key, en)) in list.iter().enumerate() {
                        if let Some(row) = items.iter().find(|r| r.key == key) {
                            self.appearance_row(
                                c,
                                m,
                                row,
                                Rect::new(
                                    x,
                                    142. + 24. * i as f32,
                                    w,
                                    if row.max > 1 { 48. } else { 24. },
                                ),
                                if self.ru { row.label } else { en },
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
                        Rect::new(left, 352. + 36. * i as f32, w, 30.),
                        if self.ru { row.label } else { en },
                    );
                }
                return;
            }
            for page in 1..=4 {
                items.extend(rows(self, 4, page).into_iter().filter(|row| {
                    matches!(
                        row.key,
                        "cl_video_showchat"
                            | "cl_video_show_direction"
                            | "cl_video_show_hook_coll_other"
                            | "cl_nameplates_always"
                            | "cl_show_broadcasts"
                            | "cl_motd_time"
                            | "cl_print_motd"
                            | "cl_print_broadcasts"
                    )
                }));
            }
        }
        if sub == 3 {
            title(left, 128., tr("Hook collision line", "Линия хука"));
            title(mid, 128., tr("Preview", "Предпросмотр"));
            self.hook_settings(r, m, &items, Rect::new(left, 142., w, 540.));
            return;
        }
        let heading = match sub {
            0 => tr("Additional HUD settings", "Дополнительно"),
            1 => tr("Chat", "Чат"),
            2 => tr("Name Plate", "Имена"),
            4 => tr("Info Messages", "События"),
            _ => tr("Weapons", "Оружие"),
        };
        title(left, 128., heading);
        if sub == 1 || sub == 2 || sub == 4 {
            self.appearance_details(r, m, &items, Rect::new(left, 142., w, 540.));
            return;
        }
        let mut x = left;
        let mut y = 142.;
        if sub == 5 {
            title(left, 326., tr("Entities", "Объекты"));
            for (i, pair) in items.as_chunks::<2>().0.iter().enumerate() {
                for (j, row) in pair.iter().rev().enumerate() {
                    let y = 142. + 72. * i as f32 + 36. * j as f32 + if i >= 2 { 54. } else { 0. };
                    self.appearance_row(c, m, row, Rect::new(left, y, w, 36.), row.label);
                }
            }
        }
        for row in items
            .iter()
            .filter(|row| sub != 5 && (sub != 0 || !main_hud(row)))
        {
            let h = 24.;
            if y + h > 620. && x == left {
                x = mid;
                y = 142.;
            }
            self.appearance_row(c, m, row, Rect::new(x, y, w, h), row.label);
            y += h;
        }
        if sub == 5 {
            title(mid, 128., tr("Preview", "Предпросмотр"));
            for i in 0..5 {
                let y = 178. + i as f32 * 84.;
                let colors = self.options.laser(i, 0);
                let a = vec2(mid + 36., y);
                let b = vec2(right - 24., y);
                r.laser_body([a, b], colors, 0.65, 0.9, i == 2);
                if matches!(i, 0 | 1 | 3) {
                    r.laser_head(b, 1., colors, 0.);
                }
                match i {
                    0 | 1 => r.weapon_icon(if i == 0 { 4 } else { 2 }, a),
                    2 => {
                        for p in [a, b] {
                            c.draw_rectangle(p.x - 8., p.y - 8., 16., 16., colors.1);
                        }
                    }
                    3 => r.tee(("x_ninja", None, 1.), a, 1.25, 0., Default::default(), 4),
                    _ => {
                        for p in [a, a + vec2(-10., 5.), a + vec2(10., 5.), a + vec2(0., -11.)] {
                            c.draw_circle(p.x, p.y, 5., colors.1);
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
                if small_button(c, Rect::new(left, 582. + 36. * i as f32, w, 24.), label, m)
                    && self.keys.clicked()
                {
                    self.set_lasers(&items, i == 0);
                }
            }
        }
    }

    fn appearance_details(&mut self, r: &Renderer, m: Vec2, items: &[Row], area: Rect) {
        let c = &r.canvas;
        let tr = language(self.ru);
        let Rect { x, y, w, .. } = area;
        let mid = x + w + 24.;
        let sub = self.settings.sub;
        let field = |a: &mut App, key: &str, en: &str, x: f32, y: f32| {
            if let Some(row) = items.iter().find(|r| r.key == key) {
                a.appearance_row(
                    c,
                    m,
                    row,
                    Rect::new(x, y, w, if row.max >= 0xffffff { 30. } else { 24. }),
                    if a.ru || en.is_empty() { row.label } else { en },
                );
            }
        };
        if sub == 4 {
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
                check(c, rect, label, mode > i as u8, rect.contains(m));
                if self.keys.clicked() && rect.contains(m) {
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
                    check(c, rect, "", value, rect.contains(m));
                    if rect.contains(m) && self.keys.clicked() {
                        self.set_row(toggle, i32::from(!value));
                    }
                }
                if let Some(row) = items.iter().find(|r| r.key == key) {
                    self.appearance_row(
                        c,
                        m,
                        row,
                        Rect::new(mid + 34., top, w - 34., 30.),
                        if self.ru { row.label } else { label },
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
        c.outlined(tr("Hook Strength", "Приоритет хука"), x, 431., 24, WHITE);
        c.outlined(tr("Key Presses", "Нажатия клавиш"), x, 592., 24, WHITE);
        for (key, label, top) in [
            ("cl_nameplates_size", "Name plates size", 166.),
            ("cl_nameplates_offset", "Name plates offset", 190.),
            ("cl_nameplates_clan", "Show clan above name plates", 214.),
            (
                "cl_nameplates_teamcolors",
                "Use team colors for name plates",
                262.,
            ),
            (
                "cl_nameplates_friendmark",
                "Show friend icon in name plates",
                286.,
            ),
            ("cl_nameplates_ids", "Show client IDs in name plates", 310.),
            ("cl_direction_size", "Size of key press icons", 634.),
        ] {
            field(self, key, label, x, top);
        }
        if self.hud.cl_nameplates_clan != 0 {
            field(self, "cl_nameplates_clan_size", "Clan size", x, 238.);
        }
        if self.hud.cl_nameplates_ids != 0 {
            field(
                self,
                "cl_nameplates_ids_seperate_line",
                "IDs on a separate line",
                x,
                334.,
            );
            field(self, "cl_nameplates_ids_size", "ID size", x, 358.);
        }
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
            let rect = Rect::new(x, 448. + 24. * i as f32, w, 24.);
            check(c, rect, label, strength > i as i32, rect.contains(m));
            if rect.contains(m) && self.keys.clicked() {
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
            field(self, "cl_nameplates_strong_size", "Icon size", x, 496.);
        }
        for (top, label, mode) in [
            (
                142.,
                tr("Show name plates", "Показывать имена"),
                self.hud.cl_nameplates * 2 + self.hud.cl_nameplates_own,
            ),
            (
                610.,
                tr("Show players' key presses", "Нажатия игроков"),
                [0, 2, 3, 1][self.hud.plates.cl_show_direction as usize],
            ),
        ] {
            c.outlined(label, x, top + 18., 16, WHITE);
            for (i, label) in [
                tr("None", "Нет"),
                tr("Own", "Свои"),
                tr("Others", "Чужие"),
                tr("All", "Все"),
            ]
            .into_iter()
            .enumerate()
            {
                let rect = Rect::new(x + w * (0.52 + i as f32 * 0.12), top + 2., w * 0.12, 20.);
                c.rounded(
                    rect,
                    4.,
                    WHITE.with_alpha(if i == mode as usize { 0.25 } else { 0.5 }),
                );
                c.outlined(
                    label,
                    rect.x + (rect.w - c.width(label, 13)) * 0.5,
                    top + 17.,
                    13,
                    WHITE,
                );
                if rect.contains(m) && self.keys.clicked() {
                    if top == 142. {
                        self.set_row("cl_nameplates", i as i32 / 2);
                        self.set_row("cl_nameplates_own", i as i32 % 2);
                    } else {
                        self.set_row("cl_show_direction", [0, 3, 1, 2][i]);
                    }
                }
            }
        }
        let rect = Rect::new(mid, 652., w, 24.);
        check(
            c,
            rect,
            tr("Preview dummy's name plate", "Показать имя Dummy"),
            self.settings.preview_dummy,
            rect.contains(m),
        );
        if rect.contains(m) && self.keys.clicked() {
            self.settings.preview_dummy = !self.settings.preview_dummy;
        }
        r.preview_plate(self, vec2(mid + w / 2., 450.), self.settings.preview_dummy);
    }

    fn hook_settings(&mut self, r: &Renderer, m: Vec2, items: &[Row], area: Rect) {
        let c = &r.canvas;
        let tr = language(self.ru);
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
                check(c, rect, label, value > j as i32, rect.contains(m));
                if rect.contains(m) && self.keys.clicked() {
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
            x,
            406.,
            16,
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
                top = top.max(418.);
                36.
            } else {
                48.
            };
            self.appearance_row(
                c,
                m,
                row,
                Rect::new(x, top, w, h),
                if self.ru { row.label } else { label },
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
                1.25,
                0.,
                Default::default(),
                0,
            );
        };
        for (i, index) in [0, 1, 2, 2, 0].into_iter().enumerate() {
            let y = 178. + 84. * i as f32;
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
                if self.settings.hook_pressed && !other {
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
                0 | 1 => r.editor_tile(if i == 0 { 3 } else { 1 }, 0, vec2(end - 4., y), 38.4, 1.),
                2 | 3 => tee(end - 6., y, !other),
                _ => c.draw_line(end - 18., y, end, y, thickness, tint(3)),
            }
        }
        let rect = Rect::new(mid, 568., w, 24.);
        check(
            c,
            rect,
            tr(
                "Preview 'Hook collisions' being pressed",
                "Инверсия при нажатии S",
            ),
            self.settings.hook_pressed,
            rect.contains(m),
        );
        if rect.contains(m) && self.keys.clicked() {
            self.settings.hook_pressed = !self.settings.hook_pressed;
        }
    }
}
