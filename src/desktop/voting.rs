mod admin;
use super::{
    ui::{MINT, MUTED, button, center, dialog, fit, text},
    *,
};
use admin::{Field, quote};
use rivive::PlayerVote;

#[derive(Default)]
pub(super) struct Panel {
    filter: String,
    reason: String,
    focus: Field,
    description: String,
    command: String,
    select: bool,
    offset: usize,
    row: usize,
    motd: bool,
    mode: Option<PlayerVote>,
    selected_player: Option<(i32, String)>,
    pending: Option<Proposal>,
    error: String,
    generation: u64,
    dummy: bool,
}

#[derive(Clone, PartialEq, Eq)]
enum Proposal {
    Option(String),
    Player(PlayerVote, i32, String),
}
impl Proposal {
    fn resolve(&self, c: &Client) -> Option<Choice> {
        match self {
            Self::Option(name) => c
                .vote_options
                .iter()
                .position(|v| v == name)
                .map(Choice::Call),
            Self::Player(kind, id, name) => c
                .vote_players()
                .into_iter()
                .find(|(i, n)| i == id && n == name)
                .map(|(i, n)| Choice::Player(*kind, i, n)),
        }
    }
    fn label(&self, locale: crate::desktop::Locale) -> String {
        let tr = language(locale);
        match self {
            Self::Option(name) => name.clone(),
            Self::Player(kind, id, name) => {
                let action = match kind {
                    PlayerVote::Spectate => tr("Move to spectators", "В зрители"),
                    PlayerVote::Kick => tr("Kick", "Исключить"),
                };
                format!("{action}   ·   {id}   {name}")
            }
        }
    }
}

enum Choice {
    Player(PlayerVote, i32, String),
    Close,
    Vote(bool),
    Call(usize),
    Force,
    Add,
    Remove(String),
}

impl Proposal {
    fn force(&self, client: &mut Client, reason: &str) -> Result<()> {
        anyhow::ensure!(self.resolve(client).is_some(), "Vote selection changed");
        client.rcon_command(&self.force_command(reason))
    }

    // Both strings may contain console delimiters. Keep each a single RCON argument.
    fn force_command(&self, reason: &str) -> String {
        match self {
            Self::Option(name) => format!("force_vote option {} {}", quote(name), quote(reason)),
            Self::Player(PlayerVote::Kick, id, _) => {
                format!("force_vote kick {id} {}", quote(reason))
            }
            Self::Player(PlayerVote::Spectate, id, _) => format!("set_team {id} -1"),
        }
    }
}

fn vote_restriction(
    kick_enabled: bool,
    spec_enabled: bool,
    kick_min_unmet: Option<usize>,
    mode: Option<PlayerVote>,
    locale: crate::desktop::Locale,
) -> Option<String> {
    let tr = language(locale);
    let kind = mode?;
    let enabled = match kind {
        PlayerVote::Kick => kick_enabled,
        PlayerVote::Spectate => spec_enabled,
    };
    if !enabled {
        Some(
            tr(
                "Vote disabled by the server",
                "Сервер отключил это голосование",
            )
            .to_owned(),
        )
    } else if kind == PlayerVote::Kick
        && let Some(min) = kick_min_unmet
    {
        Some(format!(
            "{} {min}",
            tr("Minimum number of players", "Минимум игроков")
        ))
    } else {
        None
    }
}

fn mode_restriction(
    client: &Client,
    mode: Option<PlayerVote>,
    locale: crate::desktop::Locale,
) -> Option<String> {
    vote_restriction(
        client.player_vote_enabled(PlayerVote::Kick),
        client.player_vote_enabled(PlayerVote::Spectate),
        client.kick_minimum_unmet(),
        mode,
        locale,
    )
}
impl App {
    pub fn voting_input(&mut self) {
        if !self.keys.vote_open
            && !self.keys.overlay_open()
            && self.controls.chat.is_none()
            && self.keys.hit(Action::Voting)
            && self.client.is_some()
            && self.active_client().playback().is_none()
            && self.active_client().state() == State::Online
        {
            self.open_vote_panel(false);
        }
    }
    pub(super) fn open_vote_panel(&mut self, motd: bool) {
        self.keys.vote_open = true;
        self.prepare_vote_panel(motd);
    }
    pub(super) fn prepare_vote_panel(&mut self, motd: bool) {
        self.voting = Panel {
            motd,
            generation: self.active_client().map_generation(),
            dummy: self.dummy.as_ref().is_some_and(|d| d.active),
            ..Default::default()
        };
        self.controls.release();
        self.keys.reset();
    }
    pub fn voting_menu(&mut self, renderer: &Renderer) {
        if !self.keys.game_menu {
            let c = &renderer.canvas;
            c.menu_layout(self.keys.cursor);
            let edge = (360. * c.size.x / c.size.y).max(512.) - 12.;
            c.rounded(
                Rect::new(512. - edge, 40., edge * 2., 668.),
                12.,
                self.hud.menu_color(true),
            );
        }
        let dummy = self.dummy.as_ref().is_some_and(|d| d.active);
        let mut panel = std::mem::take(&mut self.voting);
        let choice = if self.client.is_none()
            || self.active_client().state() != State::Online
            || self.active_client().map_generation() != panel.generation
            || dummy != panel.dummy
        {
            Some(Choice::Close)
        } else {
            panel.show(renderer, self.active_client(), &self.keys, self.locale)
        };
        if let Some(choice) = choice {
            let editing = matches!(choice, Choice::Add | Choice::Remove(_));
            let keep_open = match choice {
                Choice::Add | Choice::Remove(_) => true,
                Choice::Call(_) => self.options.ui_close_window_after_changing_setting == 0,
                Choice::Force => panel.mode.is_none(),
                _ => false,
            };
            let result = if let Some(client) = match &mut self.dummy {
                Some(d) if d.active => Some(&mut d.client),
                _ => self.client.as_mut(),
            } {
                match choice {
                    Choice::Close => Ok(()),
                    Choice::Add => panel.add_option(client),
                    Choice::Remove(name) => admin::remove_option(client, &name),
                    Choice::Force => panel
                        .pending
                        .as_ref()
                        .context("No vote selected")
                        .and_then(|proposal| proposal.force(client, &panel.reason)),
                    Choice::Vote(yes) => client.vote(yes),
                    Choice::Call(index) => client.call_vote(index, &panel.reason),
                    Choice::Player(kind, id, name) => {
                        client.call_player_vote(kind, id, &name, &panel.reason)
                    }
                }
            } else {
                Ok(())
            };
            match result {
                Ok(()) if keep_open => {
                    panel.pending = None;
                    if !editing {
                        panel.reason.clear();
                    }
                    panel.error.clear();
                }
                Ok(()) => {
                    self.keys.vote_open = false;
                    self.keys.game_menu = false;
                    self.keys.reset();
                    return;
                }
                Err(e) => panel.error = e.to_string(),
            }
        }
        self.voting = panel;
    }
}
impl Panel {
    fn navigate(&mut self, count: usize, visible: usize, keys: isize, wheel: isize) -> bool {
        let last = count.saturating_sub(visible);
        let players = self.mode.is_some();
        if players && keys == 0 {
            self.offset = self.offset.saturating_add_signed(wheel).min(last);
            return false;
        }
        let mut movement = if players { keys } else { keys + wheel };
        if players && self.selected_player.is_none() {
            self.row = self.offset.min(last);
            movement = movement.saturating_sub(1).max(0);
        }
        self.row = self
            .row
            .saturating_add_signed(movement)
            .min(count.saturating_sub(1));
        self.offset = self
            .offset
            .clamp((self.row + 1).saturating_sub(visible), self.row.min(last));
        players && count > 0
    }
    pub(super) fn reviewing(&self) -> bool {
        self.pending.is_some()
    }
    fn show(
        &mut self,
        renderer: &Renderer,
        client: &Client,
        k: &Keys,
        locale: crate::desktop::Locale,
    ) -> Option<Choice> {
        let c = &renderer.canvas;
        let tr = language(locale);
        let edge = (360. * c.size.x / c.size.y).max(512.) - 12.;
        let left = 512. - edge;
        let right = 512. + edge;
        let mouse = c.menu_layout(k.cursor);
        if !k.game_menu {
            c.outlined(tr("Server", "Сервер"), left + 14., 73., 20, WHITE);
            if button(
                k,
                c,
                Rect::new(right - 166., 51., 154., 28.),
                tr("Close  Esc", "Закрыть  Esc"),
                mouse,
                false,
            ) || k.pressed(KeyCode::Escape)
            {
                if self.pending.take().is_none() {
                    return Some(Choice::Close);
                }
                return None;
            }
            if button(
                k,
                c,
                Rect::new(right - 581., 51., 194., 28.),
                tr("Voting", "Голосования"),
                mouse,
                !self.motd,
            ) {
                self.motd = false;
                self.pending = None;
                self.offset = 0;
                self.row = 0;
            }
            if button(
                k,
                c,
                Rect::new(right - 381., 51., 209., 28.),
                tr("Server message", "Сообщение"),
                mouse,
                self.motd,
            ) {
                self.motd = true;
                self.pending = None;
                self.offset = 0;
            }
        } else if k.pressed(KeyCode::Escape) {
            self.pending = None;
            return None;
        }
        let step = |a, b| isize::from(k.pressed(a)) - isize::from(k.pressed(b));
        let delta = step(KeyCode::ArrowDown, KeyCode::ArrowUp);
        let wheel = 3 * (isize::from(k.wheel < 0.) - isize::from(k.wheel > 0.));
        let page = step(KeyCode::PageDown, KeyCode::PageUp);
        if self.motd {
            const N: usize = 22;
            c.rounded(
                Rect::new(left + 12., 91., edge * 2. - 24., 561.),
                6.,
                BLACK.with_alpha(0.15),
            );
            let lines: Vec<_> = client
                .map_description
                .lines()
                .chain(
                    (!client.map_description.is_empty() && !client.motd.is_empty()).then_some(""),
                )
                .chain(client.motd.lines())
                .flat_map(|line| chat::wrap(line, edge * 2. - 60., |s| c.width(s, 17)))
                .collect();
            self.offset = self
                .offset
                .saturating_add_signed(delta + wheel + page * N as isize)
                .min(lines.len().saturating_sub(N));
            for (i, s) in lines.iter().skip(self.offset).take(N).enumerate() {
                c.outlined(s, left + 24., 117. + i as f32 * 24.5, 17, WHITE);
            }
            if lines.is_empty() {
                center(
                    c,
                    tr("No server message", "Сервер не отправил сообщение"),
                    512.,
                    350.,
                    20,
                    MUTED,
                );
            }
            c.outlined(
                &fit(c, &client.map_name, edge * 2. - 52., 17),
                left + 24.,
                684.,
                17,
                WHITE,
            );
            return None;
        }
        if k.game_menu
            && let Some(v) = &client.vote
        {
            self.pending = None;
            if v.choice.is_none() {
                if k.pressed(KeyCode::F3) {
                    return Some(Choice::Vote(true));
                }
                if k.pressed(KeyCode::F4) {
                    return Some(Choice::Vote(false));
                }
            }
        } else if let Some(v) = &client.vote {
            self.pending = None;
            let seconds = v
                .until
                .saturating_duration_since(client.game_now())
                .as_secs_f32()
                .ceil() as usize;
            center(
                c,
                &format!(
                    "{}   ·   {seconds} s",
                    tr("Vote in progress", "Голосование идёт")
                ),
                512.,
                221.,
                22,
                MINT,
            );
            center(c, &fit(c, &v.description, 740., 22), 512., 277., 22, WHITE);
            center(c, &fit(c, &v.reason, 740., 18), 512., 311., 18, MUTED);
            c.draw_rectangle(195., 354., 634., 17., WHITE.with_alpha(0.15));
            let unit = 634. / v.total.max(v.yes + v.no).max(1) as f32;
            c.draw_rectangle(195., 354., unit * v.yes as f32, 17., MINT);
            c.draw_rectangle(
                829. - unit * v.no as f32,
                354.,
                unit * v.no as f32,
                17.,
                Color::from_hex(0xff8679),
            );
            center(
                c,
                &format!(
                    "{}   {}        /        {}   {}",
                    tr("Yes", "За"),
                    v.yes,
                    tr("No", "Против"),
                    v.no
                ),
                512.,
                409.,
                19,
                WHITE,
            );
            if v.choice.is_none() {
                for (yes, x, label, key) in [
                    (true, 268., tr("Yes  F3", "За  F3"), KeyCode::F3),
                    (false, 522., tr("No  F4", "Против  F4"), KeyCode::F4),
                ] {
                    if button(k, c, Rect::new(x, 472., 234., 48.), label, mouse, yes)
                        || k.pressed(key)
                    {
                        return Some(Choice::Vote(yes));
                    }
                }
            } else {
                center(
                    c,
                    tr("Vote submitted", "Голос отправлен"),
                    512.,
                    501.,
                    20,
                    MINT,
                );
            }
            return None;
        }
        if mode_restriction(client, self.mode, locale).is_some() {
            self.pending = None;
        }
        if let Some(proposal) = &self.pending {
            if let Some(choice) = proposal.resolve(client) {
                let name = proposal.label(locale);
                dialog::frame(
                    c,
                    tr("Call this vote?", "Начать голосование?"),
                    BLACK.with_alpha(0.5),
                );
                dialog::line(c, &name, 293., 22, WHITE);
                dialog::line(c, &self.reason, 333., 18, WHITE);
                if matches!(proposal, Proposal::Player(PlayerVote::Kick, _, _)) {
                    center(
                        c,
                        tr(
                            "Server rules may include a temporary ban",
                            "По правилам сервера возможна временная блокировка",
                        ),
                        512.,
                        375.,
                        17,
                        Color::from_hex(0xffbf89),
                    );
                }
                if dialog::action(c, dialog::RIGHT, mouse, tr("Confirm", "Подтвердить"))
                    && k.clicked()
                    || k.enter()
                {
                    return Some(choice);
                }
                if dialog::action(c, dialog::LEFT, mouse, tr("Cancel", "Отмена")) && k.clicked()
                {
                    self.pending = None;
                }
                if client.rcon.authenticated
                    && self.pending.is_some()
                    && button(
                        k,
                        c,
                        Rect::new(322., 406., 380., 29.),
                        tr("RCON: Force vote", "RCON: выполнить без голосования"),
                        mouse,
                        false,
                    )
                {
                    return Some(Choice::Force);
                }
                text(
                    c,
                    &fit(c, &self.error, 746., 17),
                    132.,
                    595.,
                    17,
                    Color::from_hex(0xff8679),
                );
                return None;
            }
            self.pending = None;
            self.error = tr(
                "List changed. Select again",
                "Список изменился. Повторите выбор",
            )
            .into();
            return None;
        }
        let top = if k.game_menu { 65. } else { 91. };
        let admin = client.rcon.authenticated;
        let bottom = if admin { 558. } else { 666. };
        let tab_width = edge * 2. / 3.;
        for (i, (mode, label, key)) in [
            (
                None,
                tr("Change settings", "Изменить настройки"),
                KeyCode::F5,
            ),
            (
                Some(PlayerVote::Kick),
                tr("Kick player", "Исключить игрока"),
                KeyCode::F7,
            ),
            (
                Some(PlayerVote::Spectate),
                tr("Move player to spectators", "Перевести игрока в зрители"),
                KeyCode::F6,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::new(left + tab_width * i as f32, top, tab_width, 24.);
            let hot = rect.contains(mouse);
            if self.mode != mode {
                c.draw_rectangle(
                    rect.x,
                    top,
                    rect.w,
                    24.,
                    WHITE.with_alpha(if hot { 0.4 } else { 0.25 }),
                );
            }
            c.outlined(
                label,
                rect.x + (rect.w - c.width(label, 15)) * 0.5,
                top + 18.,
                15,
                WHITE,
            );
            if (hot && k.clicked() || k.pressed(key)) && mode != self.mode {
                self.mode = mode;
                self.selected_player = None;
                self.filter.clear();
                self.reason.clear();
                self.focus = Field::Search;
                self.select = false;
                self.error.clear();
                self.row = 0;
                self.offset = 0;
            }
        }
        if let Some(reason) = mode_restriction(client, self.mode, locale) {
            center(c, &reason, 512., 357., 21, MUTED);
            return None;
        }
        let search = Rect::new(left + 40., bottom, 278., 24.);
        let reason = Rect::new(right - 353., bottom, 160., 24.);
        let clear = Rect::new(search.x + search.w - 24., bottom, 24., 24.);
        c.outlined("\u{f002}", left + 19., bottom + 17., 13, WHITE);
        let prompt = tr("Reason:", "Причина:");
        c.outlined(
            prompt,
            reason.x - 12. - c.width(prompt, 16),
            bottom + 18.,
            16,
            WHITE,
        );
        let manage = admin && self.mode.is_none();
        if !manage && self.focus.admin() {
            self.focus = Field::Search;
            self.select = false;
        }
        if k.pressed(KeyCode::Tab) {
            self.focus = self.focus.next(manage, k.shift_pressed(KeyCode::Tab));
            self.select = false;
        }
        if k.ctrl_pressed(KeyCode::KeyR) {
            self.focus = Field::Reason;
            self.select = true;
        }
        if k.clicked() && (reason.contains(mouse) || search.contains(mouse)) {
            self.focus = if reason.contains(mouse) {
                Field::Reason
            } else {
                Field::Search
            };
            self.select = false;
        }
        let old = self.filter.clone();
        if clear.contains(mouse) && k.clicked() {
            self.filter.clear();
        }
        let controls = admin::Controls::new(left, right, bottom);
        if manage {
            controls.edit(self, c, k, mouse, locale);
        }
        if self.focus == Field::Reason {
            k.edit(&mut self.reason, Client::VOTE_REASON_MAX, &mut self.select);
        } else if self.focus == Field::Search {
            k.edit(&mut self.filter, 80, &mut self.select);
        }
        if old != self.filter {
            self.selected_player = None;
            self.row = 0;
            self.offset = 0;
        }
        for (r, value, focused, hint) in [
            (
                search,
                &self.filter,
                self.focus == Field::Search,
                tr("Search", "Поиск"),
            ),
            (reason, &self.reason, self.focus == Field::Reason, ""),
        ] {
            c.rounded(
                r,
                4.,
                WHITE.with_alpha(if r.contains(mouse) { 0.6 } else { 0.4 }),
            );
            let (s, color) = if value.is_empty() {
                (hint, WHITE.with_alpha(0.7))
            } else {
                (value.as_str(), WHITE)
            };
            let value_width = r.w - if hint.is_empty() { 9. } else { 33. };
            let display = fit(c, s, value_width, 16);
            c.outlined(&display, r.x + 4., bottom + 18., 16, color);
            if focused && !value.is_empty() {
                c.draw_rectangle(
                    r.x + 5. + c.width(&display, 16),
                    bottom + 3.,
                    1.,
                    18.,
                    WHITE,
                );
            }
        }
        c.rounded(
            clear,
            4.,
            BLACK.with_alpha(if clear.contains(mouse) { 0.27 } else { 0.13 }),
        );
        c.outlined("×", clear.x + 5., bottom + 18., 16, WHITE);
        let list = Rect::new(left + 12., top + 36., edge * 2. - 24., bottom - top - 48.);
        c.rounded(list, 6., BLACK.with_alpha(0.15));
        let row_height = if self.mode.is_some() { 28.8 } else { 22.8 };
        let n = (list.h / row_height) as usize;
        let needle = self.filter.to_lowercase();
        let players = if self.mode.is_some() {
            client.vote_players()
        } else {
            Vec::new()
        };
        let labels: Vec<_> = players
            .iter()
            .map(|(id, name)| format!("{id}     {name}"))
            .collect();
        let source = if self.mode.is_some() {
            &labels
        } else {
            &client.vote_options
        };
        let matches: Vec<_> = source
            .iter()
            .enumerate()
            .filter(|(_, name)| needle.is_empty() || name.to_lowercase().contains(&needle))
            .collect();
        let count = matches.len();
        let movement = delta + page * n as isize;
        if self.mode.is_some() {
            let selected = matches
                .iter()
                .position(|(index, _)| players.get(*index) == self.selected_player.as_ref());
            if selected.is_none() {
                self.selected_player = None;
            }
            self.row = selected.unwrap_or(0);
        }
        let mut select_player = self.navigate(count, n, movement, wheel);
        let scroll = count > n;
        if scroll {
            let rail = Rect::new(right - 30., list.y + 6., 12., list.h - 12.);
            let h = (rail.h * n as f32 / count as f32).max(24.);
            let max = count - n;
            if rail.contains(mouse) && k.left_down() {
                self.offset = (((mouse.y - rail.y - h / 2.) / (rail.h - h)).clamp(0., 1.)
                    * max as f32)
                    .round() as usize;
                if self.mode.is_none() {
                    self.row = self.row.clamp(self.offset, self.offset + n - 1);
                }
            }
            c.rounded(rail, 6., WHITE.with_alpha(0.25));
            c.rounded(
                Rect::new(
                    rail.x,
                    rail.y + (rail.h - h) * self.offset as f32 / max as f32,
                    rail.w,
                    h,
                ),
                6.,
                WHITE.with_alpha(0.7),
            );
        }
        for (j, (index, name)) in matches.iter().skip(self.offset).take(n).enumerate() {
            let row = self.offset + j;
            let y = list.y + j as f32 * row_height;
            let r = Rect::new(
                list.x,
                y,
                list.w - if scroll { 24. } else { 0. },
                row_height,
            );
            if r.contains(mouse) && k.clicked() {
                self.row = row;
                select_player = true;
            }
            let active = self.row == row
                && (self.mode.is_none() || self.selected_player.is_some() || select_player);
            if active || r.contains(mouse) {
                c.rounded(r, 5., WHITE.with_alpha(if active { 0.5 } else { 0.25 }));
            }
            if let Some((id, player)) = players.get(*index)
                && let Some(s) = client.snapshot()
            {
                renderer.player_tee(
                    (s, *id, 1.),
                    vec2(r.x + 14.4, y + 17.),
                    0.45,
                    0.,
                    Default::default(),
                    0,
                );
                c.outlined(
                    &fit(c, player, r.w - 34., 19),
                    r.x + 28.8,
                    y + 21.,
                    19,
                    WHITE,
                );
            } else {
                c.outlined(&fit(c, name, r.w - 8., 15), r.x + 4., y + 17., 15, WHITE);
            }
        }
        let loading = self.mode.is_none() && client.receiving_vote_options;
        if let Some(&(index, name)) = matches.get(self.row) {
            if select_player {
                self.selected_player = players.get(index).cloned();
            }
            let call = Rect::new(right - 168., bottom, 144., 24.);
            let label = tr("Call vote", "Голосование");
            c.rounded(
                call,
                5.,
                WHITE.with_alpha(if call.contains(mouse) { 0.7 } else { 0.5 }),
            );
            c.outlined(
                label,
                call.x + (call.w - c.width(label, 15)) * 0.5,
                bottom + 18.,
                15,
                WHITE,
            );
            let force = admin && controls.force(c, k, mouse, locale);
            if manage && controls.remove(c, k, mouse, locale) {
                return Some(Choice::Remove(name.clone()));
            }
            if (force || call.contains(mouse) && k.clicked() || k.enter() && !self.focus.admin())
                && !name.trim().is_empty()
            {
                if self.mode.is_some() && self.selected_player.is_none() {
                    return None;
                }
                if client.vote.is_some() && !force {
                    self.error = tr("Vote in progress", "Голосование идёт").into();
                    return None;
                }
                self.pending = Some(if let Some(kind) = self.mode {
                    let (id, player) = &players[index];
                    Proposal::Player(kind, *id, player.clone())
                } else {
                    Proposal::Option(name.clone())
                });
                self.error.clear();
                if force {
                    return Some(Choice::Force);
                }
            }
        } else {
            let empty = if self.mode.is_some() {
                tr("No eligible teammates", "Нет подходящих игроков в команде")
            } else if loading {
                tr("Loading options…", "Загрузка вариантов…")
            } else {
                tr("No options", "Нет вариантов")
            };
            center(c, empty, 512., 357., 22, MUTED);
        }
        if manage && controls.add(c, k, mouse, locale, self.focus) {
            return Some(Choice::Add);
        }
        if !self.error.is_empty() {
            text(
                c,
                &fit(c, &self.error, list.w - 30., 15),
                list.x + 10.,
                bottom - 17.,
                15,
                Color::from_hex(0xff8679),
            );
            return None;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_candidates_never_targets_a_player() {
        let mut panel = Panel {
            mode: Some(PlayerVote::Kick),
            ..Default::default()
        };
        assert!(!panel.navigate(40, 19, 0, 6));
        assert_eq!(panel.offset, 6);
        assert!(panel.navigate(40, 19, 1, 0));
        assert_eq!(panel.row, 6);
        panel.selected_player = Some((7, "Runner".into()));
        assert!(!panel.navigate(40, 19, 0, 30));
        assert_eq!((panel.offset, panel.row), (21, 6));
        assert!(panel.navigate(40, 19, 1, 0));
        assert_eq!((panel.offset, panel.row), (7, 7));
    }

    #[test]
    fn force_vote_quotes_arguments_and_uses_player_ids() {
        let option = Proposal::Option("Map \"A\"; B\\".into());
        assert_eq!(
            option.force_command("x\"; y"),
            r#"force_vote option "Map \"A\"; B\\" "x\"; y""#
        );
        let player = |kind| Proposal::Player(kind, 7, "Runner".into());
        assert_eq!(
            player(PlayerVote::Kick).force_command("reason here"),
            "force_vote kick 7 \"reason here\""
        );
        assert_eq!(
            player(PlayerVote::Spectate).force_command(""),
            "set_team 7 -1"
        );
    }

    #[test]
    fn vote_restrictions_cover_enable_disable_and_kick_minimum() {
        use PlayerVote::{Kick, Spectate};
        assert_eq!(
            vote_restriction(false, false, Some(3), None, crate::desktop::Locale::ENGLISH),
            None
        );
        assert_eq!(
            vote_restriction(
                false,
                true,
                Some(3),
                Some(Kick),
                crate::desktop::Locale::ENGLISH
            )
            .as_deref(),
            Some("Vote disabled by the server")
        );
        assert_eq!(
            vote_restriction(
                true,
                false,
                None,
                Some(Spectate),
                crate::desktop::Locale::ENGLISH
            )
            .as_deref(),
            Some("Vote disabled by the server")
        );
        assert_eq!(
            vote_restriction(
                true,
                true,
                Some(3),
                Some(Kick),
                crate::desktop::Locale::ENGLISH
            )
            .as_deref(),
            Some("Minimum number of players 3")
        );
        assert_eq!(
            vote_restriction(
                true,
                true,
                Some(3),
                Some(Spectate),
                crate::desktop::Locale::ENGLISH
            ),
            None
        );
        assert_eq!(
            vote_restriction(
                true,
                true,
                None,
                Some(Kick),
                crate::desktop::Locale::ENGLISH
            ),
            None
        );
        assert_eq!(
            vote_restriction(
                true,
                true,
                Some(4),
                Some(Kick),
                crate::desktop::Locale::RUSSIAN
            )
            .as_deref(),
            Some("Минимум игроков 4")
        );
    }

    #[test]
    #[cfg(target_os = "linux")]
    #[ignore = "requires DDNET_SERVER, maps7, Linux FIFO and loopback UDP"]
    fn voting_restrictions_follow_cl_dummy_on_seven_server() -> Result<()> {
        use PlayerVote::{Kick, Spectate};
        let (server, addr) = crate::test_server::start_with(&[
            "sv_sixup 1",
            "sv_vote_kick 0",
            "sv_vote_spectate 0",
            "sv_vote_kick_min 3",
        ])?;
        let mut a = App::new(
            vec2(1280., 800.),
            Config {
                cache: None,
                https: false,
                ..Config::default()
            },
            None,
            true,
        );
        a.keys.focused = true;
        a.command(&format!("connect tw-0.7+udp://{addr}"))?;
        let view = View::new(Vec2::ZERO, 1., a.keys.size);
        let until = |a: &mut App, label: &str, done: &dyn Fn(&App) -> bool| -> Result<()> {
            let start = Instant::now();
            while !done(a) {
                anyhow::ensure!(
                    start.elapsed() < Duration::from_secs(10),
                    "timeout waiting for {label}"
                );
                a.update_players(view)?;
                std::thread::sleep(Duration::from_millis(3));
            }
            Ok(())
        };
        until(&mut a, "main online", &|a| {
            a.client
                .as_ref()
                .is_some_and(|c| c.state() == State::Online)
        })?;
        a.command("dummy_connect")?;
        until(&mut a, "dummy online", &|a| {
            let main_ready = a
                .client
                .as_ref()
                .is_some_and(|c| c.state() == State::Online && !c.vote_players().is_empty());
            let dummy_ready = a.dummy.as_ref().is_some_and(|d| {
                d.client.state() == State::Online && !d.client.vote_players().is_empty()
            });
            main_ready && dummy_ready
        })?;

        for cmd in ["cl_dummy 0", "cl_dummy 1"] {
            a.command(cmd)?;
            let active = a.active_client();
            assert_eq!(
                mode_restriction(active, None, crate::desktop::Locale::ENGLISH),
                None
            );
            assert_eq!(
                mode_restriction(active, Some(Kick), crate::desktop::Locale::ENGLISH).as_deref(),
                Some("Vote disabled by the server")
            );
            assert_eq!(
                mode_restriction(active, Some(Spectate), crate::desktop::Locale::ENGLISH)
                    .as_deref(),
                Some("Vote disabled by the server")
            );
        }

        std::fs::write(
            server.1.join("test.fifo"),
            "sv_vote_kick 1\nsv_vote_spectate 1\n",
        )?;
        until(&mut a, "votes enabled", &|a| {
            [
                a.client.as_ref().unwrap(),
                &a.dummy.as_ref().unwrap().client,
            ]
            .into_iter()
            .all(|c| c.player_vote_enabled(Kick) && c.player_vote_enabled(Spectate))
        })?;
        for cmd in ["cl_dummy 0", "cl_dummy 1"] {
            a.command(cmd)?;
            let active = a.active_client();
            assert_eq!(
                mode_restriction(active, Some(Kick), crate::desktop::Locale::ENGLISH).as_deref(),
                Some("Minimum number of players 3")
            );
            assert_eq!(
                mode_restriction(active, Some(Spectate), crate::desktop::Locale::ENGLISH),
                None
            );
        }

        std::fs::write(server.1.join("test.fifo"), "sv_vote_kick_min 0\n")?;
        until(&mut a, "kick min cleared", &|a| {
            [
                a.client.as_ref().unwrap(),
                &a.dummy.as_ref().unwrap().client,
            ]
            .into_iter()
            .all(|c| c.server_settings7().is_some_and(|s| s.kick_min == 0))
        })?;
        for cmd in ["cl_dummy 0", "cl_dummy 1"] {
            a.command(cmd)?;
            assert_eq!(
                mode_restriction(
                    a.active_client(),
                    Some(Kick),
                    crate::desktop::Locale::ENGLISH
                ),
                None
            );
        }

        let password = uuid::Uuid::new_v4().simple().to_string();
        std::fs::write(
            server.1.join("test.fifo"),
            format!("sv_rcon_password {password}\nadd_vote \"Test option\" \"sv_vote_kick 0\"\n"),
        )?;
        let proposal = Proposal::Option("Test option".into());
        until(&mut a, "option", &|a| {
            proposal.resolve(a.client.as_ref().unwrap()).is_some()
        })?;
        let main = a.client.as_mut().unwrap();
        assert!(proposal.force(main, "test").is_err());
        main.rcon_auth("", &password)?;
        until(&mut a, "RCON", &|a| {
            a.client.as_ref().unwrap().rcon.authenticated
        })?;
        let main = a.client.as_mut().unwrap();
        assert!(
            Proposal::Player(Kick, 0, "stale identity".into())
                .force(main, "")
                .is_err()
        );
        proposal.force(main, "test")?;
        until(&mut a, "forced setting", &|a| {
            !a.dummy.as_ref().unwrap().client.player_vote_enabled(Kick)
        })?;
        assert!(a.active_client().vote.is_none());
        let panel = Panel {
            description: "Added option".into(),
            command: "sv_vote_kick 1".into(),
            ..Default::default()
        };
        panel.add_option(a.client.as_mut().unwrap())?;
        let added = Proposal::Option(panel.description.clone());
        until(&mut a, "added option", &|a| {
            added.resolve(a.client.as_ref().unwrap()).is_some()
        })?;
        admin::remove_option(a.client.as_mut().unwrap(), &panel.description)?;
        until(&mut a, "removed option", &|a| {
            added.resolve(a.client.as_ref().unwrap()).is_none()
        })?;
        assert!(admin::remove_option(a.client.as_mut().unwrap(), &panel.description).is_err());
        a.command("cl_dummy 0")?;
        let main = a.client.as_mut().unwrap();
        // DDNet 20.4 translates sixup IDs and rejects RCON by player ID.
        let (id, name) = main.vote_players().pop().unwrap();
        Proposal::Player(Spectate, id, name).force(main, "test")?;
        until(&mut a, "sixup ID restriction", &|a| {
            a.active_client()
                .rcon
                .lines
                .iter()
                .any(|s| s.contains("Access for command set_team denied"))
        })?;
        assert_eq!(a.active_client().vote_players().len(), 1);
        a.disconnect();

        let (_legacy, addr) = crate::test_server::start_with(&[
            "sv_vote_kick_bantime 0",
            "sv_vote_kick 1",
            "sv_vote_spectate 1",
            &format!("sv_rcon_password {password}"),
        ])?;
        a.command(&format!("connect {addr}"))?;
        until(&mut a, "legacy main", &|a| {
            a.active_client().state() == State::Online
        })?;
        a.client.as_mut().unwrap().rcon_auth("", &password)?;
        a.command("dummy_connect")?;
        a.command("cl_dummy 0")?;
        until(&mut a, "legacy RCON and target", &|a| {
            a.active_client().rcon.authenticated && !a.active_client().vote_players().is_empty()
        })?;
        let main = a.client.as_mut().unwrap();
        let (id, name) = main.vote_players().pop().unwrap();
        Proposal::Player(Spectate, id, name.clone()).force(main, "test")?;
        until(&mut a, "forced spectator", &|a| {
            a.dummy
                .as_ref()
                .unwrap()
                .client
                .snapshot()
                .is_some_and(|s| s.spectating())
                && a.active_client().vote_players().is_empty()
        })?;
        let kick = Proposal::Player(Kick, id, name);
        assert!(kick.force(a.client.as_mut().unwrap(), "test").is_err());
        a.client
            .as_mut()
            .unwrap()
            .rcon_command(&format!("set_team {id} 0"))?;
        until(&mut a, "target back in play", &|a| {
            kick.resolve(a.active_client()).is_some()
        })?;
        kick.force(a.client.as_mut().unwrap(), "test")?;
        until(&mut a, "forced kick", &|a| a.dummy.is_none())?;
        assert_eq!(a.active_client().state(), State::Online);
        assert!(a.active_client().vote.is_none());
        a.disconnect();
        Ok(())
    }
}
