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
    c.rounded(rect, 5., WHITE.with_alpha(if hot { 0.75 } else { 0.5 }));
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

impl App {
    pub(in crate::desktop) fn connection_dialog(&mut self, c: &Canvas, m: Vec2, prompt: Prompt) {
        let tr = language(self.ru);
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
        let masked = "•".repeat(self.config.password.chars().count());
        c.outlined(tr("Password", "Пароль"), 200., 430., 22, WHITE);
        c.rounded(Rect::new(344., 408., 480., 29.), 4., WHITE.with_alpha(0.5));
        c.rounded(
            clear,
            4.,
            BLACK.with_alpha(if clear.contains(m) { 0.25 } else { 0.1 }),
        );
        c.outlined("×", 802., 429., 18, WHITE);
        let (shown, x) = c.visible_input(&masked, masked.len(), 14, 440.);
        if self.selected {
            c.draw_rectangle(349., 412., x, 21., BLUE);
        } else if c.start.elapsed().as_millis() % 1000 < 650 {
            c.draw_rectangle(349. + x, 412., 1., 21., WHITE);
        }
        c.outlined(shown, 349., 428., 14, WHITE);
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
