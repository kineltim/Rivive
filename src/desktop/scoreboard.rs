//! The scoreboard uses its own pointer inside the grabbed window. Clicking
//! never enters the gameplay button queue, including on the dummy socket.
use super::{
    pause::PlayerAction,
    ui::{MINT, MUTED, center, fit, text},
    *,
};
use rivive::snapshot::{CHARACTER, Snapshot, format_race_time as score_time};
use winit::event::MouseButton;

const ROWS: usize = 16;
const OPS: [PlayerAction; 3] = [
    PlayerAction::Friend,
    PlayerAction::MuteChat,
    PlayerAction::MuteEmotes,
];

pub(super) fn automatic(app: &App, c: &Client, s: &Snapshot) -> bool {
    c.playback().is_none()
        && (s.game_over()
            || (app.hud.cl_scoreboard_on_death != 0
                && !s.spectating()
                && s.spectator_view().is_none()
                && s.local_id()
                    .is_some_and(|id| s.get(CHARACTER, id).is_none())
                && !s.get(6, 0).is_some_and(|g| g[1] & 4 != 0)))
}
fn team_name(s: &Snapshot, team: i32, fallback: &str) -> String {
    let mut members = s.objects(PLAYER_INFO).filter(|(_, p)| p[2] == team);
    if let Some((id, _)) = members.next() {
        let clan = s.clan(id);
        if !clan.is_empty()
            && members
                .next()
                .is_some_and(|(other, _)| s.clan(other) == clan)
            && members.all(|(other, _)| s.clan(other) == clan)
        {
            return clan;
        }
    }
    fallback.to_owned()
}
pub(super) fn rows(s: &Snapshot) -> Vec<(i32, &[i32], Option<i64>)> {
    let timed = s.time_score();
    let mut list: Vec<_> = s
        .objects(PLAYER_INFO)
        .map(|(id, p)| (id, p, s.player_time(id)))
        .collect();
    // DDNet sorts equal scores by case-insensitive name, then client ID.
    list.sort_by_cached_key(|&(id, p, time)| {
        (
            p[2] < 0,
            s.match7().is_some_and(|m| m.eliminated(id)),
            if timed {
                time.unwrap_or(i64::MAX)
            } else {
                -i64::from(p[3])
            },
            s.name(id).to_ascii_lowercase(),
            id,
        )
    });
    list
}
#[derive(Clone, Copy)]
struct Layout {
    players: usize,
    race: bool,
}
impl Layout {
    fn new(s: &Snapshot) -> Self {
        let players = s.objects(PLAYER_INFO).filter(|(_, p)| p[2] >= 0).count();
        Self {
            players,
            race: s.time_score() && players <= 64,
        }
    }
    fn capacity(self) -> usize {
        if !self.race {
            return ROWS;
        }
        match self.players {
            0..=16 => 16,
            17..=24 => 12,
            25..=32 => 16,
            33..=48 => 24,
            _ => 32,
        }
    }
    fn row(self, i: usize) -> Rect {
        if !self.race {
            return Rect::new(115., 144. + i as f32 * 27., 794., 26.);
        }
        if i >= self.players {
            let j = i - self.players;
            return Rect::new(
                287. + (j % 4) as f32 * 113.,
                582. + (j / 4) as f32 * 16.,
                113.,
                16.,
            );
        }
        let n = self.capacity();
        let (x, w) = if self.players <= 16 {
            (281., 462.)
        } else {
            (62. + 450. * (i / n) as f32, 450.)
        };
        let (height, step) = match self.players.min(n) {
            0..=8 => (36., 45.6),
            9..=12 => (30., 33.),
            13..=16 => (24., 24.),
            17..=24 => (16.2, 16.2),
            _ => (12., 12.),
        };
        Rect::new(x, 152.4 + step * (i % n) as f32, w, height)
    }
    fn pages(self, total: usize) -> usize {
        if self.race {
            total.saturating_sub(self.players).div_ceil(24).max(1)
        } else {
            total.div_ceil(ROWS).max(1)
        }
    }
    fn visible(self, total: usize, page: usize) -> impl Iterator<Item = (usize, Rect)> {
        let (fixed, size) = if self.race {
            (self.players, 24)
        } else {
            (0, ROWS)
        };
        let first = fixed + size * page.min(self.pages(total) - 1);
        (0..fixed)
            .chain(first..(first + size).min(total))
            .enumerate()
            .map(move |(slot, index)| (index, self.row(slot)))
    }
}
struct Popup {
    id: i32,
    name: String,
    clan: String,
    own: bool,
    spectator: bool,
    rect: Rect,
}
impl Popup {
    fn new(a: &App, s: &Snapshot, id: i32, m: Vec2) -> Self {
        let own = a.owns(id);
        let spectator = s.get(PLAYER_INFO, id).is_some_and(|p| p[2] < 0);
        let height = 1.2
            * match (own, spectator) {
                (true, true) => 30.,
                (false, true) => 60.,
                (true, false) => 58.5,
                (false, false) => 87.5,
            };
        let width = 132.;
        let x = if m.x + width > 1018. {
            m.x - width
        } else {
            m.x
        };
        let y = if m.y + height > 714. {
            m.y - height
        } else {
            m.y
        };
        Self {
            id,
            name: s.name(id),
            clan: s.clan(id),
            own,
            spectator,
            rect: Rect::new(x, y, width, height),
        }
    }
    fn valid(&self, a: &App, s: &Snapshot) -> bool {
        s.get(PLAYER_INFO, self.id)
            .is_some_and(|p| (p[2] < 0) == self.spectator)
            && self.name == s.name(self.id)
            && self.clan == s.clan(self.id)
            && self.own == a.owns(self.id)
    }
    fn action(&self, i: usize) -> Rect {
        Rect::new(
            self.rect.x + 12. + i as f32 * 39.,
            self.rect.y + 31.2,
            30.,
            30.,
        )
    }
    fn follow(&self) -> Rect {
        Rect::new(
            self.rect.x + 12.,
            self.rect.y + if self.own { 31.2 } else { 66. },
            108.,
            21.,
        )
    }
    fn can_follow(&self, s: &Snapshot) -> bool {
        s.get(PLAYER_INFO, self.id).is_some_and(|p| p[2] >= 0)
            && (s.local_id() != Some(self.id) || s.spectator_view().is_none())
    }
}

pub(super) struct Cursor {
    pub active: bool,
    pos: Vec2,
    pub click: Option<MouseButton>,
    pub scroll: isize,
    pub toggle: bool,
    popup: Option<Popup>,
}
impl Default for Cursor {
    fn default() -> Self {
        Self {
            active: false,
            pos: vec2(512., 360.),
            click: None,
            scroll: 0,
            toggle: false,
            popup: None,
        }
    }
}
impl Cursor {
    pub fn close(&mut self) {
        self.active = false;
        self.popup = None;
        self.finish();
    }
    pub fn finish(&mut self) {
        self.click = None;
        self.scroll = 0;
        self.toggle = false;
    }
    pub fn move_by(&mut self, v: Vec2) {
        if v.is_finite() {
            self.pos = (self.pos + v).clamp(Vec2::ZERO, vec2(1023., 719.));
        }
    }
}
impl App {
    fn owns(&self, id: i32) -> bool {
        self.client
            .iter()
            .chain(self.dummy.iter().map(|d| &d.client))
            .any(|c| c.snapshot().and_then(Snapshot::local_id) == Some(id))
    }
    pub(super) fn scoreboard_input(&mut self) {
        if self.keys.board.active && self.keys.take_escape() {
            self.keys.board.close();
            return;
        }
        if !self.keys.focused
            || self.keys.released
            || self.keys.overlay_open()
            || self.controls.chat.is_some()
            || self.controls.picker.is_some()
            || self.keys.held(Action::Statboard)
            || self.client.is_none()
            || self.active_client().playback().is_some()
            || self.active_client().state() != State::Online
            || !(self.keys.held(Action::Scoreboard)
                || self
                    .active_client()
                    .snapshot()
                    .is_some_and(|s| automatic(self, self.active_client(), s)))
        {
            self.keys.board.close();
            return;
        }
        if self.keys.board.toggle || self.keys.hit(Action::ScoreCursor) {
            if self.keys.board.active {
                self.keys.board.close();
                return;
            }
            self.keys.board.active = true;
        }
        if !self.keys.board.active {
            return;
        }
        if self.keys.pointer_fallback() {
            let scale = (self.keys.size / vec2(1024., 720.)).min_element();
            self.keys.board.pos =
                (self.keys.cursor - self.keys.size * 0.5) / scale + vec2(512., 360.);
        }
        if self.keys.board.scroll != 0 {
            self.controls.page = self
                .controls
                .page
                .saturating_add_signed(-self.keys.board.scroll);
        }
        if self.keys.board.scroll != 0
            || self.keys.pressed(KeyCode::PageUp)
            || self.keys.pressed(KeyCode::PageDown)
        {
            self.keys.board.popup = None;
            return;
        }
        let Some(s) = self.active_client().snapshot() else {
            self.keys.board.close();
            return;
        };
        let m = self.keys.board.pos;
        let click = self.keys.board.click;
        if let Some(p) = self.keys.board.popup.as_ref() {
            if !p.valid(self, s) {
                self.keys.board.popup = None;
                return;
            }
            if click.is_none() {
                return;
            }
            if p.rect.contains(m) {
                if click != Some(MouseButton::Left) {
                    return;
                }
                let id = p.id;
                let result = if p.follow().contains(m) && p.can_follow(s) {
                    self.follow_from_board(id)
                } else if !p.own
                    && let Some((_, op)) = OPS
                        .iter()
                        .enumerate()
                        .find(|(i, _)| p.action(*i).contains(m))
                    && self.player_button(id, &p.name, &p.clan, *op).1
                {
                    self.player_action(id, *op)
                } else {
                    return;
                };
                if let Err(e) = result {
                    self.notice = Some((e.to_string(), Instant::now()));
                }
                return;
            }
        }
        if click.is_some() {
            let list = rows(s);
            let layout = Layout::new(s);
            self.keys.board.popup = layout
                .visible(list.len(), self.controls.page)
                .find(|(_, rect)| rect.contains(m))
                .map(|(index, _)| Popup::new(self, s, list[index].0, m));
        }
    }
    fn follow_from_board(&mut self, id: i32) -> Result<()> {
        let c = match &mut self.dummy {
            Some(d) if d.active => &mut d.client,
            _ => self.client.as_mut().context("Not connected")?,
        };
        let s = c.snapshot().context("Missing snapshot")?;
        if s.spectating() || s.spectator_view().is_some() {
            let watching = s.spectator_view().is_some_and(|v| v.0 == id);
            let pause = !s.spectating();
            self.controls
                .spectate(c, Action::Spectate, Some(if watching { -1 } else { id }))?;
            if watching && pause {
                c.say("/spec", false)?;
            }
        } else {
            // Send a single chat packet. A player name is never a console command.
            let name = s.name(id);
            if s.local_id() == Some(id) {
                c.say("/spec", false)?;
            } else {
                c.say(&format!("/spec {name}"), false)?;
            }
        }
        Ok(())
    }
}

impl Renderer {
    fn recording_notification(&self, a: &App) {
        let Some(client) = a.client.as_ref() else {
            return;
        };
        let tr = language(a.ru);
        let names = [
            tr("Manual", "Вруч."),
            tr("Race", "Забег"),
            tr("Auto", "Авто"),
            tr("Replay", "Запись"),
        ];
        let mut label = String::new();
        for (name, seconds) in names.into_iter().zip(client.recording_lengths()) {
            if let Some(seconds) = seconds {
                label.push_str(name);
                label.push(' ');
                if seconds >= 3600 {
                    label.push_str(&format!("{:02}:", seconds / 3600));
                }
                label.push_str(&format!("{:02}:{:02}  ", seconds / 60 % 60, seconds % 60));
            }
        }
        if label.is_empty() {
            return;
        }
        let c = &self.canvas;
        let width = (720. * c.size.x / c.size.y).max(1024.);
        let x = 512. + width / 14. + 12.;
        let label = fit(c, &label, 512. + width * 0.5 - x - 36., 12);
        c.rounded(
            Rect::new(x, -6., c.width(&label, 12) + 36., 36.),
            6.,
            BLACK.with_alpha(0.4),
        );
        c.draw_circle(x + 18., 15., 6., Color::from_hex(0xff0000));
        c.outlined(&label, x + 30., 20., 12, WHITE);
    }
    pub(super) fn scoreboard(&self, a: &App, c: &Client, s: &Snapshot, interactive: bool) {
        let t = &self.canvas;
        t.menu_layout(Vec2::ZERO);
        let tr = language(a.ru);
        let b = &a.keys.board;
        let active = interactive && b.active;
        let m = b.pos;
        let timed = s.time_score();
        let round = s.round_info();
        let teams = !timed && round.is_some_and(|g| g.teams);
        let carriers = s.flag_carriers();
        let followed = a.controls.observed_id(c, s).or(s.local_id());
        let own_clan = s.local_id().map(|id| s.clan(id)).unwrap_or_default();
        let list = rows(s);
        let layout = Layout::new(s);
        let pages = layout.pages(list.len());
        let page = a.controls.page.min(pages - 1);
        let title = if let Some(info) = &c.server_info {
            format!(
                "{}     ·     {}     ·     {}",
                info.game_type, info.map, info.name
            )
        } else {
            c.map_name.clone()
        };
        if layout.race {
            let wide = layout.players > 16;
            let x = if wide { 62. } else { 281. };
            let w = if wide { 900. } else { 462. };
            t.rounded(Rect::new(x, 90., w, 462.), 9., BLACK.with_alpha(0.5));
            t.outlined(&fit(t, &c.map_name, w - 30., 24), x + 15., 117., 24, WHITE);
            for col in 0..=usize::from(wide) {
                let b = layout.row(col * layout.capacity());
                let left = x + col as f32 * 450.;
                let right = left + if wide { 450. } else { 462. };
                let time = tr("Time", "Время");
                let ping = tr("Ping", "Пинг");
                let clan = tr("Clan", "Клан");
                let name_x = left + 91. + b.h;
                for (x, label) in [
                    (left + 78. - t.width(time, 13), time),
                    (name_x, tr("Name", "Имя")),
                    (right - 142. - t.width(clan, 13) / 2., clan),
                    (right - 14. - t.width(ping, 13), ping),
                ] {
                    t.outlined(label, x, 143., 13, WHITE);
                }
            }
            t.rounded(Rect::new(281., 558., 462., 120.), 9., BLACK.with_alpha(0.5));
            t.outlined(tr("Spectators", "Наблюдатели"), 289., 576., 13, WHITE);
        } else {
            t.rounded(Rect::new(104., 58., 816., 40.), 9., BLACK.with_alpha(0.7));
            if teams && let Some(&[red, blue, ..]) = s.get(7, 0) {
                let red_name = team_name(s, 0, tr("Red", "Красные"));
                let blue_name = team_name(s, 1, tr("Blue", "Синие"));
                let [nr, nb] = s.team_sizes();
                let result = if s.game_over() {
                    match red.cmp(&blue) {
                        std::cmp::Ordering::Equal => tr("Draw!", "Ничья!").to_owned(),
                        order => {
                            let winner = if order.is_gt() { &red_name } else { &blue_name };
                            if a.ru {
                                format!("Победа — {winner}!")
                            } else {
                                format!("{winner} wins!")
                            }
                        }
                    }
                } else {
                    title
                };
                center(
                    t,
                    &fit(t, &format!("{red_name} ({nr})"), 190., 17),
                    214.,
                    84.,
                    17,
                    PINK,
                );
                center(t, &red.to_string(), 348., 85., 20, PINK);
                center(t, &fit(t, &result, 236., 17), 512., 84., 17, WHITE);
                center(t, &blue.to_string(), 676., 85., 20, SKYBLUE);
                center(
                    t,
                    &fit(t, &format!("{blue_name} ({nb})"), 190., 17),
                    810.,
                    84.,
                    17,
                    SKYBLUE,
                );
            } else {
                let label = if s.game_over() {
                    tr("Game over", "Игра окончена")
                } else {
                    &title
                };
                center(t, &fit(t, label, 776., 18), 512., 85., 18, WHITE);
            }
            t.rounded(
                Rect::new(104., 101., 816., 520.),
                12.,
                BLACK.with_alpha(0.67),
            );
            text(
                t,
                &format!("{}  ({})", tr("Players", "Игроки"), list.len()),
                127.,
                130.,
                18,
                WHITE,
            );
            text(t, tr("Clan", "Клан"), 421., 130., 17, WHITE);
            for (x, label) in [
                (640., tr("Team", "Команда")),
                (
                    750.,
                    if timed {
                        tr("Time", "Время")
                    } else {
                        tr("Score", "Счёт")
                    },
                ),
                (873., tr("Ping", "Пинг")),
            ] {
                center(t, label, x, 130., 17, WHITE);
            }
        }
        let popup = b.popup.as_ref().filter(|p| active && p.valid(a, s));
        let mut hint = None;
        for (i, rect) in layout.visible(list.len(), page) {
            let (id, p, time) = list[i];
            let hot = active && rect.contains(m) && !popup.is_some_and(|p| p.rect.contains(m));
            let selected = popup.is_some_and(|p| p.id == id);
            if hot || selected || followed == Some(id) || !layout.race && i % 2 == 0 {
                t.rounded(
                    rect,
                    4.,
                    WHITE.with_alpha(if hot || selected {
                        0.32
                    } else if followed == Some(id) {
                        0.22
                    } else {
                        0.047
                    }),
                );
            }
            let y = rect.y + rect.h / 2. + 6.;
            let name = s.name(id);
            let clan = s.clan(id);
            let friend = a.browser.friends.contains(&name, &clan);
            let game = s.match7();
            let eliminated = game.is_some_and(|m| m.eliminated(id));
            let color = if eliminated {
                MUTED
            } else if friend {
                MINT
            } else if p[2] < 0 {
                MUTED
            } else {
                WHITE
            };
            if layout.race && p[2] < 0 {
                t.outlined(&fit(t, &name, 110., 13), rect.x, rect.y + 13., 13, color);
                continue;
            }
            let tee = if layout.race {
                rect.h.min(30.) / 48.
            } else {
                0.59
            };
            let pos = vec2(
                if layout.race {
                    rect.x + 91. + rect.h / 2.
                } else {
                    136.
                },
                y - if layout.race { 2. } else { 6. },
            );
            self.player_tee(
                (s, id, 1.),
                pos,
                tee,
                if active { (m - pos).to_angle() } else { 0. },
                Default::default(),
                0,
            );
            let mut label = String::new();
            if eliminated {
                label.push_str(tr("[Out] ", "[Выбыл] "));
            } else if p[2] >= 0
                && let Some(m) = game
                && matches!(
                    m.phase,
                    rivive::snapshot::Phase7::Warmup | rivive::snapshot::Phase7::Paused
                )
                && m.remaining_ticks.is_none()
            {
                label.push_str(if m.is_ready(id) {
                    tr("[Ready] ", "[Готов] ")
                } else {
                    tr("[Wait] ", "[Ждёт] ")
                });
            }
            if friend {
                label.push_str("♥ ");
            }
            if a.hud.cl_show_ids != 0 {
                label.push_str(&format!("{id}  "));
            }
            label.push_str(&name);
            let mut start = 159.;
            if let Some(team) = carriers.and_then(|ids| ids.iter().position(|&pid| pid == id)) {
                self.flag_icon(team, vec2(166., y - 6.), 24.);
                start += 19.;
            }
            let flags7 = s.appearance7(id).map_or(0, |(_, flags)| flags);
            let authenticated = flags7 & 1 != 0
                || s.extended_get(rivive::snapshot::DDNET_PLAYER, id)
                    .and_then(|v| v.get(1))
                    .is_some_and(|&rank| (1..=3).contains(&rank));
            let name_color = if authenticated {
                settings::color(a.options.cl_authed_player_color)
            } else {
                color
            };
            let clan_color = if !own_clan.is_empty() && own_clan == clan {
                settings::color(a.options.cl_same_clan_color)
            } else {
                color
            };
            if layout.race {
                let font = if rect.h < 14. {
                    10
                } else if rect.h < 20. {
                    12
                } else {
                    15
                };
                let y = rect.y + rect.h / 2. + font as f32 * 0.35;
                let right = rect.x + rect.w;
                if let Some(ms) = time {
                    let value = fit(t, &score_time(ms, s.race_precision()), 86., font);
                    t.outlined(&value, rect.x + 84. - t.width(&value, font), y, font, color);
                }
                let start = rect.x + 91. + rect.h;
                let clan = fit(t, &clan, 88., font);
                t.outlined(
                    &fit(t, &label, right - 190. - start, font),
                    start,
                    y,
                    font,
                    name_color,
                );
                t.outlined(
                    &clan,
                    right - 142. - t.width(&clan, font) / 2.,
                    y,
                    font,
                    clan_color,
                );
                self.flags.draw(
                    t,
                    s.country(id).unwrap_or(-1),
                    vec2(right - 69., rect.y + rect.h / 2.),
                    (rect.h * 1.35).min(46.),
                );
                let ping = p[4].clamp(0, 999).to_string();
                t.outlined(
                    &ping,
                    right - 14. - t.width(&ping, font),
                    y,
                    font,
                    a.hud.board_ping(p[4]),
                );
                if hot {
                    hint = Some(format!("ID {id}   {name}   {}", s.skin_label(id)));
                }
                continue;
            }
            text(
                t,
                &fit(t, &label, 413. - start, 17),
                start,
                y,
                17,
                name_color,
            );
            text(t, &fit(t, &clan, 126., 16), 421., y, 16, clan_color);
            self.flags
                .draw(t, s.country(id).unwrap_or(-1), vec2(576., y - 6.), 45.);
            let team = if p[2] < 0 {
                tr("Spec", "Зрит.").to_string()
            } else if teams {
                if p[2] == 0 {
                    tr("Red", "Красные")
                } else {
                    tr("Blue", "Синие")
                }
                .to_string()
            } else {
                c.race_team(id).unwrap_or_default().to_string()
            };
            let team_color = match (teams, p[2]) {
                (true, 0) => PINK,
                (true, 1) => SKYBLUE,
                _ => color,
            };
            center(t, &fit(t, &team, 74., 16), 640., y, 16, team_color);
            let score = if p[2] < 0 {
                "—".into()
            } else if timed {
                time.map_or_else(|| "—".into(), |v| score_time(v, s.race_precision()))
            } else {
                p[3].to_string()
            };
            center(t, &fit(t, &score, 139., 16), 750., y, 16, color);
            let ping = a.hud.board_ping(p[4]);
            center(t, &p[4].clamp(0, 999).to_string(), 873., y, 16, ping);
            if hot {
                let mut info = format!("ID {id}     ·     {name}     ·     {}", s.skin_label(id));
                for (bit, label) in [
                    (1, tr("Admin", "Админ")),
                    (8, tr("Ready", "Готов")),
                    (16, tr("Dead", "Выбыл")),
                    (32, tr("Watching", "Наблюдает")),
                    (64, tr("Bot", "Бот")),
                ] {
                    if flags7 & bit != 0 {
                        info.push_str("  ·  ");
                        info.push_str(label);
                    }
                }
                hint = Some(info);
            }
        }
        if timed && !layout.race {
            let fmt = |ms: Option<i64>| {
                ms.map_or_else(|| "—".to_string(), |ms| score_time(ms, s.race_precision()))
            };
            let msg = format!(
                "{}  {}        {}  {}",
                tr("Server best", "Рекорд сервера"),
                fmt(s.map_best().or(c.race.server_best)),
                tr("Personal best", "Личный рекорд"),
                fmt(s
                    .local_id()
                    .and_then(|id| s.player_time(id))
                    .or(c.race.personal_best))
            );
            text(t, &fit(t, &msg, 601., 16), 129., 603., 16, WHITE);
        } else if !layout.race
            && let Some(g) = round
        {
            let mut goals = Vec::new();
            if g.score_limit > 0 {
                goals.push(format!(
                    "{} {}",
                    tr("Score limit", "Лимит очков"),
                    g.score_limit
                ));
            }
            if g.time_limit > 0 {
                goals.push(format!(
                    "{} {} {}",
                    tr("Time limit", "Лимит времени"),
                    g.time_limit,
                    tr("min", "мин")
                ));
            }
            if g.round > 0 && g.rounds > 0 {
                goals.push(format!("{} {}/{}", tr("Round", "Раунд"), g.round, g.rounds));
            }
            if !goals.is_empty() {
                text(
                    t,
                    &fit(t, &goals.join("     ·     "), 600., 16),
                    129.,
                    603.,
                    16,
                    WHITE,
                );
            }
        }
        if pages > 1 {
            center(
                t,
                &format!("PgUp / PgDn   {} / {pages}", page + 1),
                817.,
                603.,
                14,
                MUTED,
            );
        }
        self.recording_notification(a);
        if interactive && (c.playback().is_none() || layout.race) {
            if let Some(p) = popup {
                let r = p.rect;
                t.rounded(r, 3.6, Color([0.5, 0.5, 0.5, 0.75]));
                t.rounded(
                    Rect::new(r.x + 1.2, r.y + 1.2, r.w - 2.4, r.h - 2.4),
                    3.6,
                    BLACK.with_alpha(0.75),
                );
                t.outlined(&fit(t, &p.name, 108., 15), r.x + 12., r.y + 24., 15, WHITE);
                if !p.own {
                    for (i, op) in OPS.into_iter().enumerate() {
                        let (checked, enabled, msg) = a.player_button(p.id, &p.name, &p.clan, op);
                        let rect = p.action(i);
                        let over = rect.contains(m);
                        if over {
                            hint = Some(msg.to_string());
                        }
                        t.rounded(
                            rect,
                            5.,
                            if checked && i == 0 {
                                Color([0.95, 0.3, 0.3, if over { 1. } else { 0.85 }])
                            } else {
                                WHITE.with_alpha(if over {
                                    0.75
                                } else if checked {
                                    0.25
                                } else {
                                    0.5
                                })
                            },
                        );
                        let glyph = match op {
                            PlayerAction::Friend if checked && over => "\u{f7a9}",
                            PlayerAction::Friend => "\u{f004}",
                            PlayerAction::MuteChat => "\u{f05e}",
                            PlayerAction::MuteEmotes if checked => "\u{f4b3}",
                            PlayerAction::MuteEmotes => "\u{f075}",
                        };
                        t.outlined(
                            glyph,
                            rect.x + (rect.w - t.width(glyph, 20)) / 2.,
                            rect.y + 22.,
                            20,
                            WHITE.with_alpha(if enabled { 1. } else { 0.42 }),
                        );
                    }
                }
                if !p.spectator {
                    let rect = p.follow();
                    let watching = s.spectator_view().is_some_and(|v| v.0 == p.id);
                    let can = p.can_follow(s);
                    let label = tr("Spectate", "Наблюдать");
                    t.rounded(
                        rect,
                        6.,
                        WHITE.with_alpha(if can && rect.contains(m) {
                            0.75
                        } else if watching {
                            0.25
                        } else {
                            0.5
                        }),
                    );
                    center(
                        t,
                        label,
                        rect.x + 54.,
                        rect.y + 16.,
                        15,
                        WHITE.with_alpha(if can { 1. } else { 0.42 }),
                    );
                }
            }
            if active {
                if let Some(msg) = hint {
                    let width = t.width(&msg, 14) + 16.;
                    let x = (m.x + 18.).min(1020. - width);
                    let y = (m.y + 24.).min(690.);
                    t.rounded(Rect::new(x, y, width, 24.), 4., BLACK.with_alpha(0.8));
                    t.outlined(&msg, x + 8., y + 17., 14, WHITE);
                }
            } else {
                let msg = tr("Show cursor", "Показать курсор");
                let key = a.key(Action::ScoreCursor).to_ascii_lowercase();
                let extra = t.width(&key, 13) + 15.;
                let width = (t.width(msg, 13) + 22. + extra).min(800.);
                t.rounded(
                    Rect::new(512. - width / 2., 684., width, 25.),
                    7.,
                    BLACK.with_alpha(0.5),
                );
                center(
                    t,
                    &fit(t, msg, width - 20. - extra, 13),
                    512. - extra / 2.,
                    702.,
                    13,
                    WHITE,
                );
                let x = 512. + width / 2. - extra - 6.;
                t.rounded(
                    Rect::new(x, 688., extra - 5., 17.),
                    3.,
                    WHITE.with_alpha(0.25),
                );
                t.outlined(&key, x + 5., 702., 13, WHITE);
            }
            if active && !a.keys.pointer_fallback() {
                t.sprite(
                    &self.gui_cursor,
                    Rect::new(0., 0., 64., 64.),
                    m + Vec2::splat(13.),
                    Vec2::splat(28.),
                    0.,
                    false,
                    WHITE,
                );
            }
        }
        t.screen_layout();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn race_rows_stay_inside_panels_when_paging_spectators() {
        for players in 0..=64 {
            let layout = Layout {
                players,
                race: true,
            };
            let total = players + 25;
            assert_eq!(layout.pages(total), 2);
            for (index, r) in layout.visible(total, 0) {
                assert!(r.y + r.h <= if index < players { 552. } else { 678. });
            }
            let last = layout.visible(total, 1).collect::<Vec<_>>();
            assert_eq!(last.len(), players + 1);
            assert_eq!(last[players].0, total - 1);
            assert_eq!(last[players].1.y, 582.);
        }
    }

    #[test]
    fn race_precision_from_server() {
        for (precision, value) in ["01:01", "01:01.0", "01:01.05", "01:01.059"]
            .iter()
            .enumerate()
        {
            assert_eq!(score_time(61059, precision), *value);
        }
    }
    #[test]
    #[ignore = "requires original DDNet-Server and loopback UDP"]
    fn scoreboard_actions_on_original_server() -> Result<()> {
        let (_server, addr) = crate::test_server::start_with(&["sv_max_clients_per_ip 4"])?;
        let mut a = App::new(
            vec2(1024., 720.),
            Config {
                cache: None,
                visuals: true,
                name: "Blue".into(),
                ..Config::default()
            },
            None,
            false,
        );
        a.keys.focused = true;
        a.command(&format!("connect {addr}"))?;
        let mut guest = Client::connect(
            addr,
            Config {
                cache: None,
                name: "Ice Runner".into(),
                clan: "Glacier".into(),
                ..Config::default()
            },
        )?;
        let view = View::new(Vec2::ZERO, 1., a.keys.size);
        let mut until =
            |a: &mut App, label: &str, done: &dyn Fn(&Snapshot) -> bool| -> Result<()> {
                let start = Instant::now();
                while !a.active_client().snapshot().is_some_and(done) {
                    anyhow::ensure!(
                        start.elapsed() < Duration::from_secs(8),
                        "timeout waiting for {label}"
                    );
                    guest.update(&Input::default())?;
                    a.scoreboard_input();
                    a.update_players(view)?;
                    a.keys.finish();
                    std::thread::sleep(Duration::from_millis(3));
                }
                Ok(())
            };
        until(&mut a, "both players", &|s| {
            s.objects(PLAYER_INFO).count() == 2 && s.objects(CHARACTER).count() == 2
        })?;
        a.keys.press(KeyCode::Tab, false, None);
        a.keys.press(KeyCode::AltLeft, false, None);
        a.scoreboard_input();
        a.update_players(view)?;
        a.keys.finish();
        a.keys.release_key(KeyCode::AltLeft);
        assert!(a.controls.input.scoreboard && a.keys.board.active);
        let s = a.active_client().snapshot().unwrap();
        let list = rows(s);
        let i = list
            .iter()
            .position(|(id, _, _)| s.name(*id) == "Ice Runner")
            .unwrap();
        let id = list[i].0;
        let click = |a: &mut App, r: Rect, button: MouseButton| {
            a.keys.board.pos = vec2(r.x + 15., r.y + 10.);
            a.keys.board.click = Some(button);
            a.scoreboard_input();
            a.keys.finish();
        };
        let rect = Layout::new(s).row(i);
        click(&mut a, rect, MouseButton::Right);
        let p = a.keys.board.popup.as_ref().unwrap();
        let buttons = [p.action(0), p.action(1), p.action(2), p.follow()];
        for rect in buttons {
            click(&mut a, rect, MouseButton::Left);
        }
        assert!(a.browser.friends.contains("Ice Runner", "Glacier"));
        assert_eq!(a.active_client().chat.slot_mutes(id), (true, true));
        until(&mut a, "follow named player", &|s| {
            s.spectator_view().is_some_and(|v| v.0 == id)
        })?;
        a.keys.press(KeyCode::Escape, false, None);
        a.scoreboard_input();
        a.pause_input();
        assert!(!a.keys.game_menu && !a.keys.board.active && a.keys.held(Action::Scoreboard));
        a.keys.finish();
        a.keys.release_key(KeyCode::Tab);
        a.update_players(view)?;
        assert!(!a.controls.input.scoreboard);
        Ok(())
    }
}
