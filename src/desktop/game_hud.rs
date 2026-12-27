//! GameInfoEx version 7 lets the server choose the classic and DDRace displays.
use super::{
    draw::{game_rect, weapon},
    ui::{MINT, MUTED, center, fit, text},
    *,
};
use rivive::snapshot::{CHARACTER, DDNET_CHARACTER, GAME_INFO_EX, Phase7, Snapshot};

const HEALTH: i32 = 1 << 4;
const AMMO: i32 = 1 << 5;
const DDRACE: i32 = 1 << 6;
fn flags(s: &Snapshot) -> i32 {
    s.extended(GAME_INFO_EX)
        .find_map(|(_, v)| match v {
            [_, version, flags, ..] if *version >= 7 => Some(*flags),
            _ => None,
        })
        .unwrap_or(HEALTH | AMMO)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TeamScore {
    points: i32,
    carrier: Option<i32>,
}

fn team_scores(game: &[i32], data: &[i32]) -> Option<[TeamScore; 2]> {
    let mode = *game.first()?;
    if mode & 1 == 0 {
        return None;
    }
    let &[red, blue, red_carrier, blue_carrier, ..] = data else {
        return None;
    };
    let carrier = |id| (mode & 2 != 0 && (0..128).contains(&id)).then_some(id);
    Some([
        TeamScore {
            points: red,
            carrier: carrier(red_carrier),
        },
        TeamScore {
            points: blue,
            carrier: carrier(blue_carrier),
        },
    ])
}
// Required flags, atlas column and row. The weapon must also be owned
// before its teleport or interaction icon is relevant.
const ABILITIES: &[(i32, i32, i32)] = &[
    (1 << 4, 8, 0),
    (1 << 3, 10, 0),
    (1 << 1, 12, 0),
    ((1 << 11) | (1 << 15), 6, 4),
    ((1 << 12) | (1 << 17), 4, 4),
    ((1 << 13) | (1 << 18), 8, 4),
];
const RESTRICTIONS: &[(i32, i32, i32)] = &[
    (1, 4, 0),
    (1 << 2, 6, 0),
    (1 << 10, 4, 2),
    (1 << 6, 6, 2),
    ((1 << 8) | (1 << 11) | (1 << 15), 14, 2),
    ((1 << 7) | (1 << 16), 8, 2),
    ((1 << 8) | (1 << 17), 10, 2),
    ((1 << 9) | (1 << 18), 12, 2),
];
const MODES: &[(i32, i32, i32)] = &[
    (1 << 23, 10, 6),
    (1 << 22, 4, 6),
    (1 << 24, 12, 6),
    (1 << 20, 12, 4),
];

impl Renderer {
    pub(super) fn vote_hud(&self, app: &App, client: &Client, s: &Snapshot) {
        let Some(vote) = &client.vote else { return };
        if vote.choice.is_some()
            && app.hud.cl_show_votes_after_voting == 0
            && !app.controls.input.scoreboard
            && !scoreboard::automatic(app, client, s)
        {
            return;
        }
        let tr = language(app.ru);
        let c = &self.canvas;
        let zoom = app.keys.camera.cl_hud_scale;
        let u = c.hud_unit(zoom) * c.hud_scale(zoom);
        let font = (6. * u).round().max(1.) as u16;
        c.rounded(
            Rect::new(-3. * u, 60. * u, 123. * u, 38. * u),
            3. * u,
            BLACK.with_alpha(0.4),
        );
        let now = client.game_now();
        let secs = vote.until.saturating_duration_since(now).as_secs();
        let timer = if app.ru {
            format!("осталось {secs} сек")
        } else {
            format!("{secs}s left")
        };
        let time_x = 117. * u - c.width(&timer, font);
        c.outlined(&timer, time_x, 68. * u, font, WHITE);
        c.outlined(
            &fit(c, &vote.description, time_x - 13. * u, font),
            3. * u,
            68. * u,
            font,
            WHITE,
        );
        let reason = format!("{} {}", tr("Reason:", "Причина:"), vote.reason);
        c.outlined(
            &fit(c, &reason, 114. * u, font),
            3. * u,
            77. * u,
            font,
            WHITE,
        );
        let elapsed = now.saturating_duration_since(vote.opened).as_secs_f32();
        let duration = vote
            .until
            .saturating_duration_since(vote.opened)
            .as_secs_f32();
        let progress = (elapsed / duration.max(1.)).min(1.);
        let center = vec2(time_x - 5. * u, 66. * u);
        let point = |i: f32| Vec2::from_angle(std::f32::consts::TAU * (i / 64. - 0.25)) * 3. * u;
        for i in 0..64 {
            let a = point(i as f32);
            let b = point((i + 1) as f32);
            let tint = WHITE.with_alpha(if (i as f32) < progress * 64. { 1. } else { 0.5 });
            c.draw_triangle(center + a, center + b, center + a * 0.75, tint);
            c.draw_triangle(center + b, center + b * 0.75, center + a * 0.75, tint);
        }
        let yes = Color([0.2, 0.9, 0.2, 0.85]);
        let no = Color([0.9, 0.2, 0.2, 0.85]);
        let bar = Rect::new(3. * u, 81. * u, 114. * u, 4. * u);
        c.rounded(bar, 2. * u, Color([0.8, 0.8, 0.8, 0.5]));
        c.draw_rectangle(59. * u, bar.y, 2. * u, bar.h, Color([0.4, 0.4, 0.4, 0.5]));
        if vote.total > 0 {
            let width = |n: usize| bar.w * n.min(vote.total) as f32 / vote.total as f32;
            c.rounded(Rect::new(bar.x, bar.y, width(vote.yes), bar.h), 2. * u, yes);
            c.rounded(
                Rect::new(bar.x + bar.w - width(vote.no), bar.y, width(vote.no), bar.h),
                2. * u,
                no,
            );
        }
        let left = format!(
            "{} - {}",
            app.key(Action::Yes).to_lowercase(),
            tr("Vote yes", "За")
        );
        let right = format!(
            "{} - {}",
            tr("Vote no", "Против"),
            app.key(Action::No).to_lowercase()
        );
        let left = fit(c, &left, 55. * u, font);
        let right = fit(c, &right, 55. * u, font);
        c.outlined(
            &left,
            3. * u,
            93. * u,
            font,
            if vote.choice == Some(true) {
                yes
            } else {
                WHITE
            },
        );
        c.outlined(
            &right,
            117. * u - c.width(&right, font),
            93. * u,
            font,
            if vote.choice == Some(false) {
                Color([0.95, 0.25, 0.25, 0.85])
            } else {
                WHITE
            },
        );
    }
    pub(super) fn round_status(
        &self,
        app: &App,
        c: &Client,
        s: &Snapshot,
        size: Vec2,
        equipment_bottom: f32,
    ) -> f32 {
        let canvas = &self.canvas;
        let tr = language(app.ru);
        let blink = if c.playback().is_some() {
            s.tick.rem_euclid(50) >= 25
        } else {
            canvas.start.elapsed().as_millis() % 1000 >= 500
        };
        let middle = |msg: &str, y, font, color| {
            canvas.outlined(
                msg,
                (size.x - canvas.width(msg, font)) * 0.5,
                y,
                font,
                color,
            );
        };
        let mut left = equipment_bottom;
        let mut y = (size.y * 0.18).max(88.);
        if c.connection_problems() {
            middle(
                tr("Connection problems…", "Проблемы со связью…"),
                y,
                29,
                WHITE,
            );
            y += 37.;
        }
        let Some(info) = s.round_info() else {
            return left;
        };
        if info.sudden_death {
            middle(
                tr("Sudden Death", "До решающего очка"),
                if app.keys.game_menu { y } else { 29. },
                23,
                WHITE,
            );
            if app.keys.game_menu {
                y += 30.;
            }
        } else if !app.keys.game_menu
            && app.hud.cl_showhud_timer != 0
            && let Some(ms) = info.clock_ms
        {
            // DDNet subtracts whole elapsed seconds from the limit.
            let seconds = if info.countdown {
                (ms + 999) / 1000
            } else {
                ms / 1000
            };
            let clock = if seconds >= 86400 {
                format!(
                    "{}d {:02}:{:02}:{:02}",
                    seconds / 86400,
                    seconds / 3600 % 24,
                    seconds / 60 % 60,
                    seconds % 60
                )
            } else {
                draw::race_time(seconds * 1000, false)
            };
            let color = if info.countdown && seconds <= 60 {
                Color([
                    1.,
                    0.25,
                    0.25,
                    if seconds <= 10 && blink { 0.5 } else { 1. },
                ])
            } else {
                WHITE
            };
            let unit = canvas.hud_unit(app.keys.camera.cl_hud_scale);
            middle(&clock, 10. * unit, (10. * unit).round() as u16, color);
        }
        let phase = s.match7().map(|m| m.phase);
        let label = match phase {
            Some(Phase7::Starting) => Some(tr("Starting in", "До начала")),
            Some(Phase7::RoundOver) => Some(tr("Round over", "Раунд завершён")),
            Some(Phase7::Warmup) => Some(tr("Warmup", "Разминка")),
            _ if info.paused => Some(tr("Game paused", "Игра приостановлена")),
            None if info.warmup_ticks > 0 && !info.over => Some(tr("Warmup", "Разминка")),
            _ => None,
        };
        if let Some(label) = label {
            middle(label, y, 29, WHITE);
            let ticks = s
                .match7()
                .map_or(info.warmup_ticks, |m| m.remaining_ticks.unwrap_or(0));
            if ticks > 0 {
                let seconds = ticks / 50;
                let value = if phase == Some(Phase7::Starting) {
                    ((i64::from(ticks) + 49) / 50).to_string()
                } else if seconds < 5 {
                    format!("{seconds}.{}", ticks / 5 % 10)
                } else {
                    seconds.to_string()
                };
                middle(&value, y + 34., 28, WHITE);
            } else if let Some(game) = s.match7()
                && matches!(game.phase, Phase7::Warmup | Phase7::Paused)
                && game.players != [0, 0]
            {
                let total = game.players[0] + game.players[1];
                middle(
                    &format!("{}  {}/{total}", tr("Ready", "Готовы"), game.ready),
                    y + 30.,
                    20,
                    MINT,
                );
            }
        }
        if info.teams && !info.over && app.hud.cl_warning_teambalance != 0 {
            let [red, blue] = s.team_sizes();
            if red.abs_diff(blue) >= 2 {
                left = (left + 20.).max(71.);
                let color = if blink { 0xffff80 } else { 0xb3b333 };
                canvas.outlined(
                    tr("Please balance teams!", "Выровняйте команды!"),
                    10.,
                    left,
                    15,
                    Color::from_hex(color),
                );
            }
        }
        left
    }

    fn hud_icon(&self, x: i32, y: i32, p: Vec2, size: f32) {
        self.canvas.sprite(
            &self.hud_sheet,
            game_rect(x, y, 2, 2),
            p,
            Vec2::splat(size),
            0.,
            false,
            WHITE,
        );
    }
    pub(super) fn equipment(&self, app: &App, c: &Client, s: &Snapshot, id: i32) -> f32 {
        let Some(ch) = s.get(CHARACTER, id) else {
            return 0.;
        };
        let canvas = &self.canvas;
        let mode = flags(s);
        let percent = app.keys.camera.cl_hud_scale;
        let scale = canvas.hud_scale(percent);
        let unit = canvas.hud_unit(percent);
        let mut y = 10. * unit + app.touch_margin(false, false) / scale;
        if app.hud.cl_showhud_healthammo != 0 {
            if mode & HEALTH != 0 {
                for (row, n) in [ch[16], ch[17]].into_iter().enumerate() {
                    for i in 0..10 {
                        let x = if i < n { 21 } else { 23 };
                        canvas.sprite(
                            &self.game,
                            game_rect(x, row as i32 * 2, 2, 2),
                            vec2((10. + 12. * i as f32) * unit, y),
                            Vec2::splat(10. * unit),
                            0.,
                            false,
                            WHITE,
                        );
                    }
                    y += 12. * unit;
                }
            }
            if mode & AMMO != 0
                && let Some(ammo) = match ch[19] {
                    1 => Some(game_rect(6, 4, 2, 2)),
                    2 => Some(game_rect(10, 6, 2, 2)),
                    3 => Some(game_rect(10, 8, 2, 2)),
                    4 => Some(game_rect(10, 12, 2, 2)),
                    _ => None,
                }
            {
                for i in 0..ch[18].clamp(0, 10) {
                    canvas.sprite(
                        &self.game,
                        ammo,
                        vec2((10. + 12. * i as f32) * unit, y),
                        Vec2::splat(10. * unit),
                        0.,
                        false,
                        WHITE,
                    );
                }
                y += 12. * unit;
            }
        }
        let Some(ext) = s
            .extended_get(DDNET_CHARACTER, id)
            .filter(|_| mode & DDRACE != 0 && app.hud.cl_showhud_ddrace != 0)
        else {
            return y - 10.;
        };
        let Some(&state) = ext.first() else {
            return y - 10.;
        };
        y += 7. * unit;
        let (active, owned) = s
            .local_id()
            .filter(|&local| id == local)
            .and_then(|_| c.predicted_weapons())
            .unwrap_or((ch[19], ((state >> 14) & 63) as u8));
        let mut x = 17. * unit;
        let mut first = true;
        for kind in 0..6 {
            if owned & (1 << kind) == 0 {
                continue;
            }
            let src = weapon(kind);
            if first {
                x += [-3., -4., -1., -1., -2., -4.][kind as usize] * unit;
                first = false;
            }
            let tint = if active == kind {
                WHITE
            } else {
                WHITE.with_alpha(0.4)
            };
            let width = if kind == 0 { 17. } else { 16. } * unit;
            canvas.sprite(
                &self.game,
                src,
                vec2(x, y),
                vec2(width, width * src.h / src.w),
                -std::f32::consts::FRAC_PI_4,
                false,
                tint,
            );
            x += if kind == 0 { 16. } else { 12. } * unit;
        }
        if state & (1 << 19) != 0
            && let Some(&start) = ext.get(6)
            && start >= 0
        {
            let time = (750 - i64::from(s.tick) + i64::from(start)).clamp(0, 750);
            if time > 0 {
                let height = 32. * time as f32 / 750.;
                canvas.rounded(Rect::new(x, y - 17., 10., 34.), 5., BLACK.with_alpha(0.65));
                canvas.rounded(Rect::new(x + 2., y + 16. - height, 6., height), 3., WHITE);
            }
        }
        y += 18. * unit;
        if app.hud.cl_showhud_jumps_indicator != 0
            && let Some((available, total)) = c.jump_counts(id)
            && total > 0
        {
            for i in 0..total.min(10) {
                self.hud_icon(
                    if i < available { 0 } else { 2 },
                    0,
                    vec2((11. + 12. * f32::from(i)) * unit, y),
                    12. * unit,
                );
            }
            y += 12. * unit;
        }
        // DDNet keeps abilities, restrictions and team/freeze states on
        // separate lines. Empty categories consume no space.
        for (row, group) in [ABILITIES, RESTRICTIONS, MODES].into_iter().enumerate() {
            x = 11. * unit;
            for &(required, u, v) in group {
                if state & required == required {
                    self.hud_icon(u, v, vec2(x, y), 12. * unit);
                    x += 12. * unit;
                }
            }
            if row == 2 && ext.get(1) == Some(&-1) {
                self.hud_icon(10, 4, vec2(x, y), 12. * unit);
                x += 12. * unit;
            }
            if x > 11. * unit {
                y += 12. * unit;
            }
        }
        y - 10.
    }

    pub(super) fn flag_icon(&self, team: usize, pos: Vec2, height: f32) {
        self.canvas.sprite(
            &self.game,
            game_rect(if team == 0 { 16 } else { 12 }, 8, 4, 8),
            pos,
            vec2(height * 0.5, height),
            0.,
            false,
            WHITE,
        );
    }

    pub(super) fn match_scores(&self, app: &App, s: &Snapshot, w: f32, bottom: f32) -> f32 {
        let Some(game) = s.get(6, 0) else {
            return bottom;
        };
        if s.game_over() || app.controls.input.scoreboard && !s.time_score() {
            return bottom;
        }
        let canvas = &self.canvas;
        if s.time_score() && game[0] & 1 == 0 {
            let unit = canvas.hud_unit(app.keys.camera.cl_hud_scale);
            let font = |n: f32| (n * unit).round().max(1.) as u16;
            let local = s.local_id();
            let mut rows = scoreboard::rows(s);
            rows.retain(|(_, info, _)| info[2] >= 0);
            let second = rows
                .iter()
                .position(|&(id, _, _)| Some(id) == local)
                .unwrap_or(1)
                .max(1);
            let scores = [0, second].map(|rank| {
                rows.get(rank)
                    .map(|&(id, _, _)| (rank, id, s.race_hud_time(id)))
            });
            let width = scores
                .iter()
                .flatten()
                .map(|(_, _, value)| canvas.width(value, font(14.)))
                .fold(canvas.width("10", font(14.)), f32::max);
            let left = w - width - 38. * unit;
            let y = (canvas.size.y / canvas.hud_scale(app.keys.camera.cl_hud_scale) - 71. * unit)
                .min(bottom - 56. * unit);
            for (i, score) in scores.into_iter().enumerate() {
                let top = y + i as f32 * 28. * unit;
                let bg = if score.as_ref().is_some_and(|&(_, id, _)| Some(id) == local) {
                    WHITE
                } else {
                    BLACK
                };
                let rank = score.as_ref().map_or(i, |v| v.0);
                canvas.rounded(
                    Rect::new(left, top, w - left + 5. * unit, 18. * unit),
                    5. * unit,
                    bg.with_alpha(0.25),
                );
                canvas.outlined(
                    &format!("{}.", rank + 1),
                    left + 3. * unit,
                    top + 13. * unit,
                    font(10.),
                    WHITE,
                );
                let Some((_, id, value)) = score else {
                    continue;
                };
                self.player_tee(
                    (s, id, 1.),
                    vec2(left + 26. * unit, top + 9. * unit),
                    0.28 * unit,
                    0.,
                    Default::default(),
                    0,
                );
                canvas.outlined(
                    &value,
                    w - 3. * unit - canvas.width(&value, font(14.)),
                    top + 14. * unit,
                    font(14.),
                    WHITE,
                );
                let name = s.name(id);
                canvas.outlined(
                    &name,
                    left.min(w - unit - canvas.width(&name, font(8.))),
                    top + 25. * unit,
                    font(8.),
                    WHITE,
                );
            }
            return y - 3. * unit;
        }
        if flags(s) & DDRACE != 0 {
            return bottom;
        }
        let tr = language(app.ru);
        let x = w - 224.;
        let y = bottom - 66.;
        let line = |row: usize, name: &str, score: i32, color: Color, player: Option<i32>| {
            let y = y + row as f32 * 34.;
            canvas.rounded(Rect::new(x, y, 234., 32.), 8., BLACK.with_alpha(0.55));
            let pos = vec2(x + 20., y + 16.);
            if game[0] & 1 != 0 {
                canvas.rounded(Rect::new(x, y, 234., 32.), 8., color.with_alpha(0.15));
            }
            if let Some(id) = player {
                self.player_tee((s, id, 1.), pos, 0.58, 0., Default::default(), 0);
            } else if game[0] & 2 != 0 && app.active_client().flag_visible(row) {
                self.flag_icon(row, pos, 30.);
            }
            let offset = if player.is_some() || game[0] & 2 != 0 {
                39.
            } else {
                12.
            };
            text(
                canvas,
                &fit(canvas, name, 156. - offset, 16),
                x + offset,
                y + 22.,
                16,
                color,
            );
            center(canvas, &score.to_string(), x + 189., y + 22., 17, WHITE);
        };
        if game[0] & 1 != 0 {
            let Some(scores) = s.get(7, 0).and_then(|data| team_scores(game, data)) else {
                return bottom;
            };
            for (i, (score, team, color)) in [
                (scores[0], tr("Red", "Красные"), PINK),
                (scores[1], tr("Blue", "Синие"), SKYBLUE),
            ]
            .into_iter()
            .enumerate()
            {
                let name = score.carrier.map(|id| s.name(id));
                line(
                    i,
                    name.as_deref().unwrap_or(team),
                    score.points,
                    color,
                    score.carrier,
                );
            }
        } else {
            let mut rows: Vec<_> = s
                .objects(PLAYER_INFO)
                .filter(|(_, p)| p[2] >= 0)
                .map(|(id, p)| (id, p[3]))
                .collect();
            rows.sort_by_key(|&(id, points)| (std::cmp::Reverse(points), id));
            let local = s.local_id();
            let show_second = rows
                .iter()
                .position(|&(id, _)| Some(id) == local)
                .unwrap_or(1)
                .max(1);
            for (i, n) in [0, show_second].into_iter().enumerate() {
                if let Some(&(id, score)) = rows.get(n) {
                    line(
                        i,
                        &format!("{}. {}", n + 1, s.name(id)),
                        score,
                        if Some(id) == local { MINT } else { MUTED },
                        Some(id),
                    );
                }
            }
        }
        if let Some(game) = s
            .match7()
            .filter(|m| m.survival && m.phase == Phase7::Playing)
        {
            let [red, blue] = game.alive;
            let out = s.local_id().is_some_and(|id| game.eliminated(id));
            let label = if out {
                tr("Out · Alive", "Выбыл · Живы")
            } else {
                tr("Alive", "В игре")
            };
            let counts = if s.round_info().is_some_and(|r| r.teams) {
                format!("{red}  :  {blue}")
            } else {
                (red + blue).to_string()
            };
            canvas.rounded(Rect::new(x, y - 29., 234., 27.), 7., BLACK.with_alpha(0.55));
            text(
                canvas,
                label,
                x + 12.,
                y - 10.,
                16,
                if out { MUTED } else { WHITE },
            );
            center(canvas, &counts, x + 165., y - 10., 16, MINT);
            return y - 35.;
        }
        y - 6.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctf_hud_scores_and_flag_carriers_follow_game_flags() {
        let rows = team_scores(&[3], &[12, 8, 41, 72]).unwrap();
        assert_eq!(
            rows,
            [
                TeamScore {
                    points: 12,
                    carrier: Some(41)
                },
                TeamScore {
                    points: 8,
                    carrier: Some(72)
                },
            ]
        );

        let rows = team_scores(&[1], &[0, -2, 41, 72]).unwrap();
        assert_eq!(rows[0].points, 0);
        assert_eq!(rows[1].points, -2);
        assert_eq!([rows[0].carrier, rows[1].carrier], [None, None]);

        let rows = team_scores(&[3], &[1, 2, -1, 128]).unwrap();
        assert_eq!([rows[0].carrier, rows[1].carrier], [None, None]);
        assert_eq!(team_scores(&[0], &[1, 2, 3, 4]), None);
        assert_eq!(team_scores(&[1], &[1, 2, 3]), None);
        assert_eq!(team_scores(&[], &[1, 2, 3, 4]), None);
    }
}
