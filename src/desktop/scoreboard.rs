//! The scoreboard uses its own pointer inside the grabbed window. Clicking
//! never enters the gameplay button queue, including on the dummy socket.
use super::{
    pause::PlayerAction,
    ui::{MINT, MUTED, center, fit},
    *,
};
use rivive::snapshot::{CHARACTER, Snapshot, format_race_time as score_time};
use winit::event::MouseButton;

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
    let teams = !timed && s.round_info().is_some_and(|g| g.teams);
    let mut list: Vec<_> = s
        .objects(PLAYER_INFO)
        .map(|(id, p)| (id, p, s.player_time(id)))
        .collect();
    // DDNet sorts equal scores by case-insensitive name, then client ID.
    list.sort_by_cached_key(|&(id, p, time)| {
        (
            p[2] < 0,
            if teams { p[2] } else { 0 },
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

// Keep the small HUD score ranking independent of the team ordering in Tab.
fn board_rows<'a>(c: &Client, s: &'a Snapshot) -> Vec<(i32, &'a [i32], Option<i64>)> {
    let mut list = rows(s);
    let teams = !s.time_score() && s.round_info().is_some_and(|g| g.teams);
    list.sort_by_key(|&(id, p, _)| {
        let spectator = p[2] < 0;
        (
            spectator,
            if teams { p[2] } else { 0 },
            if spectator {
                0
            } else {
                c.race_team(id).unwrap_or(0)
            },
        )
    });
    list
}

struct Column {
    first: usize,
    left: f32,
    width: f32,
    height: f32,
    spacing: f32,
    tee: f32,
    font: u16,
}

struct Fields {
    score: f32,
    tee: f32,
    name: f32,
    clan: f32,
    clan_width: f32,
    flag: f32,
    flag_width: f32,
    ping: f32,
}

impl Column {
    fn new(left: f32, width: f32, first: usize, count: usize) -> Self {
        // DDNet RenderScoreboard uses a virtual height of 600; ours is 720.
        let (height, spacing, tee, font) = match count {
            0..=8 => (36., 9.6, 0.5, 15),
            9..=12 => (30., 3., 0.45, 15),
            13..=16 => (24., 0., 0.4, 15),
            17..=24 => (16.2, 0., 0.3, 12),
            25..=32 => (12., 0., 0.2, 10),
            33..=48 if width < 420. => (9., 0., 0.125, 8),
            _ => (6., 0., 0.1, 6),
        };
        Self {
            first,
            left,
            width,
            height,
            spacing,
            tee,
            font,
        }
    }

    fn row(&self, index: usize) -> Rect {
        Rect::new(
            self.left,
            152.4 + (index - self.first) as f32 * (self.height + self.spacing),
            self.width,
            self.height,
        )
    }

    fn fields(&self, t: &Canvas, timed: bool) -> Fields {
        let score =
            self.left + 12. + t.width(if timed { "00:00:00" } else { "99999" }, self.font.max(9));
        let tee = score + 12.;
        let name = tee + 72. * self.tee;
        let ping = self.left + self.width - 12.;
        let flag_width = 2. * (self.height - self.spacing - 6. * self.tee);
        let flag_left = ping - 33. - flag_width;
        let middle = (flag_left - name - 6.).max(0.);
        let desired = if self.width < 420. { 108. } else { 180. } - 72. * self.tee;
        let name_width = if desired > middle {
            middle * 0.7
        } else {
            desired
        };
        Fields {
            score,
            tee,
            name,
            clan: name + name_width + 3.,
            clan_width: middle - name_width,
            flag: flag_left + flag_width / 2.,
            flag_width,
            ping,
        }
    }
}

fn team_color(team: i32) -> Color {
    skin::hsl(((team - 1) as f32 * (137.50776 / 360.)).fract(), 1., 0.5).with_alpha(0.5)
}

fn team_limits(c: &Client, s: &Snapshot) -> (i32, i32) {
    let ex = s
        .extended(rivive::snapshot::GAME_INFO_EX)
        .next()
        .map(|(_, data)| data)
        .filter(|data| data.get(1).is_some_and(|v| *v >= 12))
        .unwrap_or_default();
    let max = ex
        .get(4)
        .copied()
        .filter(|n| (1..=128).contains(n))
        .unwrap_or_else(|| {
            c.map
                .as_ref()
                .map_or(128, |map| i32::from(map.team_settings.maximum))
        });
    let super_team = ex
        .get(5)
        .copied()
        .filter(|n| (2..=129).contains(n))
        .unwrap_or(65)
        - 1;
    (max, super_team)
}

#[derive(Clone, Copy)]
struct Layout {
    players: usize,
    red: Option<usize>,
    goals: bool,
}
impl Layout {
    fn new(s: &Snapshot) -> Self {
        let players = s.objects(PLAYER_INFO).filter(|(_, p)| p[2] >= 0).count();
        let round = s.round_info();
        let red = (!s.time_score() && round.is_some_and(|g| g.teams)).then(|| s.team_sizes()[0]);
        Self {
            players,
            red,
            goals: round.is_some_and(|g| {
                g.score_limit > 0 || g.time_limit > 0 || g.round > 0 && g.rounds > 0
            }),
        }
    }
    fn spectator_capacity(self) -> usize {
        if self.goals { 12 } else { 24 }
    }
    fn capacity(self) -> usize {
        match self.players {
            0..=16 => 16,
            17..=24 => 12,
            25..=32 => 16,
            33..=48 => 24,
            49..=64 => 32,
            _ => 43,
        }
    }
    fn columns(self) -> Vec<Column> {
        let mut cols = Vec::with_capacity(3);
        if let Some(red) = self.red {
            for (side, count) in [red, self.players - red].into_iter().enumerate() {
                let left = 62. + 455. * side as f32;
                let first = if side == 0 { 0 } else { red };
                if count <= 64 {
                    cols.push(Column::new(left, 445., first, count));
                } else {
                    for i in 0..2 {
                        cols.push(Column::new(
                            left + 224. * i as f32,
                            221.,
                            first + i * 64,
                            64,
                        ));
                    }
                }
            }
        } else if self.players <= 16 {
            cols.push(Column::new(281., 462., 0, self.players));
        } else {
            let n = if self.players <= 64 { 2 } else { 3 };
            let w = 900. / n as f32;
            for i in 0..n {
                cols.push(Column::new(
                    62. + w * i as f32,
                    w,
                    i * self.capacity(),
                    self.capacity(),
                ));
            }
        }
        cols
    }
    fn pages(self, total: usize) -> usize {
        total
            .saturating_sub(self.players)
            .div_ceil(self.spectator_capacity())
            .max(1)
    }
    fn visible(self, total: usize, page: usize) -> impl Iterator<Item = (usize, Rect)> {
        let cols = self.columns();
        let size = self.spectator_capacity();
        let first = self.players + size * page.min(self.pages(total) - 1);
        (0..self.players)
            .map(move |i| {
                let col = cols.iter().rev().find(|c| c.first <= i).unwrap();
                (i, col.row(i))
            })
            .chain(
                (first..(first + size).min(total))
                    .enumerate()
                    .map(move |(j, i)| {
                        (
                            i,
                            Rect::new(
                                287. + (j % 4) as f32 * 113.,
                                582. + if self.goals { 36. } else { 0. } + (j / 4) as f32 * 16.,
                                113.,
                                16.,
                            ),
                        )
                    }),
            )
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
            let list = board_rows(self.active_client(), s);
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
        let tr = language(a.locale);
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
        let tr = language(a.locale);
        let b = &a.keys.board;
        let active = interactive && b.active;
        let m = b.pos;
        let timed = s.time_score();
        let round = s.round_info();
        let teams = !timed && round.is_some_and(|g| g.teams);
        let carriers = s.flag_carriers();
        let followed = a.controls.observed_id(c, s).or(s.local_id());
        let own_clan = s.local_id().map(|id| s.clan(id)).unwrap_or_default();
        let list = board_rows(c, s);
        let layout = Layout::new(s);
        let pages = layout.pages(list.len());
        let page = a.controls.page.min(pages - 1);
        let wide = teams || layout.players > 16;
        let x = if wide { 62. } else { 281. };
        let w = if wide { 900. } else { 462. };
        if !teams {
            t.rounded(Rect::new(x, 90., w, 462.), 9., BLACK.with_alpha(0.5));
            let title = if s.game_over() {
                tr("Game over", "Игра окончена")
            } else {
                &c.map_name
            };
            let result = if timed {
                s.map_best()
                    .or(c.race.server_best)
                    .map(|ms| score_time(ms, s.race_precision()))
            } else {
                followed
                    .and_then(|id| s.get(PLAYER_INFO, id))
                    .map(|p| p[3].to_string())
            }
            .unwrap_or_default();
            let len = t.width(&result, 24);
            t.outlined(&fit(t, title, w - 36. - len, 24), x + 12., 117., 24, WHITE);
            t.outlined(&result, x + w - 12. - len, 117., 24, WHITE);
        }
        let scores = s.get(7, 0).unwrap_or_default();
        if teams {
            for col in 0..2 {
                let left = 62. + 455. * col as f32;
                let width = 445.;
                let right = left + width;
                let tint = Color::from_hex(if col == 0 { 0xf92b2b } else { 0x2b75f9 });
                let team = team_name(
                    s,
                    col as i32,
                    if col == 0 {
                        tr("Red team", "Красная команда")
                    } else {
                        tr("Blue team", "Синяя команда")
                    },
                );
                t.rounded(Rect::new(left, 90., width, 36.), 9., tint.with_alpha(0.5));
                t.rounded(
                    Rect::new(left, 126., width, 426.),
                    9.,
                    BLACK.with_alpha(0.5),
                );
                let team = fit(t, &team, width - 100., 24);
                let title_x = if col == 0 {
                    left + 14.
                } else {
                    right - 14. - t.width(&team, 24)
                };
                t.outlined(&team, title_x, 117., 24, WHITE);
                if let Some(value) = scores.get(col) {
                    let value = value.to_string();
                    let score_x = if col == 0 {
                        right - 14. - t.width(&value, 24)
                    } else {
                        left + 14.
                    };
                    t.outlined(&value, score_x, 117., 24, WHITE);
                }
            }
        }
        let columns = layout
            .columns()
            .into_iter()
            .map(|col| {
                let fields = col.fields(t, timed);
                (col, fields)
            })
            .collect::<Vec<_>>();
        for (_, fields) in &columns {
            let time = if timed {
                tr("Time", "Время")
            } else {
                tr("Score", "Счёт")
            };
            let ping = tr("Ping", "Пинг");
            let clan = tr("Clan", "Клан");
            for (x, label) in [
                (fields.score - t.width(time, 13), time),
                (fields.name, tr("Name", "Имя")),
                (
                    fields.clan + (fields.clan_width - t.width(clan, 13)) / 2.,
                    clan,
                ),
                (fields.ping - t.width(ping, 13), ping),
            ] {
                t.outlined(label, x, 143., 13, WHITE);
            }
        }
        if teams
            && s.game_over()
            && let &[red, blue, ..] = scores
        {
            let title = if red == blue {
                tr("Draw!", "Ничья!").to_owned()
            } else {
                let team = if red > blue {
                    team_name(s, 0, tr("Red team", "Красная команда"))
                } else {
                    team_name(s, 1, tr("Blue team", "Синяя команда"))
                };
                if a.locale.is_russian() {
                    format!("Победа: {team}!")
                } else {
                    format!("{team} wins!")
                }
            };
            center(t, &fit(t, &title, 885., 36), 512., 76., 36, WHITE);
        }
        let offset = if layout.goals { 36. } else { 0. };
        t.rounded(
            Rect::new(281., 558. + offset, 462., 120. - offset),
            9.,
            BLACK.with_alpha(0.5),
        );
        t.outlined(
            tr("Spectators", "Наблюдатели"),
            289.,
            576. + offset,
            13,
            WHITE,
        );
        let (max_size, super_team) = team_limits(c, s);
        let mut first = 0;
        while first < layout.players {
            let team = c.race_team(list[first].0).unwrap_or_default();
            if team <= 0 {
                first += 1;
                continue;
            }
            let mut end = first + 1;
            while end < layout.players
                && list[end].1[2] == list[first].1[2]
                && c.race_team(list[end].0) == Some(team)
            {
                end += 1;
            }
            let size = end - first;
            for i in first..end {
                let (col, _) = columns
                    .iter()
                    .rev()
                    .find(|(col, _)| col.first <= i)
                    .unwrap();
                let mut row = col.row(i);
                row.h += col.spacing;
                let top = i == first;
                let bottom = i + 1 == end;
                t.rounded_corners(
                    row,
                    if col.height >= 30. { 6. } else { 3. },
                    team_color(team),
                    [top, top, bottom, bottom],
                );
                let below = col.height == 36.;
                if (below && !bottom) || (!below && !top) {
                    continue;
                }
                let font = (col.font * 2 / 3).max(6);
                let number = if team == super_team {
                    tr("Super", "Супер").to_owned()
                } else {
                    team.to_string()
                };
                if below {
                    let mut label = if team == super_team {
                        number
                    } else {
                        format!("{} {number}", tr("Team", "Команда"))
                    };
                    if size > 1 && team != super_team {
                        label.push_str(&format!(" ({size}/{max_size})"));
                    }
                    t.outlined(
                        &label,
                        row.x + (row.w - t.width(&label, font)) / 2. + 6.,
                        row.y + row.h - 1.,
                        font,
                        WHITE,
                    );
                } else {
                    let y = row.y + font as f32;
                    t.outlined(&number, row.x, y, font, WHITE);
                    if size > 1 && team != super_team {
                        t.outlined(
                            &format!("({size}/{max_size})"),
                            row.x,
                            y + font as f32,
                            font,
                            WHITE,
                        );
                    }
                }
            }
            first = end;
        }
        let popup = b.popup.as_ref().filter(|p| active && p.valid(a, s));
        let mut hint = None;
        for (i, rect) in layout.visible(list.len(), page) {
            let (id, p, time) = list[i];
            let hot = active && rect.contains(m) && !popup.is_some_and(|p| p.rect.contains(m));
            let selected = popup.is_some_and(|p| p.id == id);
            if hot || selected || followed == Some(id) {
                t.rounded(
                    rect,
                    4.,
                    WHITE.with_alpha(if hot || selected { 0.32 } else { 0.25 }),
                );
            }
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
            if p[2] < 0 {
                t.outlined(&fit(t, &name, 110., 13), rect.x, rect.y + 13., 13, color);
                continue;
            }
            let (col, fields) = columns
                .iter()
                .rev()
                .find(|(col, _)| col.first <= i)
                .unwrap();
            let tee = col.tee * 1.2;
            let pos = vec2(
                (fields.tee + fields.name) / 2.,
                rect.y + rect.h / 2. - tee * 3.,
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
            }
            if friend {
                label.push_str("♥ ");
            }
            if a.hud.cl_show_ids != 0 {
                label.push_str(&format!("{id}  "));
            }
            label.push_str(&name);
            if let Some(team) = carriers.and_then(|ids| ids.iter().position(|&pid| pid == id)) {
                self.flag_icon(
                    team,
                    vec2(fields.tee, rect.y + rect.h / 2.),
                    rect.h.min(24.),
                );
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
            let font = col.font;
            let y = rect.y + rect.h / 2. + font as f32 * 0.35;
            let value = if timed {
                time.map(|ms| score_time(ms, s.race_precision()))
            } else {
                Some(p[3].to_string())
            };
            if let Some(value) = value {
                let end = fields.score - rect.x;
                let value = fit(t, &value, end, font);
                t.outlined(&value, rect.x + end - t.width(&value, font), y, font, color);
            }
            let start = fields.name;
            let clan = fit(t, &clan, fields.clan_width, font);
            let ready = !eliminated && game.is_some_and(|g| g.is_ready(id));
            let mark = if ready { t.width("✓", font) } else { 0. };
            let label = fit(t, &label, fields.clan - 3. - start - mark, font);
            t.outlined(&label, start, y, font, name_color);
            if ready {
                t.outlined(
                    "✓",
                    start + t.width(&label, font),
                    y,
                    font,
                    Color::from_hex(0x1aff1a),
                );
            }
            t.outlined(
                &clan,
                fields.clan + (fields.clan_width - t.width(&clan, font)) / 2.,
                y,
                font,
                clan_color,
            );
            self.flags.draw_alpha(
                t,
                s.country(id).unwrap_or(-1),
                vec2(fields.flag, rect.y + rect.h / 2.),
                fields.flag_width,
                0.5,
            );
            let ping = p[4].clamp(0, 999).to_string();
            t.outlined(
                &ping,
                fields.ping - t.width(&ping, font),
                y,
                font,
                a.hud.board_ping(p[4]),
            );
            if hot {
                hint = Some(format!("ID {id}   {name}   {}", s.skin_label(id)));
            }
        }
        if let Some(g) = round {
            let goals = [
                (g.score_limit > 0)
                    .then(|| format!("{}: {}", tr("Score limit", "Лимит очков"), g.score_limit)),
                (g.time_limit > 0).then(|| {
                    format!(
                        "{}: {} {}",
                        tr("Time limit", "Лимит времени"),
                        g.time_limit,
                        tr("min", "мин")
                    )
                }),
                (g.round > 0 && g.rounds > 0)
                    .then(|| format!("{} {}/{}", tr("Round", "Раунд"), g.round, g.rounds)),
            ];
            if layout.goals {
                t.rounded(Rect::new(281., 558., 462., 30.), 9., BLACK.with_alpha(0.5));
                for (i, value) in goals.iter().enumerate() {
                    let Some(value) = value else { continue };
                    let value = fit(t, value, 146., 12);
                    let width = t.width(&value, 12);
                    let x = [289., 512. - width / 2., 735. - width][i];
                    t.outlined(&value, x, 577., 12, WHITE);
                }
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
        if interactive {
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
    fn full_race_server_shows_three_columns_without_player_pages() {
        let layout = Layout {
            players: 128,
            red: None,
            goals: false,
        };
        assert_eq!(layout.pages(128), 1);
        for (i, r) in layout.visible(128, 0) {
            assert_eq!(r.x, 62. + 300. * (i / 43) as f32);
            assert!(r.y + r.h <= 552.);
        }
    }
    #[test]
    fn team_columns_keep_independent_rows_and_reserve_goals() {
        for red in 0..=32 {
            for blue in 0..=32 {
                let players = red + blue;
                let layout = Layout {
                    players,
                    red: Some(red),
                    goals: true,
                };
                assert_eq!(layout.pages(players + 13), 2);
                for (i, r) in layout.visible(players + 13, 0) {
                    if i < players {
                        assert_eq!(r.x, if i < red { 62. } else { 517. });
                        assert!(r.y + r.h <= 552.);
                        if i == 0 || i == red {
                            assert_eq!(r.y, 152.4);
                        }
                    } else {
                        assert!(r.y >= 618. && r.y + r.h <= 678.);
                    }
                }
                let (i, r) = layout.visible(players + 13, 1).last().unwrap();
                assert_eq!((i, r.y), (players + 12, 618.));
            }
        }
    }
    #[test]
    fn race_rows_stay_inside_panels_when_paging_spectators() {
        for players in 0..=128 {
            let layout = Layout {
                players,
                red: None,
                goals: false,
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
        let map = rivive::map::Document::new(30, 16)?.playtest()?;
        let (_server, addr) = crate::test_server::start_map(
            &[
                "sv_max_clients_per_ip 4",
                "sv_team 1",
                "sv_max_team_size 12",
            ],
            Some(("Board", &map)),
        )?;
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
        a.client.as_mut().unwrap().say("/team 7", false)?;
        let start = Instant::now();
        let local = a.active_client().snapshot().unwrap().local_id().unwrap();
        while a.active_client().race_team(local) != Some(7) {
            anyhow::ensure!(start.elapsed() < Duration::from_secs(5), "missing team 7");
            a.update_players(view)?;
            a.keys.finish();
            std::thread::sleep(Duration::from_millis(3));
        }
        a.keys.press(KeyCode::Tab, false, None);
        a.keys.press(KeyCode::AltLeft, false, None);
        a.scoreboard_input();
        a.update_players(view)?;
        a.keys.finish();
        a.keys.release_key(KeyCode::AltLeft);
        assert!(a.controls.input.scoreboard && a.keys.board.active);
        let s = a.active_client().snapshot().unwrap();
        let list = board_rows(a.active_client(), s);
        assert_eq!(team_limits(a.active_client(), s).0, 12);
        assert_eq!(list[1].0, local);
        assert_eq!(rows(s)[0].0, local);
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
        let rect = Layout::new(s).visible(list.len(), 0).nth(i).unwrap().1;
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
