use super::*;
use appearance::{check, small_button};

impl App {
    pub(super) fn ddnet_page(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        let c = &r.canvas;
        let tr = language(self.locale);
        let click = self.keys.clicked();
        if self.settings.field.is_some() && (self.keys.enter() || click) && !self.commit_profile() {
            return;
        }
        let items = rows(self, 8, 0);
        let camera = [
            "zoom",
            "cl_smooth_zoom_time",
            "cl_limit_max_zoom_level",
            "cl_spec_auto_sync",
            "cl_smooth_spectating_time",
            "cl_multiview_sensitivity",
            "cl_multiview_zoom_smoothness",
        ];
        let prediction_rows = [
            "cl_predict",
            "cl_predict_dummy",
            "cl_sub_tick_aiming",
            "cl_antiping_gunfire",
            "cl_antiping_preinput",
            "cl_antiping_smooth",
            "cl_antiping_limit",
            "cl_antiping_percent",
            "cl_predict_freeze",
        ];
        let mut area = Rect::new(left, 64., right - left, 620.);
        let offset = self
            .settings
            .content
            .update(c, &self.keys, m, &mut area, 938. - 64., 120.);
        c.menu_clip(Some(area));
        let m = if area.contains(m) {
            m
        } else {
            Vec2::splat(-2000.)
        };
        let w = (area.w - 24.) / 2.;
        let x = left + w + 24.;
        self.import_button(c, m, Rect::new(left, 214. - offset, w, 30.));
        if small_button(
            c,
            Rect::new(left, 250. - offset, w, 30.),
            tr(
                "Add missing DDNet bindings",
                "Добавить недостающие бинды DDNet",
            ),
            m,
        ) && click
        {
            self.import_missing_bindings();
        }
        let join = Rect::new(x, 847. - offset, w, 24.);
        let map = Rect::new(left + 120., 862. - offset, w - 198., 24.);
        for (x, y, label) in [
            (left, 91., tr("Demo", "Демо")),
            (x, 91., tr("Ghost", "Призрак")),
            (left, 319., tr("Gameplay", "Игра")),
            (left, 775., tr("Background", "Фон")),
            (x, 775., tr("Miscellaneous", "Разное")),
        ] {
            c.outlined(label, x, y - offset, 24, WHITE);
        }
        let row = |a: &mut App, key: &str, x, y, w, label: &str| {
            let item = items.iter().find(|row| row.key == key).unwrap();
            a.appearance_row(c, m, item, Rect::new(x, y - offset, w, 24.), label);
        };
        row(
            self,
            "cl_auto_race_record",
            left,
            106.,
            w,
            tr(
                "Save the best demo of each race",
                "Сохранять лучшее демо каждой гонки",
            ),
        );
        row(
            self,
            "cl_replays",
            left,
            130.,
            w,
            tr("Enable replays", "Включить повторы"),
        );
        if self.config.replays {
            row(
                self,
                "cl_replay_length",
                left,
                154.,
                w,
                tr("Default length", "Длительность"),
            );
        }
        row(
            self,
            "cl_race_ghost",
            x,
            106.,
            w,
            tr("Enable ghost", "Включить призрака"),
        );
        if self.config.ghosts {
            row(
                self,
                "cl_race_show_ghost",
                x,
                130.,
                w / 2.,
                tr("Show ghost", "Показывать призрака"),
            );
            row(
                self,
                "cl_race_ghost_alpha",
                x + w / 2.,
                130.,
                w / 2.,
                tr("Opacity", "Видимость"),
            );
            row(
                self,
                "cl_race_save_ghost",
                x,
                154.,
                w,
                tr("Save ghost", "Сохранять призрака"),
            );
            if self.save_ghost {
                row(
                    self,
                    "cl_race_ghost_save_best",
                    x,
                    178.,
                    w,
                    tr("Only save improvements", "Сохранять только улучшения"),
                );
            }
        }
        row(
            self,
            "cl_overlay_entities",
            left,
            334.,
            w,
            tr("Overlay entities", "Игровые тайлы"),
        );
        row(
            self,
            "cl_text_entities",
            left,
            358.,
            w / 2.,
            tr("Show text entities", "Подписи тайлов"),
        );
        if self.options.cl_text_entities != 0 {
            row(
                self,
                "cl_text_entities_size",
                left + w / 2.,
                358.,
                w / 2.,
                tr("Size", "Размер"),
            );
        }
        for (mode, y, label) in [
            (1, 382., tr("Show others", "Показать других")),
            (
                2,
                406.,
                tr(
                    "Show others (own team only)",
                    "Показывать только свою команду",
                ),
            ),
        ] {
            let active = self.keys.camera.cl_show_others == mode;
            let b = Rect::new(left, y - offset, if mode == 1 { w / 2. } else { w }, 24.);
            check(c, b, label, active, b.contains(m));
            if b.contains(m) && click {
                self.set_row("cl_show_others", if active { 0 } else { mode });
            }
        }
        row(
            self,
            "cl_show_others_alpha",
            left + w / 2.,
            382.,
            w / 2.,
            tr("Opacity", "Видимость"),
        );
        row(
            self,
            "cl_showquads",
            left,
            430.,
            w,
            tr(
                "Show background quads",
                "Показывать фоновые четырёхугольники",
            ),
        );
        row(
            self,
            "cl_default_zoom",
            left,
            454.,
            w,
            tr("Default zoom", "Масштаб камеры"),
        );
        row(
            self,
            "cl_prediction_margin",
            x,
            334.,
            w,
            tr("Prediction margin", "Запас предсказания"),
        );
        row(
            self,
            "cl_predict_events",
            x,
            358.,
            w,
            tr(
                "Predict events (experimental)",
                "Предсказывать события (экспериментально)",
            ),
        );
        row(self, "cl_antiping", x, 382., w, "AntiPing");
        let prediction = self.config.prediction_options;
        if prediction.get("cl_antiping") == Some(1) {
            let mode = prediction.get("cl_antiping_players").unwrap();
            c.outlined(
                tr(
                    "AntiPing: predict other players",
                    "Предсказывать других игроков",
                ),
                x,
                424. - offset,
                16,
                WHITE,
            );
            let predict = self.locale.in_context("AntiPing: predict other players");
            for (i, label) in [
                predict("Off", "Выкл."),
                predict("All", "Всех"),
                predict("Interact", "При контакте"),
            ]
            .into_iter()
            .enumerate()
            {
                let b = Rect::new(x + i as f32 * w / 3., 430. - offset, w / 3., 24.);
                if small_button(c, b, label, m) && click {
                    self.set_row("cl_antiping_players", i as i32);
                }
                if i as i32 == mode.min(2) {
                    c.rounded(b, 5., WHITE.with_alpha(0.25));
                }
            }
            let mut y = 454.;
            if mode >= 2 {
                let b = Rect::new(x, y - offset, w, 24.);
                check(
                    c,
                    b,
                    tr(
                        "Always predict frozen players",
                        "Всегда предсказывать замороженных",
                    ),
                    mode == 3,
                    b.contains(m),
                );
                if b.contains(m) && click {
                    self.set_row("cl_antiping_players", if mode == 3 { 2 } else { 3 });
                }
                y += 24.;
            }
            row(
                self,
                "cl_antiping_weapons",
                x,
                y,
                w,
                tr(
                    "AntiPing: predict weapons",
                    "AntiPing: предсказывать оружие",
                ),
            );
            row(
                self,
                "cl_antiping_grenade",
                x,
                y + 24.,
                w,
                tr(
                    "AntiPing: predict grenade paths",
                    "AntiPing: предсказывать гранаты",
                ),
            );
        }
        row(
            self,
            "cl_background_color",
            left,
            790.,
            w,
            tr("Regular background color", "Цвет обычного фона"),
        );
        row(
            self,
            "cl_background_entities_color",
            left,
            826.,
            w,
            tr("Entities background color", "Цвет фона игровых тайлов"),
        );
        c.outlined(tr("Map", "Карта"), left, 880. - offset, 16, WHITE);
        if small_button(
            c,
            Rect::new(x, 790. - offset, w, 24.),
            tr(
                "New random timeout code",
                "Новый случайный код восстановления",
            ),
            m,
        ) && click
            && let Err(e) = self.command("reset cl_timeout_seed")
        {
            self.settings.error = e.to_string();
        }
        c.outlined(tr("Run on join", "При входе"), x, 839. - offset, 16, WHITE);
        if self.settings.field == Some(3) {
            let step = isize::from(self.keys.pressed(KeyCode::ArrowDown))
                - isize::from(self.keys.pressed(KeyCode::ArrowUp));
            if step != 0 {
                self.entity_background.cycle(
                    self.config.maps.as_deref(),
                    &mut self.settings.draft,
                    step,
                );
                self.selected = true;
            }
        }
        for (i, b, value, limit) in [
            (2, join, &self.config.join.run_on_join, 99),
            (3, map, &self.entity_background.name, 500),
        ] {
            if click && b.contains(m) {
                self.keys.ime_prompt_changed();
                self.settings.field = Some(i);
                self.settings.draft.clone_from(value);
                self.selected = true;
            }
            let active = self.settings.field == Some(i);
            let line = if active {
                self.keys
                    .edit(&mut self.settings.draft, limit, &mut self.selected);
                &self.settings.draft
            } else if i == 2 && value.is_empty() {
                tr(
                    "Chat command (e.g. showall 1)",
                    "Команда чата (например, showall 1)",
                )
            } else {
                value
            };
            c.rounded(b, 4., WHITE.with_alpha(if active { 0.65 } else { 0.5 }));
            if !active
                || !self.keys.draw_ime_tail(
                    c,
                    line,
                    self.selected,
                    (b.x + 4., b.y + 17., b.w - 8.),
                    16,
                )
            {
                let shown = if active {
                    let (shown, width) = c.visible_input(line, line.len(), 16, b.w - 9.);
                    if self.selected {
                        c.draw_rectangle(b.x + 4., b.y + 2., width, 20., BLUE);
                    } else {
                        c.draw_rectangle(b.x + 4. + width, b.y + 3., 1., 18., WHITE);
                    }
                    shown.to_owned()
                } else {
                    fit(c, line, b.w - 8., 16)
                };
                c.outlined(&shown, b.x + 4., b.y + 17., 16, WHITE);
            }
        }
        if small_button(
            c,
            Rect::new(left + w - 72., 862. - offset, 32., 24.),
            "\u{f01e}",
            m,
        ) && click
        {
            let name = self.entity_background.name.clone();
            if let Err(e) = self.entity_background.select(&name) {
                self.settings.error = e.to_string();
            }
        }
        if small_button(
            c,
            Rect::new(left + w - 32., 862. - offset, 32., 24.),
            "\u{f07b}",
            m,
        ) && click
        {
            self.settings.error = editor::directory()
                .and_then(files::directory)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        let b = Rect::new(left, 890. - offset, w, 24.);
        let current = self.entity_background.name == "%current%";
        check(
            c,
            b,
            tr(
                "Use current map as background",
                "Текущая карта в качестве фона",
            ),
            current,
            b.contains(m),
        );
        if b.contains(m) && click {
            let _ = self
                .entity_background
                .select(if current { "" } else { "%current%" });
        }
        row(
            self,
            "cl_background_show_tiles_layers",
            left,
            914.,
            w,
            tr(
                "Show tiles layers from BG map",
                "Показать тайлы фоновой карты",
            ),
        );
        for (x, y, group) in [
            (left, 478., camera.as_slice()),
            (x, 526., prediction_rows.as_slice()),
            (
                x,
                202.,
                &[
                    "cl_race_ghost_strict_map",
                    "cl_race_ghost_server_control",
                    "gh_sort",
                    "gh_sort_order",
                ][..],
            ),
        ] {
            for (i, &key) in group.iter().enumerate() {
                let item = items.iter().find(|row| row.key == key).unwrap();
                self.appearance_row(
                    c,
                    m,
                    item,
                    Rect::new(x, y + 24. * i as f32 - offset, w, 24.),
                    item.label,
                );
            }
        }
        c.menu_clip(None);
    }
}
