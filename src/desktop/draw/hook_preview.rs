//! Hook lines show the active aim, or the aim bit and angle received
//! for other players. Only the server determines the result of a real hook.
use super::*;

pub(super) struct Overlay<'a> {
    app: &'a App,
    client: &'a Client,
    view: View,
    now: Instant,
    local: Option<i32>,
    playback: bool,
}
fn unpack(n: u32, alpha: bool) -> Color {
    let byte = |shift: u32| ((n >> shift) & 255) as f32 / 255.;
    skin::hsl(byte(16), byte(8), byte(0)).with_alpha(if alpha { byte(24) } else { 1. })
}
fn visible(mode: i32, pressed: bool) -> bool {
    mode == 2 || mode == 1 && pressed
}
fn invert(mut color: Color, enabled: bool) -> Color {
    if enabled {
        for channel in &mut color.0[..3] {
            *channel = 1. - *channel;
        }
    }
    color
}
impl<'a> Overlay<'a> {
    pub(super) fn new(app: &'a App, client: &'a Client, view: View, now: Instant) -> Option<Self> {
        let o = &app.hud.plates;
        if o.cl_hook_coll_alpha == 0
            || o.cl_show_hook_coll_own == 0 && o.cl_show_hook_coll_other == 0
            || !client.hook_preview_allowed()
        {
            return None;
        }
        Some(Self {
            app,
            client,
            view,
            now,
            local: client.snapshot()?.local_id(),
            playback: client.playback().is_some(),
        })
    }
    pub(super) fn draw(
        &self,
        canvas: &Canvas,
        id: i32,
        pose: rivive::RenderPose,
        flags: i32,
        alpha: f32,
        partner: bool,
    ) {
        let opt = &self.app.hud.plates;
        let mine = Some(id) == self.local;
        if self.app.exporting && !mine && opt.cl_video_show_hook_coll_other == 0 {
            return;
        }
        let (mode, width) = if mine {
            (opt.cl_show_hook_coll_own, opt.cl_hook_coll_size)
        } else {
            (opt.cl_show_hook_coll_other, opt.cl_hook_coll_size_other)
        };
        let input = if self.playback {
            None
        } else if mine {
            Some(&self.app.controls.input)
        } else if partner {
            self.app.dummy.as_ref().map(|d| &d.other.input)
        } else {
            None
        };
        let pressed = input.map_or(flags & 16 != 0, |i| i.show_hook);
        if !visible(mode, pressed) {
            return;
        }
        let target = input.map_or_else(
            || {
                (Vec2::from_angle(pose.angle) * 1_000_000.)
                    .round()
                    .as_ivec2()
                    .to_array()
            },
            |i| i.target,
        );
        let Some(path) =
            self.client
                .hook_path_for(id, pose.position.map(|x| x.round() as i32), target)
        else {
            return;
        };
        let colors = self.app.hud.packed_colors;
        let alpha = alpha * opt.cl_hook_coll_alpha as f32 / 100.;
        let index = if path.uncertain || path.player.is_some() {
            2
        } else {
            usize::from(path.attached)
        };
        let held = mode == 2 && pressed;
        let color = invert(
            unpack(colors[index], false).with_alpha(alpha),
            (path.uncertain && path.player.is_none()) ^ held,
        );
        let thickness = if width == 0 {
            1.
        } else {
            let base = View::new(Vec2::ZERO, 1., self.view.half * 2.).scale;
            (1. + (width - 1) as f32 * 0.5) * base
        };
        let line = |a: Vec2, b: Vec2, c| {
            let a = self.view.screen(a);
            let b = self.view.screen(b);
            canvas.draw_line(a.x, a.y, b.x, b.y, thickness, c);
        };
        let hit = path
            .player
            .and_then(|id| self.client.render_pose(id, self.now))
            .map(|p| Vec2::from(p.position));
        let draw = |a: Vec2, b: Vec2, c| {
            if let Some((near, far)) = hit.and_then(|p| hidden_interval(a, b, p)) {
                if near > 0. {
                    line(a, a.lerp(b, near), c);
                }
                if opt.cl_hook_coll_through_tee == 0 {
                    return true;
                }
                if far < 1. {
                    line(a.lerp(b, far), b, c);
                }
            } else {
                line(a, b, c);
            }
            false
        };
        for [a, b] in path.segments {
            if draw(a.into(), b.into(), color) {
                return;
            }
        }
        if let Some([a, b]) = path.tip {
            let tip = invert(unpack(colors[3], true), held);
            if tip.0[3] > 0. {
                draw(a.into(), b.into(), tip.with_alpha(alpha * tip.0[3]));
            }
        }
    }
}

// Clip the rendered segment without changing the predicted hook trajectory.
fn hidden_interval(a: Vec2, b: Vec2, p: Vec2) -> Option<(f32, f32)> {
    let d = b - a;
    let len2 = d.length_squared();
    if len2 == 0. {
        return None;
    }
    let t = (p - a).dot(d) / len2;
    let h2 = (14.0_f32 * 1.45).powi(2) - (a + t * d).distance_squared(p);
    if h2 <= 0. {
        return None;
    }
    let r = (h2 / len2).sqrt();
    (t + r > 0. && t - r < 1.).then_some(((t - r).max(0.), (t + r).min(1.)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_masks_the_hit_tee_without_redirecting_the_ray() {
        let a = Vec2::ZERO;
        let b = vec2(100., 0.);
        let (near, far) = hidden_interval(a, b, vec2(50., 0.)).unwrap();
        assert!((near - 0.297).abs() < 0.001 && (far - 0.703).abs() < 0.001);
        assert_eq!(hidden_interval(a, b, vec2(50., 21.)), None);
        assert_eq!(hidden_interval(a, b, vec2(-40., 0.)), None);
        assert_eq!(hidden_interval(a, b, a).unwrap().0, 0.);
    }
    #[test]
    fn line_modes_and_inversion_preserve_alpha() {
        for (i, pair) in [[false, false], [false, true], [true, true]]
            .into_iter()
            .enumerate()
        {
            assert_eq!([visible(i as i32, false), visible(i as i32, true)], pair);
        }
        assert_eq!(unpack(0x0000ff00, false).0, [0., 0., 0., 1.]);
        assert_eq!(unpack(0x0000ffff, true).0, [1., 1., 1., 0.]);
        assert_eq!(unpack(0x80000000, true).0[3], 128. / 255.);
        let tint = Color([0.25, 0.5, 1., 0.75]);
        assert_eq!(invert(tint, true).0, [0.75, 0.5, 0., 0.75]);
        assert_eq!(invert(tint, false).0, tint.0);
    }
}
