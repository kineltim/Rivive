use super::*;

impl App {
    pub(super) fn import_button(&mut self, c: &Canvas, m: Vec2, rect: Rect) {
        let tr = language(self.locale);
        if appearance::small_button(
            c,
            rect,
            tr("Reimport DDNet profile", "Перенести профиль DDNet заново"),
            m,
        ) && self.keys.clicked()
        {
            if self.client.is_some() {
                self.settings.import_message = tr(
                    "Open Settings in the main menu to import.",
                    "Для переноса откройте настройки в главном меню.",
                )
                .into();
                self.confirm_switch(confirmation::Request::ImportNotice);
            } else {
                self.confirm_switch(confirmation::Request::ImportProfile);
            }
        }
    }

    pub(super) fn general_page(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        let c = &r.canvas;
        let tr = language(self.locale);
        let w = (right - left - 24.) / 2.;
        let items = rows(self, 1, 0);
        let row = |key: &str| items.iter().find(|row| row.key == key).unwrap();
        c.outlined(tr("Game", "Игра"), left, 91., 24, WHITE);
        c.outlined(tr("Client", "Клиент"), left, 271., 24, WHITE);
        let toggle = |y, label, active| {
            let b = Rect::new(left, y, w, 24.);
            appearance::check(c, b, label, active, b.contains(m));
            b.contains(m)
        };
        let dynamic = self.keys.camera.cl_dyncam != 0 || self.keys.camera.cl_mouse_followfactor > 0;
        if toggle(106., tr("Dynamic Camera", "Динамическая камера"), dynamic) && self.keys.clicked()
        {
            self.set_row("cl_dyncam", i32::from(!dynamic));
            if dynamic {
                self.set_row("cl_mouse_followfactor", 0);
            }
        }
        let smooth = self.keys.camera.cl_dyncam_smoothness != 0;
        if self.keys.camera.cl_dyncam != 0
            && toggle(
                136.,
                tr("Smooth Dynamic Camera", "Плавная динамическая камера"),
                smooth,
            )
            && self.keys.clicked()
        {
            self.set_row("cl_dyncam_smoothness", if smooth { 0 } else { 50 });
            if !smooth {
                self.set_row("cl_dyncam_stabilizing", 50);
            }
        }
        for (key, y, label) in [
            (
                "cl_autoswitch_weapons",
                166.,
                tr("Switch weapon on pickup", "Смена оружия при подборе"),
            ),
            (
                "cl_autoswitch_weapons_out_of_ammo",
                196.,
                tr(
                    "Switch weapon when out of ammo",
                    "Смена оружия без патронов",
                ),
            ),
            (
                "cl_skip_start_menu",
                286.,
                tr("Skip the main menu", "Пропустить главное меню"),
            ),
            (
                "cl_refresh_rate",
                322.,
                tr("Update Rate", "Частота обновления"),
            ),
        ] {
            self.appearance_row(c, m, row(key), Rect::new(left, y, w, 24.), label);
        }
        let saving = (1..=480).contains(&self.options.cl_refresh_rate);
        if toggle(
            352.,
            tr(
                "Save power by lowering update rate (higher input latency)",
                "Энергосбережение (выше задержка ввода)",
            ),
            saving,
        ) && self.keys.clicked()
        {
            self.set_row("cl_refresh_rate", if saving { 0 } else { 480 });
        }
        self.import_button(c, m, Rect::new(left, 378., w, 24.));
        let themes = Rect::new(left, 426., w, 138.);
        self.theme_list(c, m, themes);
        for (i, label) in [
            tr("Settings file", "Файл настроек"),
            tr("Saves file", "Сохранения"),
            tr("Config directory", "Папка настроек"),
            tr("Themes directory", "Папка тем"),
        ]
        .into_iter()
        .enumerate()
        {
            let b = Rect::new(left, 660. - i as f32 * 30., w, 24.);
            let hot = b.contains(m);
            c.rounded(b, 5., WHITE.with_alpha(if hot { 0.75 } else { 0.5 }));
            c.outlined(
                label,
                left + (w - c.width(label, 16)) / 2.,
                b.y + 18.,
                16,
                WHITE,
            );
            if hot && self.keys.clicked() {
                let result = if i == 3 {
                    themes::directory().and_then(files::directory)
                } else {
                    self.open_file(i)
                };
                self.settings.error = result.err().map(|e| e.to_string()).unwrap_or_default();
            }
        }
        let client = [
            "cl_streamer_mode",
            "cl_discord_presence",
            "cl_discord_show_name",
            "cl_shownotifications",
            "cl_save_settings",
            "cl_show_start_menu_images",
            "console_enable_colors",
            "ui_colorize_gametype",
            "ui_close_window_after_changing_setting",
            "gfx_backgroundrender",
            "cl_refresh_rate_inactive",
        ];
        let groups: &[(&str, &[&str])] = &[
            (
                tr("Demo", "Демо"),
                &[
                    "cl_auto_demo_on_connect",
                    "cl_demo_keyboard_shortcuts",
                    "cl_demo_show_pause",
                    "cl_demo_show_speed",
                    "cl_video_pausewithdemo",
                ],
            ),
            (
                tr("Menu", "Меню"),
                &[
                    "cl_rotation_radius",
                    "cl_rotation_speed",
                    "cl_camera_speed",
                    "ui_smooth_scroll_time",
                    "cl_confirm_disconnect_time",
                    "cl_confirm_quit_time",
                ],
            ),
            (
                tr("Network", "Сеть"),
                &[
                    "cl_reconnect_full",
                    "cl_reconnect_timeout",
                    "conn_timeout",
                    "conn_resend_requests_per_second",
                    "cl_port",
                    "cl_dummy_port",
                    "cl_contact_port",
                    "cl_map_download_connect_timeout_ms",
                    "cl_map_download_low_speed_limit",
                    "cl_map_download_low_speed_time",
                    "dbg_http",
                ],
            ),
            (
                tr("Editor", "Редактор"),
                &[
                    "ed_autosave_interval",
                    "ed_autosave_max",
                    "ed_auto_map_reload",
                    "cl_editor_max_history",
                    "ed_smooth_zoom_time",
                    "ed_limit_max_zoom_level",
                    "ed_zoom_target",
                    "ed_showkeys",
                    "ed_layer_selector",
                    "ed_show_ingame_entities",
                    "cl_text_entities_editor",
                    "ed_align_quads",
                    "ed_show_quads_rect",
                ],
            ),
        ];
        let mut area = Rect::new(right - w, 64., w, 620.);
        let total = 606.
            + groups
                .iter()
                .map(|(_, keys)| 48. + keys.len() as f32 * 24.)
                .sum::<f32>();
        let offset = self
            .settings
            .content
            .update(c, &self.keys, m, &mut area, total, 120.);
        let m = if area.contains(m) {
            m
        } else {
            Vec2::splat(-2000.)
        };
        c.menu_clip(Some(area));
        let rect = |y, h| Rect::new(area.x, y - offset, area.w, h);
        for (i, key) in client.iter().enumerate() {
            let item = row(key);
            self.appearance_row(c, m, item, rect(64. + 24. * i as f32, 24.), item.label);
        }
        for (i, (key, label, limit, title)) in [
            (
                "cl_auto_demo_record",
                tr(
                    "Automatically record demos",
                    "Автоматически записывать демо",
                ),
                "cl_auto_demo_max",
                tr("Max demos", "Лимит демо"),
            ),
            (
                "cl_auto_screenshot",
                tr(
                    "Automatically take game over screenshot",
                    "Снимок в конце игры",
                ),
                "cl_auto_screenshot_max",
                tr("Max Screenshots", "Лимит снимков"),
            ),
            (
                "cl_auto_statboard_screenshot",
                tr(
                    "Automatically take statboard screenshot",
                    "Снимок таблицы статистики",
                ),
                "cl_auto_statboard_screenshot_max",
                tr("Max Screenshots", "Лимит снимков"),
            ),
            (
                "cl_auto_csv",
                tr(
                    "Automatically create statboard csv",
                    "Сохранять статистику в CSV",
                ),
                "cl_auto_csv_max",
                tr("Max CSVs", "Лимит CSV"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 334. + i as f32 * 84.;
            self.appearance_row(c, m, row(key), rect(y, 24.), label);
            let value = &self.settings.values[key];
            if value.as_bool() == Some(true) || value.as_i64() == Some(1) {
                self.appearance_row(c, m, row(limit), rect(y + 24., 48.), title);
            }
        }
        let mut y = 670.;
        for &(heading, keys) in groups {
            c.outlined(heading, area.x, y + 32. - offset, 24, WHITE);
            y += 48.;
            for key in keys {
                let item = row(key);
                self.appearance_row(c, m, item, rect(y, 24.), item.label);
                y += 24.;
            }
        }
        c.menu_clip(None);
    }
}
