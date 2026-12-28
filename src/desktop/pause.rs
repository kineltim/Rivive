//! Live in-game menu. Keep the network and game clock running while open.
use super::{ui::fit, *};

#[derive(Default)]
pub(super) struct Panel {
    tab: Tab,
    page: usize,
    message: String,
    icons: [TabAnimation; 4],
}

#[derive(Default)]
struct TabAnimation {
    last: Option<Instant>,
    active: bool,
    amount: f32,
}

impl TabAnimation {
    // DDNet animates the drawn tab over 100 ms, keeping the hit area fixed.
    fn lift(&mut self, now: Instant, active: bool) -> f32 {
        let elapsed = self.last.replace(now).map(|t| now.duration_since(t));
        if let Some(dt) = elapsed.filter(|d| *d <= Duration::from_millis(100)) {
            let step = dt.as_secs_f32() * 10.;
            self.amount = (self.amount + if active { step } else { -step }).clamp(0., 1.);
        } else {
            self.amount = f32::from(self.active);
        }
        self.active = active;
        3. * self.amount
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Tab {
    #[default]
    Game,
    Browser,
    Server,
    Ghosts,
    Vote,
    Players,
    Settings,
}
#[derive(Clone, Copy)]
enum MenuAction {
    AutoCamera,
    Resume,
    Kill,
    Disconnect,
    Spectate,
    ChangeTeam,
    Join(i32),
    ShowPlayers,
    Ready,
    LockView,
    TogglePause,
    Dummy,
    Record,
    Follow(i32),
    Player(i32, PlayerAction),
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PlayerAction {
    MuteChat,
    MuteEmotes,
    Friend,
}

#[derive(Debug, PartialEq, Eq)]
struct TeamButtonBlocks {
    join: Option<String>,
    switch: Option<String>,
}

fn team_button_blocks(
    settings: Option<rivive::ServerSettings7>,
    active_players: Option<usize>,
    wait: u32,
    observer: bool,
    locale: crate::desktop::Locale,
) -> TeamButtonBlocks {
    let tr = language(locale);
    let countdown = (wait > 0).then(|| format!("{} {wait} {}", tr("Wait", "Ждать"), tr("s", "с")));
    let locked = settings.is_some_and(|rules| rules.team_lock);
    let join = settings
        .filter(|_| observer)
        .and_then(|rules| {
            if rules.team_lock {
                Some(tr("Locked", "Закрыто").to_owned())
            } else if active_players.is_some_and(|n| n >= rules.player_slots) {
                Some(tr("Full", "Мест нет").to_owned())
            } else {
                None
            }
        })
        .or_else(|| countdown.clone());
    let switch = if locked {
        Some(tr("Locked", "Закрыто").to_owned())
    } else {
        countdown
    };
    TeamButtonBlocks { join, switch }
}

fn client_team_button_blocks(
    client: &Client,
    observer: bool,
    locale: crate::desktop::Locale,
) -> TeamButtonBlocks {
    team_button_blocks(
        client.server_settings7(),
        client.snapshot().map(|s| s.team_sizes().iter().sum()),
        client.team_change_wait(),
        observer,
        locale,
    )
}
fn team_status(
    info: &[i32],
    rules: rivive::map::TeamSettings,
    locale: crate::desktop::Locale,
) -> Option<String> {
    let [_, version, flags, ..] = info else {
        return None;
    };
    if *version < 10 || flags & (1 << 9) == 0 {
        return None;
    }
    let tr = locale.in_context("Team status");
    let mut status = match rules.mode {
        0 => tr("forbidden", "запрещены"),
        1 if !rules.solo => tr("allowed", "разрешены"),
        2 => tr("required", "обязательны"),
        _ => tr("solo", "одиночный режим"),
    }
    .to_owned();
    if matches!(rules.mode, 1 | 2) {
        let size = |index: usize, fallback: u8| {
            info.get(index)
                .copied()
                .filter(|v| *version >= 12 && (1..=128).contains(v))
                .unwrap_or(i32::from(fallback))
        };
        let min = size(3, rules.minimum);
        let max = size(4, rules.maximum);
        let tr = locale.in_context("Team size");
        let mut limits = Vec::new();
        if min != 2 {
            limits.push(format!("{} {min}", tr("minimum", "минимум")));
        }
        if max != 128 {
            limits.push(format!("{} {max}", tr("maximum", "максимум")));
        }
        if !limits.is_empty() {
            status.push_str(&format!(" ({})", limits.join(", ")));
        }
    }
    Some(status)
}

#[test]
fn team_status_uses_versioned_server_limits_and_map_defaults() {
    let rules = rivive::map::TeamSettings {
        minimum: 3,
        ..Default::default()
    };
    assert_eq!(
        team_status(&[0, 9, 512], rules, crate::desktop::Locale::ENGLISH),
        None
    );
    assert_eq!(
        team_status(&[0, 12, 0], rules, crate::desktop::Locale::ENGLISH),
        None
    );
    assert_eq!(
        team_status(&[0, 10, 512, 2, 4], rules, crate::desktop::Locale::ENGLISH).as_deref(),
        Some("allowed (minimum 3)")
    );
    assert_eq!(
        team_status(&[0, 12, 512, 0, 4], rules, crate::desktop::Locale::ENGLISH).as_deref(),
        Some("allowed (minimum 3, maximum 4)")
    );
}
// CGameClient::GetGameInfo: since GameInfoEx v3 the server can set
// GAMEINFOFLAG_RACE independently of the game type and race sounds.
fn show_ghost_tab(info: &[i32], game_type: &str) -> bool {
    match info {
        [flags, version, ..] if *version >= 3 => flags & (1 << 10) != 0,
        [flags, 1..=2, ..] => flags & ((1 << 1) | (1 << 2) | (1 << 4) | (1 << 5)) != 0,
        _ => {
            let mode = game_type.to_ascii_lowercase();
            mode.contains("race") || mode.contains("fastcap")
        }
    }
}

impl Panel {
    pub(super) fn reset_session(&mut self) {
        self.page = 0;
        self.message.clear();
    }
}

impl App {
    fn race_tab_available(&self) -> bool {
        let client = self.active_client();
        let info = client
            .snapshot()
            .and_then(|s| s.extended(rivive::snapshot::GAME_INFO_EX).next())
            .map_or(&[][..], |(_, data)| data);
        show_ghost_tab(
            info,
            client
                .server_info
                .as_ref()
                .map_or("", |s| s.game_type.as_str()),
        )
    }

    pub(super) fn open_game_settings(&mut self) {
        self.select_pause_tab(Tab::Settings);
    }

    fn select_pause_tab(&mut self, tab: Tab) -> bool {
        if tab == Tab::Ghosts && (!self.race_tab_available() || !self.prepare_ghost_panel()) {
            return false;
        }
        if self.pause.tab == Tab::Browser && tab != Tab::Browser {
            self.browser.cancel_probes();
            self.browser.clear_focus();
        }
        self.pause.reset_session();
        self.pause.tab = tab;
        self.keys.game_menu = true;
        self.start_settings = false;
        self.controls.release();
        self.keys.reset();
        self.keys.released = false;
        match tab {
            Tab::Settings => self.open_settings(),
            Tab::Vote => self.prepare_vote_panel(),
            Tab::Browser => {
                self.browser.clear_focus();
                if self.browser.entries.is_empty() {
                    self.browser.refresh();
                }
            }
            _ => {}
        }
        true
    }

    pub(super) fn pause_shortcuts(&mut self) {
        if self.keys.overlay_open()
            || self.controls.chat.is_some()
            || self.client.is_none()
            || self.active_client().playback().is_some()
            || self.active_client().state() != State::Online
        {
            return;
        }
        if self.keys.hit(Action::GhostMenu) {
            self.select_pause_tab(Tab::Ghosts);
        } else if self.keys.hit(Action::Voting) {
            self.select_pause_tab(Tab::Vote);
        }
    }
    pub(super) fn pause_input(&mut self) {
        if self.client.is_none() {
            self.keys.game_menu = false;
            return;
        }
        if self.keys.game_menu && (self.start_settings || self.flag_picker.is_some()) {
            return;
        }
        if self.keys.game_menu
            && self.pause.tab == Tab::Browser
            && self.keys.pressed(KeyCode::Escape)
            && self.browser.pages.contacts.confirm.is_some()
        {
            return;
        }
        if !self.keys.pressed(KeyCode::Escape)
            || self.controls.chat.is_some()
            || self.controls.picker.is_some()
            || self.active_client().playback().is_some()
            || self.active_client().state() != State::Online
        {
            return;
        }
        if self.controls.icons && !self.keys.overlay_open() {
            self.keys.cancel_emote();
            self.controls.icons = false;
            return;
        }
        if self.keys.game_menu && self.pause.tab == Tab::Vote && self.voting.reviewing() {
            return;
        }
        if self.keys.game_menu {
            self.leave_menu();
        } else if !self.keys.overlay_open() && !self.select_pause_tab(self.pause.tab) {
            self.select_pause_tab(Tab::Game);
        }
    }
    pub(super) fn leave_menu(&mut self) {
        if self.pause.tab == Tab::Browser {
            self.browser.cancel_probes();
            self.browser.clear_focus();
        }
        self.start_settings = false;
        self.keys.game_menu = false;
        self.keys.reset();
        self.keys.released = false;
        self.controls.release();
    }
    pub(super) fn player_button(
        &self,
        id: i32,
        name: &str,
        clan: &str,
        op: PlayerAction,
    ) -> (bool, bool, &'static str) {
        use PlayerAction::*;
        let tr = language(self.locale);
        let client = self.active_client();
        let friend = self.browser.friends.contains(name, clan);
        let (muted, hidden) = client.chat.slot_mutes(id);
        let filtered = self.hud.cl_show_chat_friends != 0 && !friend;
        let foe = self.config.foes.player(name, clan);
        let ignored = client.chat.ignored().any(|other| other == name);
        let disabled = match op {
            MuteChat if foe => Some(tr("Blocked in foes", "Игрок в списке блокировки")),
            MuteChat | MuteEmotes if filtered => {
                Some(tr("Friends-only filter", "Включён фильтр «Только друзья»"))
            }
            Friend if friend && !self.browser.friends.player(name, clan) => {
                Some(tr("Friend by clan", "В друзьях весь клан"))
            }
            _ => None,
        };
        let checked = disabled.is_some()
            || match op {
                MuteChat => muted || ignored,
                MuteEmotes => hidden,
                Friend => friend,
            };

        let msg = disabled.unwrap_or_else(|| match (op, checked) {
            (MuteChat, false) => tr("Mute chat", "Скрыть сообщения"),
            (MuteChat, true) => tr("Unmute chat", "Показывать сообщения"),
            (MuteEmotes, false) => tr("Mute emoticons", "Скрыть эмоции"),
            (MuteEmotes, true) => tr("Unmute emoticons", "Показывать эмоции"),
            (Friend, false) => tr("Add friend", "Добавить в друзья"),
            (Friend, true) => tr("Remove friend", "Удалить из друзей"),
        });
        (checked, disabled.is_none(), msg)
    }
    pub(super) fn player_action(&mut self, id: i32, action: PlayerAction) -> Result<()> {
        let c = self.active_client();
        let s = c.snapshot().context("missing snapshot")?;
        anyhow::ensure!(
            s.local_id() != Some(id) && s.get(PLAYER_INFO, id).is_some(),
            "Player has left"
        );
        let (name, clan) = (s.name(id), s.clan(id));
        if action == PlayerAction::Friend {
            let contacts = &mut self.browser.friends;
            if !contacts.remove(&name, &clan) {
                contacts.add(&name, &clan)?;
            }
            self.browser.search();
            return Ok(());
        }
        let (mut chat, mut icons) = c.chat.slot_mutes(id);
        let unignore = action == PlayerAction::MuteChat && c.chat.ignored().any(|n| n == name);
        if action == PlayerAction::MuteChat {
            chat = !chat && !unignore;
        } else {
            icons = !icons;
        }
        for client in self
            .client
            .iter_mut()
            .chain(self.dummy.iter_mut().map(|d| &mut d.client))
        {
            if unignore {
                client.chat.ignore(&name, false)?;
            }
            if let Some(s) = client.snapshot()
                && s.name(id) == name
                && s.clan(id) == clan
            {
                client.chat.set_slot_mutes(id, chat, icons);
            }
        }
        Ok(())
    }
    fn pause_action(&mut self, action: MenuAction, observer: bool) -> Result<()> {
        use MenuAction::*;
        match action {
            AutoCamera => self.toggle_auto_camera(),
            Disconnect => {
                if self.ask_to_leave(confirmation::Request::Disconnect) {
                    return Ok(());
                }
                self.leave_menu();
                self.disconnect();
            }
            ShowPlayers => {
                self.select_pause_tab(Tab::Players);
            }
            Resume => self.leave_menu(),
            Kill => {
                self.command("kill")?;
                self.leave_menu();
            }
            Player(id, op) => self.player_action(id, op)?,
            Spectate | ChangeTeam | Join(_) | Ready | LockView | TogglePause | Follow(_) => {
                match action {
                    Follow(id) => self.command(&format!("spectate {id}"))?,
                    ChangeTeam => self.command(if observer { "team 0" } else { "team -1" })?,
                    Join(team) => self.command(&format!("team {team}"))?,
                    Ready => self.command("ready_change")?,
                    Spectate => self.command("say /spec")?,
                    LockView => self.command("spec_lock")?,
                    _ => self.command("say /pause")?,
                }
                self.leave_menu();
            }
            Dummy => {
                if self.dummy.is_some() && self.ask_to_leave(confirmation::Request::Dummy) {
                    return Ok(());
                }
                self.set_dummy_connection(self.dummy.is_none())?;
                self.leave_menu();
            }
            Record => {
                let recording = self.client.as_ref().is_some_and(|c| c.recording());
                self.command(if recording { "stoprecord" } else { "record" })?;
            }
        }
        Ok(())
    }

    fn classic_buttons(
        &self,
        observer: bool,
        watching: bool,
        blocks: &TeamButtonBlocks,
        mut item: impl FnMut(f32, f32, &str, MenuAction, Option<&str>),
    ) {
        use MenuAction::*;
        let tr = language(self.locale);
        let snap = self.active_client().snapshot();
        let teams = snap.and_then(|s| s.round_info()).is_some_and(|r| r.teams);
        let lock = if self.controls.spec_lock {
            tr("Unlock view", "Отпустить")
        } else {
            tr("Lock view", "Закрепить")
        };
        if observer {
            if teams && blocks.join.is_none() {
                item(0., 99., tr("Red", "Красные"), Join(0), None);
                item(105., 90., tr("Blue", "Синие"), Join(1), None);
                item(201., 95., tr("Free view", "Свободно"), Follow(-1), None);
            } else {
                item(
                    0.,
                    140.,
                    tr("Join game", "Войти в игру"),
                    ChangeTeam,
                    blocks.join.as_deref(),
                );
                item(
                    146.,
                    150.,
                    tr("Free view", "Своб. камера"),
                    Follow(-1),
                    None,
                );
            }
            item(302., 115., lock, LockView, None);
            return;
        }
        let local = snap.and_then(|s| Some((s, s.local_id()?)));
        let ready = local
            .and_then(|(s, id)| s.appearance7(id))
            .is_some_and(|(_, flags)| flags & 8 != 0);
        item(
            0.,
            140.,
            tr("Spectate", "В зрители"),
            ChangeTeam,
            blocks.join.as_deref(),
        );
        item(
            146.,
            140.,
            if ready {
                tr("Unready", "Не готов")
            } else {
                tr("Ready", "Готов")
            },
            Ready,
            None,
        );
        if watching {
            item(292., 125., lock, LockView, None);
        } else if teams {
            let red = local
                .and_then(|(s, id)| s.get(PLAYER_INFO, id))
                .is_some_and(|p| p[2] == 0);
            item(
                292.,
                125.,
                if red {
                    tr("Join blue", "В синие")
                } else {
                    tr("Join red", "В красные")
                },
                Join(i32::from(red)),
                blocks.switch.as_deref(),
            );
        } else {
            item(292., 125., tr("Players", "Игроки"), ShowPlayers, None);
        }
    }

    fn game_page(&self, c: &Canvas, m: Vec2, observer: bool, watching: bool) -> Option<MenuAction> {
        use MenuAction::*;
        let tr = language(self.locale);
        let edge = (360. * c.size.x / c.size.y).max(512.) - 12.;
        let left = 512. - edge + 12.;
        let right = 512. + edge - 12.;
        c.rounded_corners(
            Rect::new(512. - edge, 40., edge * 2., 54.),
            12.,
            self.hud.menu_color(true),
            [false, false, true, true],
        );
        let client = self.active_client();
        let blocks = client_team_button_blocks(client, observer, self.locale);
        let mut action = None;
        let mut item = |x, w, label: &str, cmd, disabled: Option<&str>| {
            let r = Rect::new(x, 53., w, 30.);
            let hot = r.contains(m) && disabled.is_none();
            c.rounded(
                r,
                6.,
                WHITE.with_alpha(if disabled.is_some() {
                    0.12
                } else if hot {
                    0.7
                } else {
                    0.5
                }),
            );
            let label = disabled.unwrap_or(label);
            let font = (13..=21)
                .rev()
                .find(|&n| c.width(label, n) <= w - 6.)
                .unwrap_or(13);
            c.outlined(
                &fit(c, label, w - 6., font),
                x + (w - c.width(label, font).min(w - 6.)) * 0.5,
                68. + font as f32 * 0.34,
                font,
                WHITE,
            );
            if hot && self.keys.clicked() {
                action = Some(cmd);
            }
        };
        if client.classic7() {
            self.classic_buttons(observer, watching, &blocks, |x, w, label, cmd, disabled| {
                item(left + x, w, label, cmd, disabled)
            });
        } else if watching {
            item(
                left,
                144.,
                tr("Join game", "Войти в игру"),
                if observer { ChangeTeam } else { TogglePause },
                blocks.join.as_deref(),
            );
            if observer {
                item(
                    left + 194.,
                    108.,
                    tr("Free view", "Свободно"),
                    Follow(-1),
                    None,
                );
            } else {
                item(left + 194., 108., tr("Return", "Вернуться"), Spectate, None);
            }
            let lock = if self.controls.spec_lock {
                tr("Unlock view", "Отпустить")
            } else {
                tr("Lock view", "Закрепить")
            };
            item(left + 308., 120., lock, LockView, None);
        } else {
            item(left, 144., tr("Spectate", "Наблюдать"), ChangeTeam, None);
            item(left + 150., 78., tr("Kill", "Умереть"), Kill, None);
            item(left + 234., 78., tr("Pause", "Пауза"), TogglePause, None);
            item(left + 318., 110., tr("Watch", "Наблюдать"), Spectate, None);
        }
        item(
            right - 528.,
            168.,
            if self.client.as_ref().is_some_and(|c| c.recording()) {
                tr("Stop record", "Остановить")
            } else {
                tr("Record demo", "Запись демо")
            },
            Record,
            None,
        );
        item(
            right - 354.,
            204.,
            if self.dummy.is_some() {
                tr("Disconnect Dummy", "Отключить Dummy")
            } else {
                tr("Connect Dummy", "Подключить Dummy")
            },
            Dummy,
            None,
        );
        item(
            right - 144.,
            144.,
            tr("Disconnect", "Отключиться"),
            Disconnect,
            None,
        );
        if (observer || watching) && !client.classic7() {
            let b = Rect::new(left + 150., 53., 38., 30.);
            let hot = b.contains(m);
            let enabled = self.keys.camera.cl_spec_auto_sync != 0;
            let active = self.synced_camera().is_some();
            c.rounded(
                b,
                6.,
                WHITE.with_alpha(if hot {
                    0.7
                } else if active {
                    0.5
                } else {
                    0.2
                }),
            );
            ui::Icon::Camera.draw(c, vec2(b.x + 19., 68.), 19, WHITE);
            if !active {
                c.draw_line(b.x + 7., 58., b.x + 31., 78., 2., Color::from_hex(0xff0000));
            }
            if hot {
                let hint = if !enabled {
                    tr(
                        "Auto-sync player camera: Disabled",
                        "Синхронизация камеры: выключена",
                    )
                } else if client
                    .snapshot()
                    .and_then(|s| s.spectator_view())
                    .is_none_or(|v| v.0 < 0)
                {
                    tr(
                        "Auto-sync player camera: Enabled",
                        "Синхронизация камеры: включена",
                    )
                } else if self.available_camera().is_none() {
                    tr(
                        "Auto-sync player camera: Unavailable for this player",
                        "Синхронизация камеры: недоступна для этого игрока",
                    )
                } else if active {
                    tr(
                        "Auto-sync player camera: Active",
                        "Синхронизация камеры: активна",
                    )
                } else {
                    tr(
                        "Auto-sync player camera: Inactive",
                        "Синхронизация камеры: неактивна",
                    )
                };
                let w = c.width(hint, 16) + 20.;
                c.rounded(Rect::new(b.x, 95., w, 30.), 6., BLACK.with_alpha(0.8));
                c.outlined(hint, b.x + 10., 116., 16, WHITE);
                if self.keys.clicked() {
                    action = Some(AutoCamera);
                }
            }
        }
        action
    }

    fn players_page(&mut self, renderer: &Renderer, m: Vec2, watching: bool) -> Option<MenuAction> {
        let c = &renderer.canvas;
        let tr = language(self.locale);
        let client = self.active_client();
        let snap = client.snapshot()?;
        let mut players: Vec<_> = snap
            .objects(PLAYER_INFO)
            .filter(|(id, _)| Some(*id) != snap.local_id())
            .collect();
        players.sort_by_cached_key(|(id, _)| (snap.name(*id).to_lowercase(), *id));
        let edge = (360. * c.size.x / c.size.y).max(512.) - 12.;
        let left = 512. - edge + 24.;
        let right = 512. + edge - 24.;
        const VISIBLE: usize = 20;
        let max = players.len().saturating_sub(VISIBLE);
        let delta = (isize::from(self.keys.pressed(KeyCode::PageDown))
            - isize::from(self.keys.pressed(KeyCode::PageUp)))
            * VISIBLE as isize
            - (self.keys.wheel * 3.) as isize;
        let mut page = self.pause.page.saturating_add_signed(delta).min(max);
        use PlayerAction::*;
        let ops = [MuteChat, MuteEmotes, Friend];
        let op_x = |i: usize| right - 238.8 + i as f32 * 100.8;
        let mut hint = String::new();
        c.rounded_corners(
            Rect::new(left - 24., 40., edge * 2., 668.),
            12.,
            self.hud.menu_color(true),
            [false, false, true, true],
        );
        c.rounded(
            Rect::new(left - 12., 52., right - left + 24., 644.),
            12.,
            WHITE.with_alpha(0.25),
        );
        c.outlined(tr("Player", "Игрок"), left, 95., 29, WHITE);
        let area = Rect::new(left, 105., right - left, 579.);
        c.rounded(area, 6., BLACK.with_alpha(0.15));
        if max > 0 {
            let rail = Rect::new(right - 18., 111., 12., 567.);
            let h = rail.h * VISIBLE as f32 / players.len() as f32;
            if rail.contains(m) && self.keys.left_down() {
                page = (((m.y - rail.y - h / 2.) / (rail.h - h)).clamp(0., 1.) * max as f32).round()
                    as usize;
            }
            c.rounded(rail, 6., WHITE.with_alpha(0.25));
            c.rounded(
                Rect::new(
                    rail.x,
                    rail.y + (rail.h - h) * page as f32 / max as f32,
                    rail.w,
                    h,
                ),
                6.,
                WHITE.with_alpha(0.7),
            );
        }
        let icon = renderer.gui_icons.size;
        for (i, label) in [
            tr("Mute chat", "Скрыть сообщения"),
            tr("Mute emoticons", "Скрыть эмоции"),
            tr("Friend", "Друг"),
        ]
        .iter()
        .enumerate()
        {
            let x = op_x(i);
            c.sprite(
                &renderer.gui_icons,
                Rect::new(i as f32 * icon.x / 3., 0., icon.x / 3., icon.y),
                vec2(x, 84.),
                vec2(76.8, 38.4),
                0.,
                false,
                WHITE,
            );
            if Rect::new(x - 38., 64., 76., 41.).contains(m) {
                hint = label.to_string();
            }
        }
        let mut action = None;
        for (i, (id, p)) in players.into_iter().skip(page).take(VISIBLE).enumerate() {
            let r = Rect::new(
                left,
                105. + i as f32 * 28.8,
                right - left - if max > 0 { 24. } else { 0. },
                28.8,
            );
            let name = snap.name(id);
            let clan = snap.clan(id);
            let hot = watching && p[2] >= 0 && r.contains(m) && m.x < right - 300.;
            if hot && self.keys.clicked() {
                action = Some(MenuAction::Follow(id));
            }
            if hot || (i + page).is_multiple_of(2) {
                c.rounded(r, 6., WHITE.with_alpha(if hot { 0.4 } else { 0.25 }));
            }
            let y = r.y + 21.;
            let pt = vec2(left + 14.4, r.y + 17.);
            renderer.player_tee((snap, id, 1.), pt, 0.45, 0., Default::default(), 0);
            if (m - pt).length() < 20. {
                hint = snap.skin_label(id).to_string();
            }
            let column = (right - left - 384. - 33.6) / 2.;
            c.outlined(&fit(c, &name, column - 6., 17), left + 33.6, y, 17, WHITE);
            c.outlined(
                &fit(c, &clan, column - 6., 17),
                left + 33.6 + column,
                y,
                17,
                WHITE,
            );
            renderer.flags.draw_alpha(
                c,
                snap.country(id).unwrap_or(-1),
                vec2(right - 362.4, r.y + 14.4),
                43.2,
                0.5,
            );
            for (j, op) in ops.iter().copied().enumerate() {
                // DDNet leaves 30 units after mute, then 10 after emoticons.
                let x = right - [250.8, 138., 49.2][j];
                let hit = Rect::new(x - 12., r.y + 2.4, 24., 24.);
                let (checked, enabled, msg) = self.player_button(id, &name, &clan, op);
                if hit.contains(m) {
                    if !enabled {
                        hint = msg.to_owned();
                    } else if self.keys.clicked() {
                        action = Some(MenuAction::Player(id, op));
                    }
                }
                let alpha = if enabled { 1. } else { 0.5 };
                let cy = r.y + 14.4;
                c.draw_circle(x, cy, 11.4, BLACK.with_alpha(0.48 * alpha));
                c.draw_circle(x, cy, 9.5, WHITE.with_alpha(alpha));
                c.draw_circle(x, cy, 6.6, Color::from_hex(0x454545).with_alpha(alpha));
                c.draw_circle(
                    x,
                    cy,
                    4.6,
                    if checked {
                        WHITE.with_alpha(alpha)
                    } else {
                        WHITE.with_alpha(0.28 * alpha)
                    },
                );
                if enabled && hit.contains(m) {
                    c.draw_circle(x, cy, 11.4, WHITE.with_alpha(0.2));
                }
            }
        }
        if !hint.is_empty() {
            let width = c.width(&hint, 16) + 16.;
            let x = (m.x + 12.).min(right - width);
            let y = (m.y + 20.).min(680.);
            c.rounded(Rect::new(x, y, width, 26.), 5., BLACK.with_alpha(0.8));
            c.outlined(&hint, x + 8., y + 19., 16, WHITE);
        }
        self.pause.page = page;
        action
    }
    fn server_page(&mut self, renderer: &Renderer, m: Vec2) {
        let c = &renderer.canvas;
        let tr = language(self.locale);
        let edge = (360. * c.size.x / c.size.y).max(512.) - 12.;
        let left = 512. - edge + 12.;
        let w = edge - 18.;
        c.rounded_corners(
            Rect::new(left - 12., 40., edge * 2., 668.),
            12.,
            self.hud.menu_color(true),
            [false, false, true, true],
        );
        for (x, y, width, title) in [
            (left, 53., w, tr("Server info", "О сервере")),
            (518., 53., w, tr("Game info", "Об игре")),
            (left, 381., w * 2. + 12., "MOTD"),
        ] {
            c.rounded(Rect::new(x, y, width, 315.), 10., WHITE.with_alpha(0.25));
            c.outlined(title, x + 12., y + 44., 38, WHITE);
        }
        let client = self.active_client();
        let Some(addr) = client.server_address() else {
            return;
        };
        let info = client.server_info.as_ref();
        let snap = client.snapshot();
        let local = snap.and_then(|s| s.local_id().map(|id| (s, id)));
        let name = info.map_or("", |s| s.name.as_str());
        let line = |x, y, label: &str, value: &str| {
            let msg = if label.is_empty() {
                value.to_owned()
            } else {
                format!("{label}: {value}")
            };
            c.outlined(&fit(c, &msg, w - 24., 24), x + 12., y, 24, WHITE);
        };
        line(left, 129., "", name);
        let address = if self.options.cl_streamer_mode != 0 {
            "***".to_owned()
        } else {
            addr.to_string()
        };
        line(left, 177., tr("Address", "Адрес"), &address);
        if let Some((s, id)) = local
            && let Some(p) = s.get(PLAYER_INFO, id)
        {
            line(left, 201., tr("Ping", "Пинг"), &p[4].to_string());
        }
        if let Some(info) = info {
            line(left, 225., tr("Version", "Версия"), &info.version);
            line(
                left,
                249.,
                tr("Password", "Пароль"),
                if info.password {
                    tr("Yes", "Да")
                } else {
                    tr("No", "Нет")
                },
            );
            line(518., 129., tr("Game type", "Тип игры"), &info.game_type);
        }
        let community = tr("Community", "Сообщество");
        line(left, 273., community, "");
        let pos = vec2(left + 61. + c.width(community, 24), 265.);
        let group = self
            .browser
            .entries
            .iter()
            .find(|e| e.address == addr || e.addresses.contains(&addr))
            .map(|e| e.group.id.as_str())
            .unwrap_or_default();
        if !self.browser.groups.icons.draw(c, group, pos, true, 46.) {
            renderer.flags.draw(c, -1, pos, 42.);
        }
        line(518., 153., tr("Map", "Карта"), &client.map_name);
        let mut y = 177.;
        if let Some(s) = snap {
            if let Some(round) = s.round_info() {
                for (title, value) in [
                    (tr("Score limit", "Лимит очков"), round.score_limit),
                    (tr("Time limit", "Лимит времени"), round.time_limit),
                ] {
                    if value > 0 {
                        line(518., y, title, &value.to_string());
                        y += 24.;
                    }
                }
                if round.round > 0 && round.rounds > 0 {
                    line(
                        518.,
                        y,
                        tr("Round", "Раунд"),
                        &format!("{}/{}", round.round, round.rounds),
                    );
                    y += 24.;
                }
            }
            if let Some((_, ex)) = s.extended(rivive::snapshot::GAME_INFO_EX).next()
                && let Some(status) = team_status(
                    ex,
                    client
                        .map
                        .as_ref()
                        .map(|map| map.team_settings)
                        .unwrap_or_default(),
                    self.locale,
                )
            {
                line(518., y, tr("Teams", "Команды"), &status);
                y += 24.;
            }
            let count = s.objects(PLAYER_INFO).count();
            line(
                518.,
                y,
                tr("Players", "Игроки"),
                &info.map_or_else(
                    || count.to_string(),
                    |i| format!("{count}/{}", i.max_clients),
                ),
            );
        }
        let lines = client
            .map_description
            .lines()
            .chain((!client.map_description.is_empty() && !client.motd.is_empty()).then_some(""))
            .chain(client.motd.lines())
            .flat_map(|line| {
                if line.is_empty() {
                    vec![""]
                } else {
                    chat::wrap(line, w * 2. - 12., |s| c.width(s, 19))
                }
            })
            .collect::<Vec<_>>();
        let max = lines.len().saturating_sub(12);
        let offset = self
            .pause
            .page
            .saturating_add_signed(
                (-self.keys.wheel * 3.) as isize
                    + isize::from(self.keys.pressed(KeyCode::ArrowDown))
                    - isize::from(self.keys.pressed(KeyCode::ArrowUp))
                    + 12 * (isize::from(self.keys.pressed(KeyCode::PageDown))
                        - isize::from(self.keys.pressed(KeyCode::PageUp))),
            )
            .min(max);
        for (i, line) in lines.into_iter().skip(offset).take(12).enumerate() {
            c.outlined(line, left + 14., 452. + i as f32 * 20., 19, WHITE);
        }
        let favorite = Rect::new(left + 12., 332., w - 264., 24.);
        ui::checkbox(
            c,
            vec2(favorite.x + 10., 344.),
            10.,
            self.browser.favorites.contains(&addr),
        );
        c.outlined(
            tr("Favorite", "Избранное"),
            favorite.x + 29.,
            350.,
            16,
            WHITE,
        );
        let copy = Rect::new(left + w - 252., 332., 240., 24.);
        let label = tr("Copy info", "Скопировать");
        c.rounded(
            copy,
            5.,
            WHITE.with_alpha(if copy.contains(m) { 0.75 } else { 0.5 }),
        );
        c.outlined(
            label,
            copy.x + (copy.w - c.width(label, 16)) / 2.,
            350.,
            16,
            WHITE,
        );
        if self.keys.clicked() && copy.contains(m) {
            let nickname = local.map(|(s, id)| s.name(id)).unwrap_or_default();
            let value = format!("{name}\nAddress: ddnet://{address}\nMy IGN: {nickname}\n");
            if !self.browser.copy_text(value) {
                self.pause.message = tr("Clipboard unavailable", "Буфер обмена недоступен").into();
            }
        } else if self.keys.clicked() && favorite.contains(m) {
            self.browser.favorites.toggle(&[addr], self.config.sixup);
            self.browser.search();
        }
        self.pause.page = offset;
    }

    // Apply navigation after drawing the current page. Otherwise a click can
    // present a frame with only the tab strip and an empty panel.
    pub(super) fn pause_bar(&mut self, c: &Canvas, m: Vec2) {
        let tr = language(self.locale);
        let edge = (360. * c.size.x / c.size.y).max(512.) - 12.;
        let right = 512. + edge;
        let mut x = 512. - edge;
        for (width, label, tab) in [
            (108., tr("Game", "Игра"), Tab::Game),
            (108., tr("Players", "Игроки"), Tab::Players),
            (156., tr("Server info", "Информация"), Tab::Server),
            (108., tr("Browser", "Браузер"), Tab::Browser),
            (108., tr("Ghost", "Тень"), Tab::Ghosts),
            (120., tr("Call vote", "Голосование"), Tab::Vote),
        ] {
            if tab == Tab::Ghosts && !self.race_tab_available() {
                continue;
            }
            let r = Rect::new(x, 12., width, 28.8);
            let hot = r.contains(m);
            let active = tab == self.pause.tab;
            let color = if hot && !active {
                WHITE.with_alpha(0.75)
            } else {
                self.hud.menu_color(active)
            };
            c.rounded_corners(
                r,
                12.,
                color,
                [tab == Tab::Game, tab == Tab::Vote, false, false],
            );
            let font = if c.width(label, 19) > width - 5. {
                16
            } else {
                19
            };
            c.outlined(
                label,
                x + (width - c.width(label, font)) * 0.5,
                33.,
                font,
                WHITE,
            );
            if hot
                && self.keys.clicked()
                && !active
                && (!self.start_settings || self.commit_profile())
            {
                self.select_pause_tab(tab);
            }
            x += width;
        }
        use ui::Icon;
        let now = Instant::now();
        for (i, glyph) in [Icon::Power, Icon::Settings, Icon::Editor, Icon::Demos]
            .into_iter()
            .enumerate()
        {
            let mut r = Rect::new(right - 39.6 - i as f32 * 51.6, 12., 39.6, 28.8);
            let hot = r.contains(m);
            if hot {
                // The same four icons appear left to right at indices 4..=7 in menu_bar.
                self.menu_hover = Some((7 - i, now));
            }
            let active = i == 1 && self.pause.tab == Tab::Settings;
            let lift = self.pause.icons[i].lift(now, hot || active);
            r.y -= lift;
            r.h += lift;
            let color = if active || !hot {
                self.hud.menu_color(active)
            } else if i == 0 {
                Color::from_hex(0xff0000).with_alpha(0.5)
            } else {
                WHITE.with_alpha(0.75)
            };
            c.rounded_corners(r, 12., color, [true, true, false, false]);
            ui::icon(c, glyph, vec2(r.x + 19.8, 26.4 - lift));
            if hot && self.keys.clicked() && !active {
                if self.start_settings && !self.commit_profile() {
                    return;
                }
                match i {
                    0 => {
                        if !self.ask_to_leave(confirmation::Request::Quit) {
                            self.console.quit = true;
                        }
                    }
                    1 => self.open_game_settings(),
                    2 => {
                        if let Err(err) = self.editor_command("editor", "") {
                            self.notice = Some((err.to_string(), Instant::now()));
                        } else {
                            self.leave_menu();
                        }
                    }
                    _ => self.confirm_switch(confirmation::Request::Demos),
                }
            }
        }
    }

    pub(super) fn draw_pause(&mut self, renderer: &Renderer) {
        let c = &renderer.canvas;
        c.screen_layout();
        let mouse = c.menu_layout(self.keys.cursor);
        let modal = self.pause.tab == Tab::Browser
            && (self.flag_picker.is_some() || self.browser.pages.contacts.confirm.is_some())
            || self.pause.tab == Tab::Vote && self.voting.reviewing();
        let m = if modal { Vec2::splat(-10000.) } else { mouse };
        let snap = self.active_client().snapshot();
        let observer = snap.is_some_and(|s| s.spectating());
        let watching = observer || snap.is_some_and(|s| s.spectator_view().is_some());
        let mut action = None;
        if self.keys.enter() && matches!(self.pause.tab, Tab::Game | Tab::Players | Tab::Server) {
            action = Some(MenuAction::Resume);
        }
        let page_action = match self.pause.tab {
            Tab::Settings => {
                self.settings_menu(renderer, m);
                c.screen_layout();
                return;
            }
            Tab::Game => self.game_page(c, m, observer, watching),
            Tab::Browser => {
                ui::browser(renderer, self, mouse);
                None
            }
            Tab::Players => self.players_page(renderer, m, watching),
            Tab::Ghosts | Tab::Vote => {
                let edge = (360. * c.size.x / c.size.y).max(512.) - 12.;
                c.rounded_corners(
                    Rect::new(512. - edge, 40., edge * 2., 668.),
                    12.,
                    self.hud.menu_color(true),
                    [false, false, true, true],
                );
                if self.pause.tab == Tab::Vote {
                    self.voting_menu(renderer);
                } else {
                    self.ghosts_menu(c);
                }
                None
            }
            Tab::Server => {
                self.server_page(renderer, m);
                None
            }
        };
        if !self.pause.message.is_empty() {
            let msg = fit(c, &self.pause.message, 895., 17);
            c.outlined(
                &msg,
                (1024. - c.width(&msg, 17)) * 0.5,
                715.,
                17,
                Color::from_hex(0xff9a86),
            );
        }
        if !modal && self.pause.tab != Tab::Browser && self.keys.ctrl_pressed(KeyCode::KeyD) {
            action = Some(MenuAction::Disconnect);
        }
        if let Some(cmd) = action.or(page_action) {
            self.pause.message = self
                .pause_action(cmd, observer)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        if self.keys.game_menu {
            self.pause_bar(c, m);
        }
        c.screen_layout();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tab_lift_reverses_during_hover_and_settles_after_a_pause() {
        let mut animation = TabAnimation::default();
        let start = Instant::now();
        let mut lift = |ms, active| animation.lift(start + Duration::from_millis(ms), active);
        assert_eq!(lift(0, true), 0.);
        assert_eq!(lift(50, true), 1.5);
        assert_eq!(lift(75, false), 0.75);
        assert_eq!(lift(175, true), 3.);
        assert_eq!(lift(600, false), 3.);
        assert_eq!(lift(700, false), 0.);
    }
    #[test]
    fn ghost_tab_follows_server_race_flag() {
        for game in ["Race", "FastCap", "DDRaceNetwork"] {
            assert!(show_ghost_tab(&[], game));
            assert!(show_ghost_tab(&[0, 0], game));
            assert!(!show_ghost_tab(&[0, 1], game));
        }
        for game in ["CTF", "DM", "FNG", ""] {
            assert!(!show_ghost_tab(&[], game));
        }
        for bit in 0..32 {
            let flags = 1 << bit;
            assert_eq!(
                show_ghost_tab(&[flags, 2], "DM"),
                matches!(bit, 1 | 2 | 4 | 5)
            );
            assert_eq!(show_ghost_tab(&[flags, 3], "Race"), bit == 10);
        }
    }
    #[test]
    #[ignore = "requires DDNET_SERVER and loopback UDP"]
    fn roster_filters_follow_both_connections_on_original_server() -> Result<()> {
        use PlayerAction::*;
        let (_server, addr) = crate::test_server::start_with(&["sv_max_clients_per_ip 4"])?;
        let config = Config {
            visuals: true,
            cache: None,
            name: "Runner".into(),
            ..Config::default()
        };
        let mut a = App::new(vec2(1280., 800.), config, None, true);
        a.keys.focused = true;
        a.command(&format!("connect {addr}"))?;
        let mut guest = Client::connect(
            addr,
            Config {
                cache: None,
                name: "Guest".into(),
                clan: "Test".into(),
                country: 643,
                ..Config::default()
            },
        )?;
        let view = View::new(Vec2::ZERO, 1., a.keys.size);
        let until = |a: &mut App,
                     other: &mut Client,
                     label: &str,
                     done: &dyn Fn(&App, &Client) -> bool|
         -> Result<()> {
            let start = Instant::now();
            while !done(a, other) {
                anyhow::ensure!(
                    start.elapsed() < Duration::from_secs(8),
                    "timeout waiting for {label}"
                );
                other.update(&Input::default())?;
                a.update_players(view)?;
                std::thread::sleep(Duration::from_millis(3));
            }
            Ok(())
        };
        until(&mut a, &mut guest, "other player", &|a, g| {
            g.state() == State::Online
                && a.active_client().state() == State::Online
                && a.active_client()
                    .snapshot()
                    .is_some_and(|s| s.objects(PLAYER_INFO).any(|(id, _)| s.name(id) == "Guest"))
        })?;
        let id = guest.snapshot().unwrap().local_id().unwrap();
        assert_eq!(a.active_client().snapshot().unwrap().country(id), Some(643));
        let (info, _) = rivive::server_info::query(addr)?;
        assert!(
            info.roster
                .iter()
                .any(|p| p.name == "Guest" && p.country == 643)
        );
        a.player_action(id, MuteChat)?;
        a.player_action(id, MuteEmotes)?;
        a.command("dummy_connect")?;
        until(&mut a, &mut guest, "dummy", &|a, _| {
            a.dummy
                .as_ref()
                .is_some_and(|d| d.client.state() == State::Online)
        })?;
        a.command("cl_dummy 1")?;
        assert_eq!(a.active_client().chat.slot_mutes(id), (true, true));
        a.dummy.as_mut().unwrap().client.sounds.clear();
        guest.say("muted test", false)?;
        guest.emoticon(3)?;
        until(&mut a, &mut guest, "emote and chat echo", &|a, g| {
            g.messages.iter().any(|line| line.contains("muted test"))
                && a.active_client().emoticons.contains_key(&id)
        })?;
        let active = a.active_client();
        assert!(!active.chat.show_emoticon(active.snapshot().unwrap(), id));
        assert!(!active.sounds.iter().any(|e| matches!(e.id, 33 | 34)));
        assert!(!active.messages.iter().any(|m| m.contains("muted test")));
        a.player_action(id, MuteEmotes)?;
        assert_eq!(
            a.client.as_ref().unwrap().chat.slot_mutes(id),
            (true, false)
        );
        a.player_action(id, MuteChat)?;
        a.command("cl_show_chat_friends 1")?;
        guest.say("stranger test", false)?;
        until(&mut a, &mut guest, "filtered echo", &|_, g| {
            g.messages.iter().any(|line| line.contains("stranger test"))
        })?;
        a.player_action(id, Friend)?;
        assert!(a.browser.friends.contains("Guest", "Test"));
        guest.say("friend test", false)?;
        until(
            &mut a,
            &mut guest,
            "friend echo on both sockets",
            &|a, _| {
                [a.client.as_ref().unwrap(), a.active_client()]
                    .iter()
                    .all(|c| c.messages.iter().any(|line| line.contains("friend test")))
            },
        )?;
        let active = a.active_client();
        assert!(active.chat.show_emoticon(active.snapshot().unwrap(), id));
        assert!(active.sounds.iter().any(|e| e.id == 33));
        for c in [a.client.as_ref().unwrap(), active] {
            assert!(!c.messages.iter().any(|line| line.contains("stranger test")));
        }
        a.player_action(id, Friend)?;
        assert!(!a.browser.friends.contains("Guest", "Test"));
        a.disconnect();
        Ok(())
    }
    #[test]
    fn pause_team_button_blocks_cover_lock_slots_and_cooldown() -> Result<()> {
        let rules = |team_lock, player_slots| {
            Some(rivive::ServerSettings7 {
                kick_vote: true,
                kick_min: 0,
                spec_vote: true,
                team_lock,
                team_balance: false,
                player_slots,
            })
        };
        assert_eq!(
            team_button_blocks(None, Some(2), 0, true, crate::desktop::Locale::ENGLISH),
            TeamButtonBlocks {
                join: None,
                switch: None,
            }
        );
        assert_eq!(
            team_button_blocks(None, Some(2), 4, false, crate::desktop::Locale::ENGLISH),
            TeamButtonBlocks {
                join: Some("Wait 4 s".into()),
                switch: Some("Wait 4 s".into()),
            }
        );
        assert_eq!(
            team_button_blocks(
                rules(true, 2),
                Some(2),
                3,
                true,
                crate::desktop::Locale::ENGLISH
            ),
            TeamButtonBlocks {
                join: Some("Locked".into()),
                switch: Some("Locked".into()),
            }
        );
        assert_eq!(
            team_button_blocks(
                rules(true, 2),
                Some(2),
                3,
                false,
                crate::desktop::Locale::ENGLISH
            ),
            TeamButtonBlocks {
                join: Some("Wait 3 s".into()),
                switch: Some("Locked".into()),
            }
        );
        assert_eq!(
            team_button_blocks(
                rules(false, 4),
                Some(4),
                2,
                true,
                crate::desktop::Locale::ENGLISH
            ),
            TeamButtonBlocks {
                join: Some("Full".into()),
                switch: Some("Wait 2 s".into()),
            }
        );
        assert_eq!(
            team_button_blocks(
                rules(false, 4),
                Some(4),
                2,
                false,
                crate::desktop::Locale::ENGLISH
            ),
            TeamButtonBlocks {
                join: Some("Wait 2 s".into()),
                switch: Some("Wait 2 s".into()),
            }
        );
        assert_eq!(
            team_button_blocks(
                rules(false, 4),
                Some(3),
                0,
                true,
                crate::desktop::Locale::ENGLISH
            ),
            TeamButtonBlocks {
                join: None,
                switch: None,
            }
        );
        assert_eq!(
            team_button_blocks(
                rules(false, 4),
                Some(4),
                2,
                true,
                crate::desktop::Locale::RUSSIAN
            ),
            TeamButtonBlocks {
                join: Some("Мест нет".into()),
                switch: Some("Ждать 2 с".into()),
            }
        );

        let server = std::net::UdpSocket::bind("127.0.0.1:0")?;
        server.set_read_timeout(Some(Duration::from_secs(1)))?;
        let mut client = Client::connect(
            server.local_addr()?,
            Config {
                sixup: true,
                cache: None,
                ..Default::default()
            },
        )?;
        let mut buf = [0u8; 1400];
        let (n, peer) = server.recv_from(&mut buf)?;
        assert!(n >= 12);
        let local: [u8; 4] = buf[8..12].try_into()?;
        let mut pkt = vec![0x04, 0, 0];
        pkt.extend_from_slice(&local);
        pkt.push(5);
        pkt.extend_from_slice(&[1, 2, 3, 4]);
        server.send_to(&pkt, peer)?;
        client.update(&Input::default())?;
        let _ = server.recv_from(&mut buf)?;
        let mut accept = vec![0x04, 0, 0];
        accept.extend_from_slice(&local);
        accept.push(2);
        server.send_to(&accept, peer)?;
        client.update(&Input::default())?;

        let send_settings = |seq: u8, team_lock: u8| -> Result<()> {
            let mut msg = vec![0, 0, 1];
            msg.extend_from_slice(&local);
            msg.extend_from_slice(&[64, 7, seq, 34, 1, 0, 1, team_lock, 0, 16]);
            server.send_to(&msg, peer)?;
            Ok(())
        };
        send_settings(1, 1)?;
        client.update(&Input::default())?;

        let mut a = App::new(vec2(800., 600.), Config::default(), None, true);
        a.client = Some(client);
        assert_eq!(
            client_team_button_blocks(a.active_client(), true, crate::desktop::Locale::ENGLISH),
            TeamButtonBlocks {
                join: Some("Locked".into()),
                switch: Some("Locked".into()),
            }
        );
        assert_eq!(
            client_team_button_blocks(a.active_client(), false, crate::desktop::Locale::ENGLISH),
            TeamButtonBlocks {
                join: None,
                switch: Some("Locked".into()),
            }
        );
        send_settings(2, 0)?;
        a.client.as_mut().unwrap().update(&Input::default())?;
        assert_eq!(
            client_team_button_blocks(a.active_client(), true, crate::desktop::Locale::ENGLISH),
            TeamButtonBlocks {
                join: None,
                switch: None,
            }
        );
        Ok(())
    }

    #[test]
    #[ignore = "requires DDNET_SERVER and loopback UDP"]
    fn escape_returns_from_binding_to_settings_and_game() -> Result<()> {
        let (_server, addr) = crate::test_server::start()?;
        let mut a = App::new(
            vec2(1280., 800.),
            Config {
                cache: None,
                ..Config::default()
            },
            None,
            true,
        );
        a.keys.focused = true;
        a.command(&format!("connect {addr}"))?;
        let start = Instant::now();
        while a.active_client().state() != State::Online {
            anyhow::ensure!(
                start.elapsed() < Duration::from_secs(8),
                "did not reach game"
            );
            a.update_players(View::new(Vec2::ZERO, 1., a.keys.size))?;
            std::thread::sleep(Duration::from_millis(5));
        }
        a.keys.press(KeyCode::Escape, false, None);
        a.pause_input();
        assert!(a.keys.game_menu);
        a.options.ui_settings_page = 5;
        a.open_game_settings();
        assert!(a.start_settings && a.keys.game_menu);
        a.edit_binding("+left".into(), None);
        assert!(a.keys.binding.is_some());
        a.keys.press(KeyCode::Escape, false, None);
        a.controls_input();
        a.pause_input();
        assert!(a.keys.binding.is_none() && a.start_settings && a.keys.game_menu);
        a.close_settings();
        assert!(!a.keys.overlay_open() && !a.start_settings);
        a.keys.press(KeyCode::Escape, false, None);
        a.pause_input();
        assert!(a.keys.game_menu && a.start_settings && a.pause.tab == Tab::Settings);
        assert_eq!(a.options.ui_settings_page, 5);
        for tab in [Tab::Players, Tab::Server, Tab::Browser, Tab::Game] {
            a.select_pause_tab(tab);
            assert!(a.keys.game_menu && !a.start_settings);
            a.keys.press(KeyCode::Escape, false, None);
            a.pause_input();
            assert!(!a.keys.overlay_open());
            a.keys.press(KeyCode::Escape, false, None);
            a.pause_input();
            assert!(a.keys.game_menu && a.pause.tab == tab);
        }
        a.leave_menu();
        a.command("bind r sound_settings")?;
        for (key, ctrl, page) in [
            (KeyCode::F1, true, 5),
            (KeyCode::F9, true, 4),
            (KeyCode::F9, false, 7),
            (KeyCode::KeyR, false, 7),
        ] {
            if ctrl {
                a.keys.press(KeyCode::ControlLeft, false, None);
            }
            a.keys.press(key, false, None);
            a.settings_shortcuts();
            assert!(a.start_settings && a.keys.game_menu);
            assert_eq!(a.options.ui_settings_page, page);
            a.close_settings();
            assert!(!a.keys.overlay_open());
        }
        for (key, tab) in [(KeyCode::KeyV, Tab::Vote), (KeyCode::KeyG, Tab::Ghosts)] {
            a.keys.press(key, false, None);
            a.pause_shortcuts();
            assert!(a.keys.game_menu && a.pause.tab == tab);
            a.keys.press(KeyCode::Escape, false, None);
            a.pause_input();
            assert!(!a.keys.overlay_open());
            a.keys.press(KeyCode::Escape, false, None);
            a.pause_input();
            assert!(a.keys.game_menu && a.pause.tab == tab);
            a.leave_menu();
        }
        assert_eq!(a.active_client().state(), State::Online);
        a.open_game_settings();
        a.disconnect();
        assert!(!a.keys.overlay_open() && !a.start_settings && a.pause.tab == Tab::Settings);
        Ok(())
    }
}
