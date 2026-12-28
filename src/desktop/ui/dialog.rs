use super::*;

// Keep input and rendering on the same virtual rectangles.
pub(in crate::desktop) const LEFT: Rect = Rect::new(248., 475., 240., 29.);
pub(in crate::desktop) const RIGHT: Rect = Rect::new(536., 475., 240., 29.);
pub(in crate::desktop) const SINGLE: Rect = Rect::new(392., 475., 240., 29.);

pub(in crate::desktop) fn frame(c: &Canvas, title: &str, color: Color) {
    c.rounded(Rect::new(128., 192., 768., 336.), 19., color);
    line(c, title, 241., 29, WHITE);
}
pub(in crate::desktop) fn line(c: &Canvas, s: &str, y: f32, size: u16, color: Color) {
    let s = fit(c, s, 716., size);
    c.outlined(&s, 512. - c.width(&s, size) / 2., y, size, color);
}
pub(in crate::desktop) fn action(c: &Canvas, rect: Rect, mouse: Vec2, label: &str) -> bool {
    let hot = rect.contains(mouse);
    c.rounded(rect, 5., WHITE.with_alpha(if hot { 0.38 } else { 0.19 }));
    let size = if c.width(label, 19) > rect.w - 8. {
        16
    } else {
        19
    };
    let label = fit(c, label, rect.w - 8., size);
    c.outlined(
        &label,
        rect.x + (rect.w - c.width(&label, size)) * 0.5,
        rect.y + rect.h * 0.5 + f32::from(size) * 0.36,
        size,
        WHITE,
    );
    hot
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::desktop) enum Prompt {
    Password,
    Incorrect,
    Disconnected,
}

pub(in crate::desktop) struct Tutorial {
    retry_at: Option<Instant>,
    retried: bool,
}

impl App {
    fn local_tutorial(&mut self) {
        self.tutorial = None;
        self.keys.reset();
        match local::Local::tutorial(self.config.maps.as_deref()) {
            Ok(local) => self.local = Some(local),
            Err(e) => self.error = e.to_string(),
        }
    }
    pub(super) fn start_tutorial(&mut self) {
        self.error.clear();
        if self.keys.down(KeyCode::ShiftLeft) || self.keys.down(KeyCode::ShiftRight) {
            self.local_tutorial();
            return;
        }
        self.browser.set_page(6, false);
        self.browser.refresh();
        self.tutorial = Some(Tutorial {
            retry_at: None,
            retried: false,
        });
        self.keys.reset();
    }
    pub(super) fn tutorial_dialog(&mut self, c: &Canvas, m: Vec2) {
        let tr = language(self.locale);
        frame(
            c,
            tr("Join Tutorial Server", "Подключение к обучению"),
            BLACK.with_alpha(0.5),
        );
        if action(c, LEFT, m, tr("Abort", "Отмена")) && self.keys.clicked()
            || self.keys.pressed(KeyCode::Escape)
        {
            self.tutorial = None;
            self.keys.reset();
            return;
        }
        if action(c, RIGHT, m, tr("Play locally", "Играть локально")) && self.keys.clicked()
        {
            self.local_tutorial();
            return;
        }
        self.browser.poll();
        if self.browser.loading_servers() {
            line(
                c,
                tr(
                    "Getting server list from master server",
                    "Получение списка серверов",
                ),
                310.,
                22,
                WHITE,
            );
            return;
        }
        if let Some(endpoint) = self.browser.tutorial() {
            self.tutorial = None;
            self.keys.reset();
            self.join_from_browser(endpoint, false);
            return;
        }
        let message = if self.browser.status.is_empty() && self.browser.groups.ready() {
            tr(
                "There are no Tutorial servers available",
                "Нет доступных серверов обучения",
            )
        } else {
            tr(
                "Could not get server list from master server",
                "Не удалось получить список серверов",
            )
        };
        line(c, message, 310., 22, WHITE);
        let Some(state) = self.tutorial.as_mut() else {
            return;
        };
        if state.retried {
            if action(
                c,
                Rect::new(392., 370., 240., 29.),
                m,
                tr("Retry", "Повторить"),
            ) && self.keys.clicked()
                || self.keys.enter()
            {
                self.browser.refresh();
            }
        } else {
            let now = Instant::now();
            let at = *state.retry_at.get_or_insert(now + Duration::from_secs(5));
            let left = at.saturating_duration_since(now);
            line(
                c,
                &format!(
                    "{} {} {}",
                    tr("Retry in", "Повтор через"),
                    left.as_secs_f32().ceil(),
                    tr("s", "с")
                ),
                375.,
                18,
                WHITE,
            );
            if left.is_zero() || self.keys.enter() {
                state.retried = true;
                self.browser.refresh();
            }
        }
    }
    pub(in crate::desktop) fn connection_dialog(&mut self, c: &Canvas, m: Vec2, prompt: Prompt) {
        let tr = language(self.locale);
        let title = match prompt {
            Prompt::Password => tr("Password required", "Требуется пароль"),
            Prompt::Incorrect => tr("Password incorrect", "Неверный пароль"),
            Prompt::Disconnected => tr("Disconnected", "Соединение разорвано"),
        };
        frame(c, title, BLACK.with_alpha(0.5));
        let k = &self.keys;
        if prompt == Prompt::Disconnected {
            let reason = if self.options.cl_streamer_mode != 0 {
                tr("Connection closed", "Соединение закрыто")
            } else {
                &self.error
            };
            for (i, s) in chat::wrap(reason, 710., |s| c.width(s, 21))
                .iter()
                .take(6)
                .enumerate()
            {
                line(c, s, 293. + i as f32 * 26., 21, WHITE);
            }
            if action(c, SINGLE, m, tr("Ok", "Ок")) && k.clicked()
                || k.enter()
                || k.pressed(KeyCode::Escape)
            {
                self.connection_prompt = None;
                self.error.clear();
                self.keys.reset();
            }
            return;
        }
        if self.options.cl_streamer_mode == 0 {
            c.outlined(tr("Address", "Адрес"), 200., 363., 22, WHITE);
            c.outlined(&fit(c, &self.address, 480., 22), 344., 363., 22, WHITE);
        }
        k.edit(&mut self.config.password, 128, &mut self.selected);
        let clear = Rect::new(795., 408., 29., 29.);
        if clear.contains(m) && k.clicked() {
            self.config.password.clear();
            self.selected = false;
        }
        c.outlined(tr("Password", "Пароль"), 200., 430., 22, WHITE);
        c.rounded(Rect::new(344., 408., 480., 29.), 4., WHITE.with_alpha(0.5));
        c.rounded(
            clear,
            4.,
            BLACK.with_alpha(if clear.contains(m) { 0.25 } else { 0.1 }),
        );
        c.outlined("×", 802., 429., 18, WHITE);
        if !k.draw_ime(
            c,
            &self.config.password,
            self.config.password.len(),
            self.selected,
            true,
            (349., 428., 440.),
            14,
        ) {
            let masked = "•".repeat(self.config.password.chars().count());
            let (shown, x) = c.visible_input(&masked, masked.len(), 14, 440.);
            if self.selected {
                c.draw_rectangle(349., 412., x, 21., BLUE);
            } else if c.start.elapsed().as_millis() % 1000 < 650 {
                c.draw_rectangle(349. + x, 412., 1., 21., WHITE);
            }
            c.outlined(shown, 349., 428., 14, WHITE);
        }
        let cancel = action(c, LEFT, m, tr("Abort", "Отмена"));
        let join = action(
            c,
            RIGHT,
            m,
            if prompt == Prompt::Incorrect {
                tr("Try again", "Повторить")
            } else {
                tr("Connect", "Подключиться")
            },
        );
        if k.pressed(KeyCode::Escape) || cancel && k.clicked() {
            self.config.password.clear();
            self.selected = false;
            self.error.clear();
            self.connection_prompt = None;
            self.keys.reset();
        } else if k.enter() || join && k.clicked() {
            self.keys.reset();
            self.connect();
        }
    }
}
