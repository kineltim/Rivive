use super::*;

impl App {
    pub(super) fn general_page(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        if self.keys.pressed(KeyCode::PageDown) && self.settings.sub == 0 {
            self.settings.sub = 1;
            self.keys.reset();
        } else if self.keys.pressed(KeyCode::PageUp) && self.settings.page == 0 {
            self.settings.sub = 0;
        }
        if self.settings.sub == 1 {
            self.option_page(r, m, 1);
            return;
        }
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
        self.theme_list(c, m, Rect::new(left, 426., w, 138.));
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
            self.appearance_row(c, m, row(key), Rect::new(right - w, y, w, 24.), label);
            let value = &self.settings.values[key];
            if value.as_bool() == Some(true) || value.as_i64() == Some(1) {
                self.appearance_row(
                    c,
                    m,
                    row(limit),
                    Rect::new(right - w, y + 24., w, 48.),
                    title,
                );
            }
        }
    }
}
