use super::*;
use std::cmp::Ordering;

#[derive(Clone, Copy)]
pub(super) struct SpeedTrend {
    owner: Option<(i32, bool)>,
    tick: i32,
    previous: [u32; 2],
    change: [Ordering; 2],
}

impl Default for SpeedTrend {
    fn default() -> Self {
        Self {
            owner: None,
            tick: 0,
            previous: [0; 2],
            change: [Ordering::Equal; 2],
        }
    }
}

impl SpeedTrend {
    fn update(&mut self, owner: (i32, bool), tick: i32, velocity: [i32; 2]) {
        let next = velocity.map(i32::unsigned_abs);
        if self.owner != Some(owner) || tick < self.tick || tick.saturating_sub(self.tick) > 5 {
            self.change = [Ordering::Equal; 2];
        } else if tick != self.tick {
            for (i, &value) in next.iter().enumerate() {
                if value < 2 {
                    self.change[i] = Ordering::Equal;
                } else if value != self.previous[i] {
                    self.change[i] = value.cmp(&self.previous[i]);
                }
            }
        }
        self.previous = next;
        self.owner = Some(owner);
        self.tick = tick;
    }
}

fn camera_label(app: &App, s: &Snapshot) -> String {
    let tr = language(app.ru);
    if app.controls.spec_lock {
        return tr("Camera locked", "Камера закреплена").into();
    }
    let multi = &app.controls.multi;
    if multi.count() > 0 {
        return format!(
            "{}  {}/{}",
            tr("Multi-View", "Общая камера"),
            multi.visible_count(),
            multi.count()
        );
    }
    let name = |id| {
        if app.hud.cl_show_ids != 0 {
            format!("{id}: {}", s.name(id))
        } else {
            s.name(id)
        }
    };
    if let Some(flag) = s.spectator_flag() {
        let label = spectator::flag_label(flag, app.ru);
        return match s.flag_carriers().map(|ids| ids[flag.team()]) {
            Some(id @ 0..=127) => format!("{label}  {}", name(id)),
            _ => label.into(),
        };
    }
    match s.spectator_view() {
        Some((id, _)) if id >= 0 => format!("{} {}", tr("Following", "Наблюдение за"), name(id)),
        _ => tr("Free-View", "Свободный обзор").into(),
    }
}

impl Renderer {
    fn spectator_bar(&self, app: &App, s: &Snapshot, w: f32, bottom: f32, u: f32) {
        let c = &self.canvas;
        let x = w - 180. * u;
        let y = bottom - 15. * u;
        let radius = 5. * u;
        let bg = BLACK.with_alpha(0.4);
        let h = if app.touch_margin(true, true) > 0. {
            15.
        } else {
            20.
        };
        c.rounded(Rect::new(x, y, 185. * u, h * u), radius, bg);
        let mut end = w - 4. * u;
        if app.keys.camera.cl_spec_auto_sync != 0
            && s.camera_info().is_some()
            && s.spectator_view().is_some_and(|(id, _)| id >= 0)
            && app.controls.multi.count() == 0
            && !app.controls.spec_lock
        {
            let enabled = !app.controls.manual_zoom;
            let label = language(app.ru)("AUTO", "АВТО");
            let font = (6. * u).round() as u16;
            let width = c.width(label, font) + 15. * u;
            let left = end - width;
            c.rounded(
                Rect::new(left, y + 3. * u, width, 10. * u),
                2.5 * u,
                WHITE.with_alpha(if enabled { 0.5 } else { 0.1 }),
            );
            let tint = WHITE.with_alpha(if enabled { 1. } else { 0.65 });
            c.outlined("\u{f030}", left + 3. * u, y + 10. * u, font, tint);
            c.outlined(label, left + 12. * u, y + 10. * u, font, tint);
            end = left - 3. * u;
        }
        let font = (8. * u).round() as u16;
        c.outlined(
            &fit(c, &camera_label(app, s), end - x - 6. * u, font),
            x + 6. * u,
            y + 10.2 * u,
            font,
            WHITE,
        );
    }

    pub(super) fn lower_hud(
        &self,
        app: &App,
        c: &Client,
        s: &Snapshot,
        now: Instant,
        size: Vec2,
    ) -> f32 {
        let opt = &app.hud;
        let canvas = &self.canvas;
        let tr = language(app.ru);
        let zoom = app.keys.camera.cl_hud_scale;
        let u = canvas.hud_unit(zoom);
        let scale = canvas.hud_scale(zoom);
        let w = size.x;
        let chat = app.controls.chat.is_some();
        let edge = size.y - app.touch_margin(true, true) / scale;
        if opt.cl_showhud_spectator != 0
            && c.playback().is_none()
            && !chat
            && (s.spectating() || s.spectator_view().is_some())
        {
            self.spectator_bar(app, s, w, edge, u);
        }
        let mut bottom = edge - (15. * u).max(if chat { 60. / scale } else { 0. });
        if opt.cl_showhud_score != 0 {
            bottom = self.match_scores(app, s, w, bottom).min(bottom - 56. * u);
        }
        bottom -= 4. * u;
        if (opt.cl_showhud_player_position
            | opt.cl_showhud_player_speed
            | opt.cl_showhud_player_angle)
            == 0
        {
            return bottom;
        }
        let target = app.controls.observed_id(c, s);
        let paused = target.and_then(|id| s.paused_position(id));
        let pos = if opt.cl_showhud_player_position == 0 {
            None
        } else if let Some(id) = target {
            paused.or_else(|| c.server_position(id, now))
        } else if app.controls.multi.count() == 0
            && (app.controls.camera.is_some() || s.spectating() || s.spectator_view().is_some())
        {
            Some(app.controls.center(c, now).to_array())
        } else {
            None
        }
        .map(|pair| pair.map(|p| p / 32.));
        let player = target.filter(|_| paused.is_none());
        let speed = player
            .filter(|_| opt.cl_showhud_player_speed != 0)
            .and_then(|id| c.hud_speed_at(id, now));
        let angle = player
            .filter(|_| opt.cl_showhud_player_angle != 0)
            .and_then(|id| {
                let aim = if Some(id) == s.local_id() && c.playback().is_none() {
                    Some(app.controls.input.target.map(|n| n as f32))
                } else {
                    c.cursor_target(id)
                };
                aim.filter(|v| *v != [0., 0.])
                    .map(|[x, y]| y.atan2(x))
                    .or_else(|| c.render_pose(id, now).map(|p| p.angle))
            });
        let lines = 3 * (usize::from(pos.is_some()) + usize::from(speed.is_some()))
            + 2 * usize::from(angle.is_some());
        if lines == 0 {
            return bottom;
        }
        let h = (2. + lines as f32 * 8.) * u;
        bottom -= h;
        canvas.rounded(
            Rect::new(w - 62. * u, bottom, 67. * u, h),
            5. * u,
            BLACK.with_alpha(0.4),
        );
        let font = (6. * u).round() as u16;
        let mut y = bottom + 7. * u;
        let label = |text: &str, y| canvas.outlined(text, w - 60. * u, y, font, WHITE);
        let number = |value: f32, y, tint| {
            let text = format!("{:.2}", (value * 100.).round() / 100.);
            canvas.outlined(&text, w - 2. * u - canvas.width(&text, font), y, font, tint);
        };
        let mut trend = self.speed_trend.get();
        if let Some(id) = player
            && speed.is_some()
            && let Some(ch) = s.get(CHARACTER, id)
        {
            trend.update(
                (id, app.dummy.as_ref().is_some_and(|d| d.active)),
                s.tick,
                [ch[3], ch[4]],
            );
            self.speed_trend.set(trend);
        }
        for (title, pair, is_speed) in [
            (tr("Position:", "Позиция"), pos, false),
            (tr("Speed:", "Скорость"), speed, true),
        ] {
            if let Some(values) = pair {
                label(title, y);
                y += 8. * u;
                for (i, axis) in ["X:", "Y:"].into_iter().enumerate() {
                    label(axis, y);
                    let tint = match trend.change[i] {
                        Ordering::Greater if is_speed && values[i] != 0. => {
                            Color::from_hex(0x00ff00)
                        }
                        Ordering::Less if is_speed && values[i] != 0. => Color::from_hex(0xff8080),
                        _ => WHITE,
                    };
                    number(values[i], y, tint);
                    y += 8. * u;
                }
            }
        }
        if let Some(a) = angle {
            label(tr("Angle:", "Угол"), y);
            number(a.to_degrees().rem_euclid(360.), y + 8. * u, WHITE);
        }
        bottom - 4. * u
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speed_color_tracks_magnitude_and_resets_on_camera_changes() {
        use Ordering::*;
        let mut t = SpeedTrend::default();
        t.update((1, false), 1, [12, 12]);
        t.update((1, false), 3, [-20, 8]);
        assert_eq!(t.change, [Greater, Less]);
        t.update((1, false), 5, [20, 1]);
        assert_eq!(t.change, [Greater, Equal]);
        for (id, dummy, tick) in [(2, false, 7), (2, true, 9), (2, true, 1), (2, true, 20)] {
            t.update((id, dummy), tick, [tick, 5]);
            assert_eq!(t.change, [Equal; 2]);
        }
    }
}
