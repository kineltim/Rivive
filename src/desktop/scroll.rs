//! Shared cubic easing for list boxes and scrollable menu regions.
use super::*;

// DDNet's CListBox moves by four wheel steps on a page key.
pub(super) fn page_step(keys: &Keys) -> f32 {
    let pressed = |key| {
        keys.pressed(key)
            && !keys.ctrl_pressed(key)
            && !keys.alt_pressed(key)
            && !keys.shift_pressed(key)
    };
    4. * (i32::from(pressed(KeyCode::PageDown)) - i32::from(pressed(KeyCode::PageUp))) as f32
}

#[derive(Clone, Copy, Default)]
pub(super) struct Motion {
    start: f32,
    current: f32,
    goal: f32,
    elapsed: f32,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Region {
    pub offset: f32,
    motion: Motion,
    pub grab: Option<f32>,
}

impl Region {
    pub fn jump(&mut self, offset: f32) {
        self.offset = offset.max(0.);
        self.motion.advance(self.offset, 0, 0.);
    }

    pub fn reveal(&mut self, top: f32, height: f32, view: f32) {
        self.jump(self.offset.clamp(top + height.min(view) - view, top));
    }

    pub fn advance(&mut self, k: &Keys, hovered: bool, unit: f32, max: f32) {
        if hovered {
            self.offset += (page_step(k) - k.wheel) * unit;
        }
        self.offset = self.offset.clamp(0., max);
    }

    /// Settings sections where PageUp/Down scroll the content directly.
    pub fn update(
        &mut self,
        c: &Canvas,
        k: &Keys,
        m: Vec2,
        area: &mut Rect,
        total: f32,
        unit: f32,
    ) -> f32 {
        let max = (total - area.h).max(0.);
        let unit = wheel_unit(k, unit, area.h);
        self.advance(k, area.contains(m), unit, max);
        self.draw(c, k, m, area, total, 24.)
    }

    /// Lists with their own keyboard selection. The pointer only scrolls the
    /// viewport; while it moves, both drawing and clicks use the same origin.
    pub fn list(
        &mut self,
        c: &Canvas,
        k: &Keys,
        m: Vec2,
        area: &mut Rect,
        total: f32,
        unit: f32,
    ) -> f32 {
        if area.contains(m) {
            self.offset -= k.wheel * wheel_unit(k, unit, area.h);
        }
        self.draw(c, k, m, area, total, 24.)
    }

    pub fn compact(
        &mut self,
        c: &Canvas,
        k: &Keys,
        m: Vec2,
        area: &mut Rect,
        total: f32,
        unit: f32,
    ) -> f32 {
        if area.contains(m) {
            self.offset -= k.wheel * wheel_unit(k, unit, area.h);
        }
        self.draw(c, k, m, area, total, 12.)
    }

    fn draw(
        &mut self,
        c: &Canvas,
        k: &Keys,
        m: Vec2,
        area: &mut Rect,
        total: f32,
        width: f32,
    ) -> f32 {
        let max = (total - area.h).max(0.);
        self.offset = self.offset.clamp(0., max);
        if !k.left_down() || max == 0. {
            self.grab = None;
        }
        if max == 0. || area.h <= width * 0.5 + 1. {
            self.jump(0.);
            return 0.;
        }
        let mut offset = self
            .motion
            .advance(self.offset, k.scroll_ms, k.dt)
            .clamp(0., max);
        area.w -= width;
        let pad = width * 0.25;
        let rail = Rect::new(
            area.x + area.w + pad,
            area.y + pad,
            2. * pad,
            area.h - 2. * pad,
        );
        let height = (rail.h * area.h / total).max(width * 0.75).min(rail.h - 1.);
        let travel = rail.h - height;
        let y = rail.y + travel * offset / max;
        let hot = Rect::new(rail.x - pad, rail.y, width, rail.h).contains(m);
        if k.clicked() && hot {
            self.grab = Some(if (y..=y + height).contains(&m.y) {
                m.y - y
            } else {
                height * 0.5
            });
        }
        if let Some(d) = self.grab {
            offset = max * ((m.y - rail.y - d) / travel).clamp(0., 1.);
            self.jump(offset);
        }
        let y = rail.y + travel * offset / max;
        c.rounded(rail, pad, WHITE.with_alpha(0.25));
        c.rounded(
            Rect::new(rail.x, y, rail.w, height),
            pad,
            WHITE.with_alpha(if hot || self.grab.is_some() { 0.9 } else { 0.7 }),
        );
        offset
    }
}

fn wheel_unit(keys: &Keys, unit: f32, view: f32) -> f32 {
    if keys.down(KeyCode::AltLeft) || keys.down(KeyCode::AltRight) {
        view
    } else {
        unit
    }
}

impl Motion {
    pub fn advance(&mut self, goal: f32, ms: i32, dt: f32) -> f32 {
        if self.goal != goal {
            self.start = self.current;
            self.goal = goal;
            self.elapsed = 0.;
        }
        self.elapsed += dt.max(0.) * 1000.;
        if self.elapsed >= ms as f32 {
            self.current = goal;
            self.start = goal;
        } else {
            let remaining = 1. - self.elapsed / ms as f32;
            self.current = goal + (self.start - goal) * remaining.powi(3);
        }
        self.current
    }
}

#[test]
fn cubic_easing_changes_target_from_the_visible_position() {
    let mut scroll = Motion::default();
    assert_eq!(scroll.advance(80., 500, 0.25), 70.);
    assert_eq!(scroll.advance(160., 500, 0.), 70.);
    assert_eq!(scroll.advance(160., 500, 0.25), 148.75);
    assert_eq!(scroll.advance(160., 500, 0.25), 160.);
    assert_eq!(scroll.advance(5., 0, 0.), 5.);
    assert_eq!(scroll.advance(5., 500, 0.001), 5.);
}
