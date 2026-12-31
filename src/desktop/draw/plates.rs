//! Positions are in screen pixels. Camera distance and the size controls
//! refer to map coordinates, as in CNamePlates::RenderNamePlateGame.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI};

pub(super) struct Layout<'a> {
    app: &'a App,
    client: &'a Client,
    snap: &'a Snapshot,
    selected: Option<i32>,
    focus: Vec2,
    scale: f32,
    directions: i32,
}
impl<'a> Layout<'a> {
    pub(super) fn new(app: &'a App, client: &'a Client, snap: &'a Snapshot, scale: f32) -> Self {
        let selected = app.controls.observed_id(client, snap);
        let opt = &app.hud.plates;
        let directions = if app.exporting {
            opt.cl_video_show_direction
        } else {
            opt.cl_show_direction
        };
        let mut focus = app.keys.size * 0.5;
        if opt.cl_nameplates_always == 0 && !snap.spectating() && snap.spectator_view().is_none() {
            focus = app.cursor_screen();
        }
        Self {
            app,
            client,
            snap,
            selected,
            focus,
            scale,
            directions,
        }
    }
    fn color(&self, id: i32) -> Color {
        if self.app.hud.plates.cl_nameplates_teamcolors == 0 {
            return WHITE;
        }
        if self.snap.get(6, 0).is_some_and(|info| info[0] & 1 != 0) {
            return match self.snap.get(PLAYER_INFO, id).map(|p| p[2]) {
                Some(0) => Color([1., 0.5, 0.5, 1.]),
                Some(1) => Color([0.7, 0.7, 1., 1.]),
                _ => WHITE,
            };
        }
        match self.client.race_team(id) {
            Some(n) if n > 0 => skin::hsl(((n - 1) as f32 * (137.50776 / 360.)).fract(), 1., 0.75),
            _ => WHITE,
        }
    }
    fn priority(&self, id: i32) -> Option<(u8, i32)> {
        let selected = self.selected?;
        let order = |i| self.snap.extended_get(DDNET_CHARACTER, i)?.get(4).copied();
        let rank = order(id)?;
        let slot = hook_slot(
            if self.app.options.debug != 0 {
                2
            } else {
                self.app.hud.plates.cl_nameplates_strong
            },
            id == selected,
            order(selected).or_else(|| self.snap.paused_position(selected).map(|_| 0))?,
            rank,
        )?;
        Some((slot, rank))
    }
}
fn hook_slot(mode: i32, own: bool, selected: i32, other: i32) -> Option<u8> {
    if mode == 0 || own && mode == 1 {
        None
    } else if own {
        Some(2)
    } else {
        Some(u8::from(selected <= other))
    }
}
fn show_keys(mode: i32, mine: bool) -> bool {
    mode == 2 || mode == 1 && !mine || mode == 3 && mine
}
fn fade(distance: f32) -> f32 {
    (1. - (distance / 200.).powi(16)).clamp(0., 1.)
}
fn font(value: i32, scale: f32) -> u16 {
    ((18. + value as f32 * 0.2) * scale).round().clamp(5., 96.) as u16
}
impl Renderer {
    // DDNet keeps the entire direction row in the layout even when no
    // movement key is pressed (CNamePlatePartDirection::ShiftOnInvis).
    fn direction_row(&self, base: Vec2, side: f32, visible: [bool; 3], alpha: f32) -> f32 {
        let height = side * 1.5;
        for ((shift, angle), show) in [(-1., PI), (0., -FRAC_PI_2), (1., 0.)]
            .into_iter()
            .zip(visible)
        {
            if show {
                self.canvas.sprite(
                    &self.direction,
                    Rect::new(0., 0., 48., 50.),
                    base + vec2(side * shift, -height * 0.5),
                    Vec2::splat(side),
                    angle,
                    false,
                    WHITE.with_alpha(alpha),
                );
            }
        }
        base.y - height
    }

    pub(in crate::desktop) fn preview_plate(&self, app: &App, p: Vec2, dummy: bool) {
        let cfg = &app.config;
        let (name, clan, skin, colors) = if dummy {
            (
                &cfg.dummy_name,
                cfg.dummy_clan.as_ref().unwrap_or(&cfg.clan),
                &cfg.dummy_skin,
                cfg.dummy_colors,
            )
        } else {
            (&cfg.name, &cfg.clan, &cfg.skin, cfg.colors)
        };
        self.tee(
            (skin, colors.packed(), 1.),
            p,
            1.25,
            0.,
            Default::default(),
            0,
        );
        let hud = &app.hud;
        let style = &hud.plates;
        let z = 1.2;
        let mut y = p.y - style.cl_nameplates_offset as f32 * z;
        if style.cl_show_direction != 0 {
            let side = f32::from(font(style.cl_direction_size, z));
            y = self.direction_row(vec2(p.x, y), side, [true; 3], 1.);
        }
        if hud.cl_nameplates != 0 || hud.cl_nameplates_own != 0 {
            let mut line = |s: &str, size| {
                let n = font(size, z);
                let label = ui::fit(&self.canvas, s, 365., n);
                self.canvas.outlined(
                    &label,
                    p.x - self.canvas.width(&label, n) * 0.5,
                    y,
                    n,
                    WHITE,
                );
                y -= f32::from(n) * 1.1;
            };
            let id = if dummy { "1" } else { "0" };
            let mut label = name.clone();
            if hud.cl_nameplates_ids != 0 && style.cl_nameplates_ids_seperate_line == 0 {
                label = format!("{id}: {name}");
            }
            line(&label, style.cl_nameplates_size);
            if hud.cl_nameplates_clan != 0 && !clan.is_empty() {
                line(clan, style.cl_nameplates_clan_size);
            }
            if hud.cl_nameplates_ids != 0 && style.cl_nameplates_ids_seperate_line != 0 {
                line(id, style.cl_nameplates_ids_size);
            }
        }
        if style.cl_nameplates_strong != 0 {
            let side = font(style.cl_nameplates_strong_size, z) as f32;
            self.canvas.sprite(
                &self.priority,
                Rect::new(0., 0., 64., 64.),
                vec2(p.x, y - side * 0.5),
                Vec2::splat(side),
                0.,
                false,
                WHITE,
            );
        }
    }

    pub(super) fn draw_plate(&self, layout: &Layout<'_>, label: &Nameplate) -> f32 {
        let s = layout.snap;
        let z = layout.scale;
        let app = layout.app;
        let opt = &app.hud;
        let style = &opt.plates;
        let debug = app.options.debug != 0;
        let ids = debug || opt.cl_nameplates_ids != 0;
        let Nameplate {
            position: p,
            id,
            mut alpha,
            movement: (dir, jump),
            ..
        } = *label;
        let mine = Some(id) == s.local_id();
        let mut y = p.y - style.cl_nameplates_offset as f32 * z;
        if style.cl_nameplates_always == 0 {
            alpha *= fade(p.distance(layout.focus) / z);
        }
        if alpha <= 0.001 {
            return y;
        }
        let draw_text = |label: &str, x: f32, y: f32, size: u16, color: Color| {
            self.canvas.outlined(
                label,
                x - self.canvas.width(label, size) * 0.5,
                y - f32::from(size) * 0.16,
                size,
                color.with_alpha(alpha),
            );
        };
        if show_keys(layout.directions, mine) {
            let side = f32::from(font(style.cl_direction_size, z));
            y = self.direction_row(vec2(p.x, y), side, [dir == -1, jump, dir == 1], alpha);
        }
        let show_name = if mine {
            opt.cl_nameplates_own != 0
        } else {
            opt.cl_nameplates != 0
        };
        if show_name {
            let mut name = s.name(id);
            let clan = if opt.cl_nameplates_friendmark != 0 || opt.cl_nameplates_clan != 0 {
                s.clan(id)
            } else {
                String::new()
            };
            let marked =
                opt.cl_nameplates_friendmark != 0 && app.browser.friends.contains(&name, &clan);
            if ids && style.cl_nameplates_ids_seperate_line == 0 {
                name = format!("[{id}] {name}");
            }
            let color = layout.color(id);
            let mut line = |text: &str, value: i32, friend: bool| {
                let size = font(value, z);
                let mut x = p.x;
                if friend {
                    let heart = self.canvas.width("♥ ", size);
                    x += heart * 0.5;
                    draw_text(
                        "♥",
                        p.x - self.canvas.width(text, size) * 0.5,
                        y,
                        size,
                        Color::from_hex(0xff667a),
                    );
                }
                draw_text(text, x, y, size, color);
                y -= f32::from(size) * 1.12;
            };
            line(&name, style.cl_nameplates_size, marked);
            if opt.cl_nameplates_clan != 0 && !clan.is_empty() {
                line(&clan, style.cl_nameplates_clan_size, false);
            }
            if ids && style.cl_nameplates_ids_seperate_line != 0 {
                line(&id.to_string(), style.cl_nameplates_ids_size, false);
            }
        }
        if (debug || style.cl_nameplates_strong != 0)
            && let Some((slot, rank)) = layout.priority(id)
        {
            let color = match slot {
                0 => skin::hsl(97. / 255., 175. / 255., 181. / 255.),
                1 => skin::hsl(0., 160. / 255., 171. / 255.),
                _ => WHITE,
            };
            let size = font(style.cl_nameplates_strong_size, z);
            let side = f32::from(size);
            let mut x = p.x;
            if debug || style.cl_nameplates_strong == 2 {
                let text = rank.to_string();
                x -= (self.canvas.width(&text, size) + 3.) * 0.5;
                draw_text(&text, p.x + (side + 3.) * 0.5, y, size, color);
            }
            self.canvas.sprite(
                &self.priority,
                Rect::new(f32::from(slot) * 64., 0., 64., 64.),
                vec2(x, y - side * 0.4),
                Vec2::splat(side),
                0.,
                false,
                color.with_alpha(alpha),
            );
            y -= side * 1.2;
        }
        y
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visibility_scaling_and_hook_order() {
        for (i, pair) in [[false, false], [true, false], [true, true], [false, true]]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                [show_keys(i as i32, false), show_keys(i as i32, true)],
                pair
            );
        }
        assert_eq!(font(-50, 1.), 8);
        assert_eq!(font(50, 1.), 28);
        assert_eq!(font(100, 0.5), 19);
        assert!(fade(100.) > 0.999 && fade(199.) < 0.1);
        assert_eq!(fade(201.), 0.);
        assert_eq!(hook_slot(0, false, 2, 1), None);
        assert_eq!(hook_slot(1, true, 1, 1), None);
        assert_eq!(hook_slot(2, true, 1, 1), Some(2));
        assert_eq!(hook_slot(1, false, 2, 1), Some(0));
        assert_eq!(hook_slot(1, false, 1, 2), Some(1));
    }
}
