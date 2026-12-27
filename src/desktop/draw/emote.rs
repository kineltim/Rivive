use super::*;
use std::f32::consts::{PI, TAU};

const ICONS: i32 = 16;
const EYES: i32 = 6;

// DDNet's selector uses a 600-unit screen height. Keep the pointer and both
// rings in those coordinates until the final conversion to canvas pixels.
struct Wheel {
    center: Vec2,
    scale: f32,
}

impl Wheel {
    fn new(screen: Vec2) -> Self {
        Self {
            center: screen * 0.5,
            scale: screen.y / 600.,
        }
    }

    fn point(&self, offset: Vec2) -> Vec2 {
        self.center + offset * self.scale
    }

    fn slot(&self, index: i32, count: i32, radius: f32) -> Vec2 {
        self.point(Vec2::from_angle(TAU * index as f32 / count as f32) * radius)
    }
}

fn sector(cursor: Vec2, count: i32) -> i32 {
    let angle = (cursor.to_angle() + TAU + PI / count as f32) % TAU;
    (angle / TAU * count as f32) as i32
}

pub(in crate::desktop) fn selected_icon(cursor: Vec2) -> Option<i32> {
    (cursor.length() > 110.).then(|| sector(cursor, ICONS))
}

pub(in crate::desktop) fn selected_eye(cursor: Vec2) -> Option<u8> {
    let distance = cursor.length();
    (distance > 40. && distance <= 110.).then(|| sector(cursor, EYES) as u8)
}

impl Renderer {
    pub(super) fn emote_wheel(&self, s: &Snapshot, cursor: Vec2, allow_eyes: bool) {
        let canvas = &self.canvas;
        let wheel = Wheel::new(canvas.size);
        let scale = wheel.scale;
        let center = wheel.center;
        let shade = BLACK.with_alpha(0.3);
        canvas.draw_circle(center.x, center.y, 190. * scale, shade);
        let icon = selected_icon(cursor);
        for i in 0..ICONS {
            let size = if icon == Some(i) { 80. } else { 50. };
            self.icon(i, wheel.slot(i, ICONS, 150.), size * scale, 1.);
        }

        if allow_eyes && let Some(id) = s.local_id() {
            canvas.draw_circle(center.x, center.y, 100. * scale, WHITE.with_alpha(0.3));
            let eye = selected_eye(cursor);
            for i in 0..EYES {
                let size = if eye == Some(i as u8) { 64. } else { 48. };
                self.player_tee(
                    (s, id, 1.),
                    wheel.slot(i, EYES, 70.),
                    size / 64. * scale,
                    PI,
                    Stance::default(),
                    i,
                );
            }
            canvas.draw_circle(center.x, center.y, 30. * scale, shade);
        }

        // RenderCursor uses the top left as the hotspot; sprite takes a center.
        let size = Vec2::splat(24. * scale);
        canvas.sprite(
            &self.gui_cursor,
            Rect::new(0., 0., 64., 64.),
            wheel.point(cursor) + size * 0.5,
            size,
            0.,
            false,
            WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radial_boundaries_belong_to_inner_zone() {
        for (radius, icon, eye) in [
            (0., None, None),
            (40., None, None),
            (40.01, None, Some(0)),
            (110., None, Some(0)),
            (110.01, Some(0), None),
            (170., Some(0), None),
        ] {
            let cursor = vec2(radius, 0.);
            assert_eq!(selected_icon(cursor), icon);
            assert_eq!(selected_eye(cursor), eye);
        }
    }

    #[test]
    fn sectors_switch_halfway_between_slots_including_wraparound() {
        for count in [ICONS, EYES] {
            for i in 0..count {
                let boundary = TAU * (i as f32 + 0.5) / count as f32;
                assert_eq!(sector(Vec2::from_angle(boundary - 0.001), count), i);
                assert_eq!(
                    sector(Vec2::from_angle(boundary + 0.001), count),
                    (i + 1) % count
                );
            }
        }
    }

    #[test]
    fn pointer_at_each_slot_selects_it_at_all_screen_scales() {
        for screen in [vec2(800., 600.), vec2(1280., 720.), vec2(3840., 2160.)] {
            let wheel = Wheel::new(screen);
            assert_eq!(
                wheel.slot(0, ICONS, 150.),
                screen * 0.5 + vec2(screen.y * 0.25, 0.)
            );
            for (count, radius) in [(ICONS, 150.), (EYES, 70.)] {
                for i in 0..count {
                    let slot = wheel.slot(i, count, radius);
                    let cursor = (slot - screen * 0.5) * (600. / screen.y);
                    assert!(wheel.point(cursor).distance(slot) < 0.001);
                    if count == ICONS {
                        assert_eq!(selected_icon(cursor), Some(i));
                    } else {
                        assert_eq!(selected_eye(cursor), Some(i as u8));
                    }
                }
            }
        }
    }
}
