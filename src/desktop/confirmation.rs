//! Modal confirmations keep polling the game while the player decides.
use super::*;
use ui::dialog::{self, LEFT as CANCEL, RIGHT as ACCEPT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Request {
    Disconnect,
    Dummy,
    Quit,
    Restart,
    SwitchServer {
        locked: bool,
    },
    LocalServer,
    StartingLocal,
    LocalFailed,
    ResetControls,
    ImportProfile,
    Importing,
    ImportNotice,
    DdnetLogin {
        source: binds::Chord,
        endpoint: rivive::Endpoint,
        dummy: bool,
    },
    Demos,
}

fn due(minutes: i32, seconds: u32) -> bool {
    minutes >= 0 && seconds / 60 >= minutes as u32
}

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
        self.browser.clear_focus();
        self.browser.host.clone_from(&self.address);
        self.browser.match_host();
        self.browsing = false;
        self.selected = false;
        self.error.clear();
        self.connection_prompt = locked.then_some(dialog::Prompt::Password);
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
        let single = matches!(
            request,
            Request::StartingLocal | Request::LocalFailed | Request::ImportNotice
        );
        let cancel = k.pressed(KeyCode::Escape)
            || k.pressed(KeyCode::KeyN)
            || k.clicked() && (if single { dialog::SINGLE } else { CANCEL }).contains(pointer);
        // A login key can itself be Enter or Y. Require a separate click
        // after showing the actual destination, even for keyboard binds.
        let accept = !matches!(request, Request::DdnetLogin { .. })
            && (k.enter() || k.pressed(KeyCode::KeyY))
            || !single && k.clicked() && ACCEPT.contains(pointer);
        self.keys.reset();
        if request == Request::Importing {
            return false;
        }
        if request != Request::StartingLocal && ((!accept && !cancel) || !self.keys.focused) {
            return false;
        }
        self.keys.confirmation = None;
        if request == Request::LocalFailed {
            self.error.clear();
        }
        if !cancel {
            match request {
                Request::Quit => return true,
                Request::Restart => {
                    self.console.restart = true;
                    return true;
                }
                Request::Disconnect => self.disconnect(),
                Request::LocalServer => self.join_menu_server(),
                Request::StartingLocal => self.finish_menu_join(),
                Request::LocalFailed => (),
                Request::ResetControls => self.keys.bindings = binds::Bindings::default(),
                Request::ImportProfile if self.client.is_none() => {
                    match prefs::Preferences::reimport(self) {
                        Ok(job) => {
                            self.settings.import = Some(job);
                            self.confirm_switch(Request::Importing);
                        }
                        Err(e) => self.import_error(e),
                    }
                }
                Request::ImportProfile | Request::Importing | Request::ImportNotice => (),
                Request::DdnetLogin { source, .. } => {
                    if self.login_target(source) == Some(request)
                        && let Err(message) = self.send_ddnet_login(source)
                    {
                        self.notice = Some((message.into(), Instant::now()));
                    }
                }
                Request::SwitchServer { locked } => {
                    let address = self.browser.host.clone();
                    self.disconnect();
                    self.join_from_browser(address, locked);
                }
                Request::Demos => {
                    self.disconnect();
                    self.library = Some(library::Library::open());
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

    fn login_target(&self, source: binds::Chord) -> Option<Request> {
        self.client.as_ref()?;
        let client = self.active_client();
        if client.state() != State::Online || client.playback().is_some() {
            return None;
        }
        Some(Request::DdnetLogin {
            source,
            endpoint: client.server_endpoint()?,
            dummy: self.dummy.as_ref().is_some_and(|d| d.active),
        })
    }

    fn send_ddnet_login(&mut self, source: binds::Chord) -> Result<(), &'static str> {
        let tr = language(self.locale);
        if self.diagnostics.logging_network() {
            return Err(tr(
                "Stop network logging before login.",
                "Сначала отключите сетевой журнал.",
            ));
        }
        let message = ddnet::directory()
            .and_then(|root| ddnet::login(&root, source))
            .ok_or_else(|| {
                tr(
                    "Login binding not found in DDNet.",
                    "Бинд /login не найден в DDNet.",
                )
            })?;
        let client = match &mut self.dummy {
            Some(d) if d.active => &mut d.client,
            _ => self
                .client
                .as_mut()
                .ok_or_else(|| tr("Disconnected", "Соединение прервано"))?,
        };
        client
            .say(&message, false)
            .map_err(|_| tr("Login failed.", "Не удалось отправить /login."))
    }

    pub(super) fn ddnet_binding_input(&mut self) {
        if self.keys.released || self.controls.picker.is_some() || self.controls.icons {
            return;
        }
        let mut login = None;
        for action in self.keys.actions() {
            match action {
                Action::DdnetLogin(key) => {
                    login = self.login_target(*key);
                    break;
                }
                Action::Unavailable(cmd) => {
                    let label =
                        language(self.locale)("Unavailable in Rivive", "Недоступно в Rivive");
                    self.notice = Some((format!("{label}: {cmd}"), Instant::now()));
                }
                _ => {}
            }
        }
        if let Some(request) = login {
            self.confirm_switch(request);
        }
    }

    pub(super) fn import_missing_bindings(&mut self) {
        let tr = language(self.locale);
        self.settings.import_message = if self.client.is_some() {
            tr(
                "Open Settings in the main menu to import.",
                "Для переноса откройте настройки в главном меню.",
            )
            .into()
        } else if let Some(root) = ddnet::directory() {
            match ddnet::missing_bindings(&root, &mut self.keys.bindings) {
                Ok(report) => {
                    let mut text = format!(
                        "{}: {}. {}: {}. {}: {}.",
                        tr("Added", "Добавлено"),
                        report.keys.len(),
                        tr("Already assigned", "Уже назначено"),
                        report.occupied,
                        tr("Skipped", "Пропущено"),
                        report.invalid
                    );
                    if !report.unavailable.is_empty() {
                        text.push_str(tr(
                            " Unavailable in Rivive [!]: ",
                            " Недоступно в Rivive [!]: ",
                        ));
                        text.push_str(&report.unavailable.join(", "));
                    }
                    text
                }
                Err(_) => tr(
                    "Could not read DDNet bindings.",
                    "Не удалось прочитать бинды DDNet.",
                )
                .into(),
            }
        } else {
            tr(
                "DDNet profile folder not found.",
                "Папка профиля DDNet не найдена.",
            )
            .into()
        };
        self.confirm_switch(Request::ImportNotice);
    }

    fn import_error(&mut self, error: anyhow::Error) {
        let tr = language(self.locale);
        self.console.error(format!("DDNet: {error:#}"));
        self.settings.import_message =
            format!("{} {error}", tr("Import failed.", "Ошибка переноса."));
        self.confirm_switch(Request::ImportNotice);
    }

    pub(super) fn poll_import(&mut self) -> Option<prefs::Preferences> {
        if !self.settings.import.as_ref()?.is_finished() {
            return None;
        }
        let job = self.settings.import.take().unwrap();
        let result = job
            .join()
            .map_err(|_| anyhow::anyhow!("DDNet import interrupted"))
            .and_then(|result| result)
            .and_then(|prefs| {
                anyhow::ensure!(self.client.is_none(), "Return to the main menu");
                prefs.install(self)
            });
        match result {
            Ok(prefs) => {
                self.settings = Default::default();
                let tr = language(self.locale);
                let unavailable = self.keys.bindings.unavailable_keys();
                self.settings.import_message = tr(
                    "Profile imported. Backup: profile-backups. Some graphics changes take effect on next launch.",
                    "Профиль перенесён. Копия в profile-backups. Часть настроек графики вступит в силу при следующем запуске."
                ).into();
                if !unavailable.is_empty() {
                    self.settings.import_message.push_str(tr(
                        " Saved but unavailable [!]: ",
                        " Бинды сохранены, но недоступны [!]: ",
                    ));
                    self.settings
                        .import_message
                        .push_str(&unavailable.join(", "));
                }
                self.confirm_switch(Request::ImportNotice);
                Some(prefs)
            }
            Err(error) => {
                self.import_error(error);
                None
            }
        }
    }

    pub(super) fn draw_confirmation(&self, c: &Canvas) {
        let Some(action) = self.keys.confirmation else {
            return;
        };
        let tr = language(self.locale);
        let title = match action {
            Request::Quit => tr("Quit", "Выход"),
            Request::Restart => tr("Restart", "Перезапуск"),
            Request::ResetControls => tr("Reset controls", "Сброс настроек"),
            Request::DdnetLogin { .. } => tr("Server login", "Вход на сервер"),
            Request::ImportProfile | Request::Importing | Request::ImportNotice => {
                tr("DDNet profile", "Профиль DDNet")
            }
            Request::StartingLocal | Request::LocalFailed => {
                tr("Starting local server", "Запуск локального сервера")
            }
            Request::Disconnect | Request::Dummy => tr("Disconnect", "Отключение"),
            Request::SwitchServer { .. } | Request::LocalServer => {
                tr("Change server", "Смена сервера")
            }
            Request::Demos => tr("Demos", "Демо"),
        };
        let m = c.menu_layout(self.keys.cursor);
        dialog::frame(
            c,
            title,
            if self.client.is_some() {
                self.hud.menu_color(true)
            } else {
                BLACK.with_alpha(0.5)
            },
        );
        let question = match action {
            Request::DdnetLogin {
                source,
                endpoint,
                dummy,
            } => {
                let key = source.name();
                let role = if dummy {
                    tr("Dummy", "Дамми")
                } else {
                    tr("Player", "Игрок")
                };
                dialog::line(
                    c,
                    &format!("{role} · {} · {key}", endpoint.address()),
                    283.,
                    20,
                    WHITE,
                );
                dialog::line(
                    c,
                    tr(
                        "Send the password from DDNet with /login?",
                        "Отправить пароль из DDNet командой /login?",
                    ),
                    342.,
                    22,
                    WHITE,
                );
                dialog::line(
                    c,
                    tr(
                        "Only continue if you trust this server.",
                        "Продолжайте, только если доверяете серверу.",
                    ),
                    379.,
                    19,
                    WHITE,
                );
                dialog::action(c, CANCEL, m, tr("Cancel", "Отмена"));
                dialog::action(c, ACCEPT, m, tr("Send", "Отправить"));
                c.screen_layout();
                return;
            }
            Request::Importing => {
                dialog::line(
                    c,
                    tr("Copying files…", "Копирование файлов…"),
                    340.,
                    22,
                    WHITE,
                );
                c.screen_layout();
                return;
            }
            Request::ResetControls | Request::ImportProfile | Request::ImportNotice => {
                let question = match action {
                    Request::ImportNotice => self.settings.import_message.as_str(),
                    Request::ImportProfile => tr(
                        "Replace Rivive settings, bindings and matching files with the DDNet profile? A backup will be saved in profile-backups. Demos stay in their original folders.",
                        "Заменить настройки, бинды и одноимённые файлы Rivive данными DDNet? Резервная копия сохранится в profile-backups. Демки останутся в своих папках.",
                    ),
                    _ => tr(
                        "Are you sure that you want to reset the controls to their defaults?",
                        "Вы уверены, что хотите сбросить игру до настроек по умолчанию?",
                    ),
                };
                for (i, line) in chat::wrap(question, 714., |s| c.width(s, 23))
                    .into_iter()
                    .take(6)
                    .enumerate()
                {
                    c.outlined(line, 155., 290. + 23. * i as f32, 23, WHITE);
                }
                if action == Request::ImportNotice {
                    dialog::action(c, dialog::SINGLE, m, tr("OK", "ОК"));
                } else {
                    dialog::action(c, CANCEL, m, tr("Cancel", "Отмена"));
                    dialog::action(
                        c,
                        ACCEPT,
                        m,
                        if action == Request::ImportProfile {
                            tr("Import", "Перенести")
                        } else {
                            tr("Reset", "Сброс")
                        },
                    );
                }
                c.screen_layout();
                return;
            }
            Request::StartingLocal | Request::LocalFailed => {
                let label = if action == Request::LocalFailed {
                    dialog::line(c, &self.error, 293., 20, WHITE);
                    tr("Ok", "ОК")
                } else {
                    tr("Abort", "Отмена")
                };
                dialog::action(c, dialog::SINGLE, m, label);
                c.screen_layout();
                return;
            }
            Request::Quit => tr(
                "Are you sure that you want to quit?",
                "Вы уверены, что хотите выйти?",
            ),
            Request::Restart => tr(
                "Are you sure that you want to restart?",
                "Вы уверены, что хотите перезапустить клиент?",
            ),
            Request::Disconnect => tr("Disconnect from the server?", "Отключиться от сервера?"),
            Request::Dummy => tr("Disconnect Dummy?", "Отключить Dummy?"),
            Request::SwitchServer { .. } | Request::LocalServer => {
                tr("Change server?", "Сменить сервер?")
            }
            Request::Demos => tr("Disconnect and open demos?", "Отключиться и открыть демо?"),
        };
        dialog::line(c, question, 293., 24, WHITE);
        let time = self
            .client
            .as_ref()
            .map_or(0, |_| self.active_client().current_race_seconds());
        if time > 0 {
            dialog::line(
                c,
                &format!(
                    "{}    {}",
                    tr("Race time", "Время заезда"),
                    draw::race_time(i64::from(time) * 1000, false)
                ),
                362.,
                19,
                WHITE,
            );
        }
        dialog::action(c, CANCEL, m, tr("No", "Нет"));
        dialog::action(c, ACCEPT, m, tr("Yes", "Да"));
        c.screen_layout();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disconnect_returns_to_browser() -> Result<()> {
        let mut a = App::new(vec2(1024., 720.), Config::default(), None, true);
        a.browsing = true;
        a.join_from_browser("127.0.0.1:8303".into(), false);
        assert!(a.client.is_some());
        a.command("disconnect")?;
        assert!(a.client.is_none() && a.browsing);
        assert_eq!(a.browser.host, "127.0.0.1:8303");
        Ok(())
    }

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
        assert_eq!(a.connection_prompt, Some(dialog::Prompt::Password));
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
