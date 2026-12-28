use super::*;
use appearance::{check, small_button};

impl App {
    pub(super) fn ddnet_page(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        if self.keys.pressed(KeyCode::PageDown) && self.settings.sub == 0 && self.commit_profile() {
            self.settings.sub = 1;
            self.keys.reset();
        } else if self.keys.pressed(KeyCode::PageUp) && self.settings.page == 0 {
            self.settings.sub = 0;
        }
        if self.settings.sub == 1 {
            self.option_page(r, m, 8);
            return;
        }
        let c = &r.canvas;
        let tr = language(self.locale);
        let w = (right - left - 24.) / 2.;
        let x = right - w;
        let click = self.keys.clicked();
        let join = Rect::new(x, 523., w, 24.);
        let map = Rect::new(left + 120., 538., w - 198., 24.);
        if self.settings.field.is_some() && (self.keys.enter() || click) && !self.commit_profile() {
            return;
        }
        let mut items = rows(self, 8, 0);
        items.extend(rows(self, 6, 0));
        for (x, y, label) in [
            (left, 91., tr("Demo", "Демо")),
            (x, 91., tr("Ghost", "Призрак")),
            (left, 223., tr("Gameplay", "Игра")),
            (left, 451., tr("Background", "Фон")),
            (x, 451., tr("Miscellaneous", "Разное")),
        ] {
            c.outlined(label, x, y, 24, WHITE);
        }
        let row = |a: &mut App, key: &str, x, y, w, label: &str| {
            let item = items.iter().find(|row| row.key == key).unwrap();
            a.appearance_row(c, m, item, Rect::new(x, y, w, 24.), label);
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
            238.,
            w,
            tr("Overlay entities", "Игровые тайлы"),
        );
        row(
            self,
            "cl_text_entities",
            left,
            262.,
            w / 2.,
            tr("Show text entities", "Подписи тайлов"),
        );
        if self.options.cl_text_entities != 0 {
            row(
                self,
                "cl_text_entities_size",
                left + w / 2.,
                262.,
                w / 2.,
                tr("Size", "Размер"),
            );
        }
        for (mode, y, label) in [
            (1, 286., tr("Show others", "Показать других")),
            (
                2,
                310.,
                tr(
                    "Show others (own team only)",
                    "Показывать только свою команду",
                ),
            ),
        ] {
            let active = self.keys.camera.cl_show_others == mode;
            let b = Rect::new(left, y, if mode == 1 { w / 2. } else { w }, 24.);
            check(c, b, label, active, b.contains(m));
            if b.contains(m) && click {
                self.set_row("cl_show_others", if active { 0 } else { mode });
            }
        }
        row(
            self,
            "cl_show_others_alpha",
            left + w / 2.,
            286.,
            w / 2.,
            tr("Opacity", "Видимость"),
        );
        row(
            self,
            "cl_showquads",
            left,
            334.,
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
            358.,
            w,
            tr("Default zoom", "Масштаб камеры"),
        );
        row(
            self,
            "cl_prediction_margin",
            x,
            238.,
            w,
            tr("Prediction margin", "Запас предсказания"),
        );
        row(
            self,
            "cl_predict_events",
            x,
            262.,
            w,
            tr(
                "Predict events (experimental)",
                "Предсказывать события (экспериментально)",
            ),
        );
        row(self, "cl_antiping", x, 286., w, "AntiPing");
        let prediction = self.config.prediction_options;
        if prediction.get("cl_antiping") == Some(1) {
            let mode = prediction.get("cl_antiping_players").unwrap();
            c.outlined(
                tr(
                    "AntiPing: predict other players",
                    "Предсказывать других игроков",
                ),
                x,
                328.,
                16,
                WHITE,
            );
            for (i, label) in [
                tr("Off", "Выкл."),
                tr("All", "Всех"),
                tr("Interact", "При контакте"),
            ]
            .into_iter()
            .enumerate()
            {
                let b = Rect::new(x + i as f32 * w / 3., 334., w / 3., 24.);
                if small_button(c, b, label, m) && click {
                    self.set_row("cl_antiping_players", i as i32);
                }
                if i as i32 == mode.min(2) {
                    c.rounded(b, 5., WHITE.with_alpha(0.25));
                }
            }
            let mut y = 358.;
            if mode >= 2 {
                let b = Rect::new(x, y, w, 24.);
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
            466.,
            w,
            tr("Regular background color", "Цвет обычного фона"),
        );
        row(
            self,
            "cl_background_entities_color",
            left,
            502.,
            w,
            tr("Entities background color", "Цвет фона игровых тайлов"),
        );
        c.outlined(tr("Map", "Карта"), left, 556., 16, WHITE);
        if small_button(
            c,
            Rect::new(x, 466., w, 24.),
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
        c.outlined(tr("Run on join", "При входе"), x, 515., 16, WHITE);
        for (i, b, value, limit) in [
            (2, join, &self.config.join.run_on_join, 99),
            (3, map, &self.entity_background.name, 500),
        ] {
            if click && b.contains(m) {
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
            c.outlined(&fit(c, line, b.w - 8., 16), b.x + 4., b.y + 17., 16, WHITE);
        }
        if small_button(c, Rect::new(left + w - 72., 538., 32., 24.), "\u{f01e}", m) && click {
            let name = self.entity_background.name.clone();
            if let Err(e) = self.entity_background.select(&name) {
                self.settings.error = e.to_string();
            }
        }
        if small_button(c, Rect::new(left + w - 32., 538., 32., 24.), "\u{f07b}", m) && click {
            self.settings.error = editor::directory()
                .and_then(files::directory)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        let b = Rect::new(left, 566., w, 24.);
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
            590.,
            w,
            tr(
                "Show tiles layers from BG map",
                "Показать тайлы фоновой карты",
            ),
        );
    }
}
