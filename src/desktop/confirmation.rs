//! Modal confirmations keep polling the game while the player decides.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Request {
    Disconnect,
    Dummy,
    Quit,
    Restart,
    SwitchServer { locked: bool },
    Demos,
    Editor,
}

fn due(minutes: i32, seconds: u32) -> bool {
    minutes >= 0 && seconds / 60 >= minutes as u32
}

const ACCEPT: Rect = Rect::new(283., 380., 215., 46.);
const CANCEL: Rect = Rect::new(526., 380., 215., 46.);

impl App {
    pub(super) fn join_from_browser(&mut self, address: String, locked: bool) {
        if self.client.is_some() {
            self.browser.host = address;
            self.confirm_switch(Request::SwitchServer { locked });
            return;
        }
        if locked || self.address != address {
            self.config.password.clear();
        }
        self.address = address;
        self.browser.cancel_probes();
        self.browser.close_tools();
        self.browser.input = 0;
        self.browsing = false;
        self.selected = false;
        self.error.clear();
        self.field = locked.then_some(2);
        if !locked {
            self.connect();
        }
    }

    pub(super) fn confirm_switch(&mut self, request: Request) {
        self.keys.reset();
        self.keys.confirmation = Some(request);
        self.controls.release();
    }
    pub(super) fn ask_to_leave(&mut self, request: Request) -> bool {
        if self.keys.confirmation.is_some() {
            return true;
        }
        let threshold = if matches!(request, Request::Quit | Request::Restart) {
            self.options.cl_confirm_quit_time
        } else {
            self.options.cl_confirm_disconnect_time
        };
        let seconds = if self.client.is_some() {
            self.active_client().current_race_seconds()
        } else {
            0
        };
        if !due(threshold, seconds) {
            return false;
        }
        self.confirm_switch(request);
        true
    }
    pub(super) fn confirm_input(&mut self) -> bool {
        let Some(request) = self.keys.confirmation else {
            return false;
        };
        let k = &self.keys;
        let scale = (k.size / vec2(1024., 720.)).min_element().max(f32::EPSILON);
        let pointer = (k.cursor - k.size * 0.5) / scale + vec2(512., 360.);
        let cancel = k.pressed(KeyCode::Escape)
            || k.pressed(KeyCode::KeyN)
            || k.clicked() && CANCEL.contains(pointer);
        let accept =
            k.enter() || k.pressed(KeyCode::KeyY) || k.clicked() && ACCEPT.contains(pointer);
        self.keys.reset();
        if (!accept && !cancel) || !self.keys.focused {
            return false;
        }
        self.keys.confirmation = None;
        if !cancel {
            match request {
                Request::Quit => return true,
                Request::Restart => {
                    self.console.restart = true;
                    return true;
                }
                Request::Disconnect => self.disconnect(),
                Request::SwitchServer { locked } => {
                    let address = self.browser.host.clone();
                    self.disconnect();
                    self.join_from_browser(address, locked);
                }
                Request::Demos => {
                    self.disconnect();
                    self.library = Some(library::Library::open());
                }
                Request::Editor => {
                    self.disconnect();
                    if let Err(e) = self.editor_command("editor", "") {
                        self.error = e.to_string();
                    }
                }
                Request::Dummy => {
                    self.keys.game_menu = false;
                    if self.dummy.is_some()
                        && let Err(err) = self.set_dummy_connection(false)
                    {
                        self.notice = Some((err.to_string(), Instant::now()));
                    }
                }
            }
        }
        false
    }
    pub(super) fn draw_confirmation(&self, c: &Canvas) {
        let Some(action) = self.keys.confirmation else {
            return;
        };
        let tr = language(self.ru);
        let title = match action {
            Request::Quit => tr("Quit Rivive?", "Выйти из Rivive?"),
            Request::Restart => tr("Restart Rivive?", "Перезапустить Rivive?"),
            Request::Disconnect => tr("Disconnect from the server?", "Отключиться от сервера?"),
            Request::Dummy => tr("Disconnect Dummy?", "Отключить Dummy?"),
            Request::SwitchServer { .. } => tr("Change server?", "Сменить сервер?"),
            Request::Demos => tr("Disconnect and open demos?", "Отключиться и открыть демо?"),
            Request::Editor => tr(
                "Disconnect and open editor?",
                "Отключиться и открыть редактор?",
            ),
        };
        let m = c.menu_layout(self.keys.cursor);
        c.draw_rectangle(-1024., -720., 3072., 2160., BLACK.with_alpha(0.36));
        c.rounded(
            Rect::new(258., 270., 508., 180.),
            16.,
            ui::INK.with_alpha(0.97),
        );
        ui::center(c, title, 512., 314., 24, WHITE);
        let time = self
            .client
            .as_ref()
            .map_or(0, |_| self.active_client().current_race_seconds());
        if time > 0 {
            ui::center(
                c,
                &format!(
                    "{}    {}",
                    tr("Race time", "Время заезда"),
                    draw::race_time(i64::from(time) * 1000, false)
                ),
                512.,
                348.,
                17,
                ui::MUTED,
            );
        }
        ui::button(
            &self.keys,
            c,
            ACCEPT,
            tr("Yes   Enter", "Да   Enter"),
            m,
            false,
        );
        ui::button(
            &self.keys,
            c,
            CANCEL,
            tr("Cancel   Esc", "Отмена   Esc"),
            m,
            true,
        );
        c.screen_layout();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locked_server_prompts_only_after_confirmation() {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, true);
        a.keys.focused = true;
        a.config.password = "old".into();
        a.browser.host = "127.0.0.1:8304".into();
        let original = a.address.clone();
        for key in [KeyCode::Escape, KeyCode::Enter] {
            a.confirm_switch(Request::SwitchServer { locked: true });
            a.keys.press(key, false, None);
            assert!(!a.confirm_input());
            if key == KeyCode::Escape {
                assert_eq!(a.address, original);
                assert_eq!(a.config.password, "old");
            }
        }
        assert_eq!(a.address, "127.0.0.1:8304");
        assert!(a.config.password.is_empty());
        assert_eq!(a.field, Some(2));
        assert!(a.client.is_none());
    }
    #[test]
    fn confirm_by_race_minutes() {
        for (minutes, seconds, expected) in [
            (-1, u32::MAX, false),
            (0, 0, true),
            (20, 1199, false),
            (20, 1200, true),
            (1440, 86399, false),
            (1440, 86400, true),
        ] {
            assert_eq!(due(minutes, seconds), expected);
        }
    }
    #[test]
    fn dismissing_a_confirmation_consumes_escape() -> Result<()> {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, true);
        a.keys.focused = true;
        assert!(!a.ask_to_leave(Request::Quit));
        a.command("cl_confirm_quit_time 0")?;
        assert!(a.ask_to_leave(Request::Quit));
        assert!(a.keys.overlay_open());
        a.keys.press(KeyCode::Escape, false, None);
        assert!(!a.confirm_input());
        assert!(!a.keys.pressed(KeyCode::Escape));
        assert!(a.keys.confirmation.is_none());
        assert!(a.ask_to_leave(Request::Quit));
        a.keys.press(KeyCode::Enter, false, None);
        assert!(a.confirm_input());
        a.command("cl_confirm_disconnect_time -1")?;
        assert!(!a.ask_to_leave(Request::Disconnect));
        assert!(a.command("cl_confirm_disconnect_time -2").is_err());
        assert!(a.command("cl_confirm_quit_time 1441").is_err());
        Ok(())
    }
}
