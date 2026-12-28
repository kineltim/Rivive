//! Game-clock particle simulation. A render frame can cross zero or multiple
//! emission intervals. No timers or random draws run per rendered sprite.
use super::*;
use rivive::{Effect, Projectile};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const LIMIT: usize = 8192;
const DAMAGE_LIMIT: usize = 1024;
const EMISSION_INTERVAL: f32 = 0.01;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layer {
    Trail,
    TrailExtra,
    Explosion,
    Extra,
    General,
    Damage,
}

// The first five groups share capacity. Damage indicators have their own
// budget and are drawn in creation order, after the freeze bars.
#[derive(Default)]
struct Pool {
    groups: [std::collections::VecDeque<Particle>; Layer::Damage as usize + 1],
}
impl Pool {
    fn len(&self) -> usize {
        self.groups[..Layer::Damage as usize]
            .iter()
            .map(|g| g.len())
            .sum()
    }
    fn emit(&mut self, layer: Layer, p: Particle) {
        if layer == Layer::Damage {
            let damage = &mut self.groups[layer as usize];
            if damage.len() < DAMAGE_LIMIT {
                damage.push_back(p);
            }
        } else if self.len() < LIMIT {
            self.groups[layer as usize].push_front(p);
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Sprite {
    Slice,
    Ball,
    Splat(u8),
    Smoke,
    Shell,
    Explosion,
    Wings,
    Hammer,
    Snow,
    Sparkle,
    Star,
}
impl Sprite {
    fn texture(self, r: &Renderer) -> (&Texture, Rect) {
        let (x, y, n) = match self {
            Self::Slice => (0, 0, 1),
            Self::Ball => (1, 0, 1),
            Self::Splat(i) => (2 + i, 0, 1),
            Self::Smoke => (0, 1, 1),
            Self::Shell => (0, 2, 2),
            Self::Explosion => (0, 4, 4),
            Self::Wings => (2, 2, 2),
            Self::Hammer => (4, 1, 2),
            Self::Snow => return (&r.extras, game_rect(0, 0, 2, 2)),
            Self::Sparkle => return (&r.extras, game_rect(2, 0, 2, 2)),
            Self::Star => return (&r.game, game_rect(15, 0, 2, 2)),
        };
        let u = r.particles.width() / 8.;
        (
            &r.particles,
            Rect::new(x as f32 * u, y as f32 * u, n as f32 * u, n as f32 * u),
        )
    }
}
#[derive(Clone, Copy)]
struct Particle {
    sprite: Sprite,
    pos: Vec2,
    vel: Vec2,
    color: Color,
    size: f32,
    end: f32,
    angle: f32,
    spin: f32,
    gravity: f32,
    drag: f32,
    age: f32,
    life: f32,
}
fn solid(map: &Map, pos: Vec2) -> bool {
    matches!(
        map.tile((pos.x.round() as i32) / 32, (pos.y.round() as i32) / 32),
        1 | 3
    )
}
fn outside(map: Option<&Map>, p: Vec2) -> Vec2 {
    let Some(m) = map.filter(|m| solid(m, p)) else {
        return p;
    };
    let offset = |n: f32| {
        let d = n.rem_euclid(32.);
        if d > 16. { 32. - d } else { -1. - d }
    };
    let d = vec2(offset(p.x), offset(p.y));
    [Vec2::X, Vec2::Y, Vec2::ONE]
        .into_iter()
        .map(|mask| p + mask * d)
        .find(|&q| !solid(m, q))
        .unwrap_or(p)
}
impl Particle {
    fn new(sprite: Sprite, pos: Vec2, size: f32, life: f32, color: Color) -> Self {
        Self {
            sprite,
            pos,
            size,
            life,
            color,
            angle: 0.,
            spin: 0.,
            gravity: 0.,
            drag: 1.,
            age: 0.,
            end: 0.,
            vel: Vec2::ZERO,
        }
    }
    fn step(&mut self, map: Option<&Map>, rng: &mut Random, dt: f32, friction: u32) -> bool {
        self.age += dt;
        if self.sprite == Sprite::Star {
            return self.age < self.life;
        }
        self.vel.y += self.gravity * dt;
        for _ in 0..friction {
            self.vel *= self.drag;
        }
        let mut delta = self.vel * dt;
        let target = self.pos + delta;
        let collides = !matches!(self.sprite, Sprite::Snow | Sprite::Sparkle);
        let bounce = collides.then(|| -rng.range(0.1, 1.));
        if let (Some(m), Some(bounce)) = (map, bounce)
            && solid(m, target)
        {
            let hit_x = solid(m, vec2(target.x, self.pos.y));
            let hit_y = solid(m, vec2(self.pos.x, target.y));
            if hit_x || !hit_y {
                delta.x *= bounce
            }
            if hit_y || !hit_x {
                delta.y *= bounce
            }
        } else {
            self.pos = target;
        }
        self.vel = delta * dt.recip();
        self.angle += self.spin * dt;
        self.age <= self.life
    }
}
struct Random(u32);
impl Default for Random {
    fn default() -> Self {
        Self(0x76bca53)
    }
}
impl Random {
    fn range(&mut self, a: f32, b: f32) -> f32 {
        let mut v = self.0;
        v ^= v << 13;
        v ^= v >> 17;
        v ^= v << 5;
        self.0 = v;
        a + (b - a) * ((v >> 8) as f32 / 16777216.)
    }
    fn angle(&mut self) -> f32 {
        self.range(0., TAU)
    }
    fn dir(&mut self) -> Vec2 {
        Vec2::from_angle(self.angle())
    }
    fn splat(&mut self) -> Sprite {
        Sprite::Splat(self.range(0., 3.) as u8)
    }
}

#[derive(Default)]
pub(super) struct System {
    epoch: Option<Instant>,
    last: Option<Instant>,
    serial: u64,
    remainder: std::time::Duration,
    tick: u64,
    steps: u64,
    pool: Pool,
    friction_fraction: f32,
    paused: bool,
    seen: std::collections::BTreeMap<i32, (i32, u64)>,
    rng: Random,
    bounces: Random,
}
impl System {
    fn begin(&mut self, now: Instant, epoch: Instant, map: Option<&Map>, paused: bool) {
        let last = self.last.unwrap_or(now);
        if self.epoch != Some(epoch) || now < last {
            *self = Self {
                epoch: Some(epoch),
                last: Some(now),
                paused,
                ..Self::default()
            };
            return;
        }
        self.last = Some(now);
        self.steps = 0;
        self.paused = paused;
        if paused || now == last {
            return;
        }
        let elapsed = now - last;
        let dt = elapsed.as_secs_f32();
        self.friction_fraction += dt;
        if self.friction_fraction > 2. {
            self.friction_fraction = 0.;
        }
        let mut friction = 0;
        while self.friction_fraction > 0.05 {
            self.friction_fraction -= 0.05;
            friction += 1;
        }
        for group in &mut self.pool.groups {
            group.retain_mut(|p| p.step(map, &mut self.bounces, dt, friction));
        }

        // Only the emission clock uses 10 ms intervals, independent of integration.
        self.remainder += elapsed;
        let n = self.remainder.as_millis() / 10;
        if n > 0 {
            self.remainder =
                std::time::Duration::from_nanos((self.remainder.as_nanos() % 10_000_000) as u64);
            self.tick += n as u64;
            self.seen.retain(|_, (_, last)| self.tick - *last <= 150);
            self.steps = n.min(10) as u64;
        }
    }
    pub(super) fn stepped(&self) -> bool {
        self.steps > 0
    }
    fn count(&self, period: u64) -> u64 {
        self.tick / period - (self.tick - self.steps) / period
    }
    fn event(&mut self, event: &Effect, age: f32, map: Option<&Map>, color: Color) {
        let pos = Vec2::from_array(event.position);
        if self.paused {
            return;
        }
        let mut add = |mut p: Particle| {
            if age > p.life {
                return;
            }
            p.age = age;
            let layer = match p.sprite {
                Sprite::Hammer | Sprite::Explosion => Layer::Explosion,
                Sprite::Star => Layer::Damage,
                _ => Layer::General,
            };
            self.pool.emit(layer, p);
        };
        let r = &mut self.rng;
        match event.kind {
            14 | 16 => {
                let mut flash = if event.kind == 14 {
                    Particle::new(Sprite::Explosion, pos, 150., 0.4, color)
                } else {
                    Particle::new(Sprite::Hammer, pos, 120., 0.3, color)
                };
                flash.angle = r.angle();
                add(flash);
                if event.kind == 14 {
                    let center = outside(map, pos);
                    for _ in 0..24 {
                        let gray = r.range(0.5, 0.75);
                        let mut p = Particle::new(
                            Sprite::Smoke,
                            center,
                            r.range(32., 40.),
                            r.range(0.5, 0.9),
                            Color([gray, gray, gray, color.0[3]]),
                        );
                        p.vel = r.dir() * r.range(1000., 1200.);
                        p.gravity = r.range(-800., 0.);
                        p.drag = 0.4;
                        add(p);
                    }
                }
            }
            15 => {
                for _ in 0..32 {
                    let mut p = Particle::new(
                        Sprite::Shell,
                        pos,
                        r.range(64., 96.),
                        r.range(0.3, 0.6),
                        Color::from_hex(0xb550cb).with_alpha(color.0[3]),
                    );
                    p.vel = r.dir() * r.range(0., 1.).powi(3) * 600.;
                    p.angle = r.angle();
                    p.spin = r.range(-0.5, 0.5);
                    p.gravity = r.range(-400., 0.);
                    p.drag = 0.7;
                    add(p);
                }
            }
            17 => {
                for _ in 0..64 {
                    let [red, green, blue, a] = color.0;
                    let k = r.range(0.75, 1.);
                    let mut p = Particle::new(
                        r.splat(),
                        pos,
                        r.range(24., 40.),
                        r.range(0.3, 0.6),
                        Color([red * k, green * k, blue * k, a * 0.75]),
                    );
                    p.vel = r.dir() * r.range(90., 990.);
                    p.angle = r.angle();
                    p.spin = r.range(-FRAC_PI_2, FRAC_PI_2);
                    p.gravity = 800.;
                    p.drag = 0.8;
                    add(p);
                }
            }
            Effect::FINISH | Effect::BIRTHDAY => {
                for (spread, speed, life) in [(0.2, 2000., 1.), (0.8, 1500., 0.8)] {
                    for _ in 0..32 {
                        let bits = r.range(1., 7.) as u8;
                        let channel = |mask| if bits & mask != 0 { 1. } else { 0.4 };
                        let tint = Color([channel(1), channel(2), channel(4), color.0[3]]);
                        let mut p = Particle::new(
                            r.splat(),
                            pos,
                            r.range(12., 24.),
                            r.range(life, life + 0.2),
                            tint,
                        );
                        p.vel = Vec2::from_angle(-FRAC_PI_2 + r.range(-spread, spread))
                            * r.range(0.01, 1.)
                            * speed;
                        p.angle = r.angle();
                        p.spin = r.range(-FRAC_PI_2, FRAC_PI_2);
                        p.gravity = -700.;
                        p.drag = 0.6;
                        add(p);
                    }
                }
            }
            Effect::AIR_JUMP => {
                let angle = r.angle();
                for dx in [-6., 6.] {
                    let mut p = Particle::new(Sprite::Wings, pos + vec2(dx, 16.), 48., 0.5, color);
                    p.vel.y = -200.;
                    p.angle = angle;
                    p.spin = TAU;
                    p.gravity = 500.;
                    p.drag = 0.7;
                    add(p);
                }
            }
            20 | Effect::FREEZE_STARS => {
                let count = if event.kind == 20 {
                    1
                } else {
                    event.value.clamp(1, 16)
                };
                for i in 1..=count {
                    let angle = if event.kind == 20 {
                        event.value as f32 / 256.
                    } else {
                        1.5 * PI + PI / 3. * (2. * i as f32 / (count + 2) as f32 - 1.)
                    };
                    let mut p = Particle::new(Sprite::Star, pos, 34., 0.75, color);
                    p.vel = -Vec2::from_angle(angle) * 75.;
                    p.end = p.size;
                    p.angle = -r.angle();
                    add(p);
                }
            }
            _ => {}
        }
    }
    pub(super) fn snow(&mut self, pos: Vec2, alpha: f32) {
        for _ in 0..self.count(20) {
            let r = &mut self.rng;
            let mut p = Particle::new(
                Sprite::Snow,
                pos + vec2(r.range(-16., 16.), r.range(-16., 16.)),
                r.range(8., 24.),
                1.5,
                WHITE.with_alpha(alpha),
            );
            p.end = p.size * 0.5;
            p.angle = r.angle();
            p.spin = PI;
            p.gravity = r.range(0., 250.);
            p.drag = 0.9;
            self.pool.emit(Layer::Extra, p);
        }
    }
    pub(super) fn sparkle(&mut self, pos: Vec2, alpha: f32) {
        for _ in 0..self.count(2) {
            let r = &mut self.rng;
            let mut p = Particle::new(
                Sprite::Sparkle,
                pos + r.dir() * r.range(0., 40.),
                0.,
                0.5,
                WHITE.with_alpha(alpha),
            );
            p.end = r.range(20., 30.);
            self.pool.emit(Layer::TrailExtra, p);
        }
    }
    pub(super) fn shine(&mut self, pos: Vec2, size: Vec2, alpha: f32) {
        for _ in 0..self.count(2) {
            let r = &mut self.rng;
            let mut p = Particle::new(
                Sprite::Slice,
                pos + vec2(r.range(-0.5, 0.5), r.range(-0.5, 0.5)) * size,
                16.,
                0.5,
                WHITE.with_alpha(alpha),
            );
            p.angle = r.angle();
            p.spin = TAU;
            p.gravity = 500.;
            p.drag = 0.9;
            self.pool.emit(Layer::General, p);
        }
    }
    fn smoke(&mut self, layer: Layer, pos: Vec2, v: Vec2, size: f32, color: Color, age: f32) {
        let r = &mut self.rng;
        let mut p = Particle::new(Sprite::Smoke, pos, size, r.range(0.5, 1.), color);
        p.vel = v + r.dir() * 50.;
        p.gravity = r.range(-500., 0.);
        p.drag = 0.7;
        p.age = age;
        self.pool.emit(layer, p);
    }
    pub(super) fn skid(&mut self, pos: Vec2, dir: f32, speed: f32, alpha: f32) {
        for _ in 0..self.steps {
            let size = self.rng.range(24., 36.);
            self.smoke(
                Layer::General,
                pos + vec2(-dir * 6., 12.),
                vec2(-dir * 100. * speed, -50.),
                size,
                Color([0.75, 0.75, 0.75, alpha]),
                0.,
            );
        }
    }
    pub(super) fn trail(&mut self, shot: &Projectile, tint: Color) {
        if self.paused {
            return;
        }
        let smoke = shot.weapon == 3;
        let period = if smoke { 2 } else { 1 };
        let end = Vec2::from_array(shot.position);
        let mut count = self.count(period);
        if let Some((id, start, gap)) = shot.trail_gap {
            let old = self.seen.insert(id, (start, self.tick));
            if old.is_none_or(|(prev, _)| prev != start) {
                count = count.max(u64::from(gap) / period);
            }
        }
        if count == 0 {
            return;
        }
        // Reconstruct from oldest to newest without crossing the first missing
        // sample (a portal or the start of this projectile's ballistic leg).
        let history = shot.trail.iter().take_while(|p| p.is_some()).count();
        for i in (0..count).rev() {
            let age = (i * period + self.tick % period) as f32
                + self.remainder.as_secs_f32() / EMISSION_INTERVAL;
            let t = age / if smoke { 3. } else { 0.7 };
            let k = t.floor() as usize;
            if k > history {
                continue;
            }
            let point = |j: usize| {
                if j == 0 {
                    Some(end)
                } else {
                    shot.trail
                        .get(j - 1)
                        .copied()
                        .flatten()
                        .map(Vec2::from_array)
                }
            };
            let Some(a) = point(k) else { continue };
            let pos = a.lerp(point(k + 1).unwrap_or(a), t.fract());
            let age = age * EMISSION_INTERVAL;
            if smoke {
                let size = self.rng.range(12., 20.);
                self.smoke(
                    Layer::Trail,
                    pos,
                    shot.smoke_velocity.into(),
                    size,
                    tint,
                    age,
                );
            } else {
                let life = self.rng.range(0.25, 0.5);
                let mut p = Particle::new(Sprite::Ball, pos, 8., life, tint);
                p.age = age;
                self.pool.emit(Layer::Trail, p);
            }
        }
    }
    pub(super) fn draw(&self, r: &Renderer, view: View, layer: Layer) {
        for p in &self.pool.groups[layer as usize] {
            let age = p.age;
            let t = age / p.life;
            let mut angle = p.angle;
            let mut color = p.color;
            let pos = if p.sprite == Sprite::Star {
                angle += (p.life - age) * 2.;
                color.0[3] *= ((p.life - age) / 0.1).min(1.);
                p.pos + p.vel * (age / 0.15).min(1.)
            } else {
                if p.sprite == Sprite::Snow {
                    color.0[3] *= 1. - t;
                }
                if p.sprite == Sprite::Sparkle {
                    color.0[3] -= (color.0[3] - 0.2).max(0.) * t;
                }
                p.pos
            };
            let screen = view.screen(pos);
            let size = (p.size + (p.end - p.size) * t) * view.scale;
            if size < 0.25
                || (screen - view.half)
                    .abs()
                    .cmpgt(view.half + Vec2::splat(size))
                    .any()
            {
                continue;
            }
            let (tex, src) = p.sprite.texture(r);
            r.canvas
                .sprite(tex, src, screen, Vec2::splat(size), angle, false, color);
        }
    }
}
impl Renderer {
    pub(super) fn begin_effects(&mut self, c: &Client, s: &Snapshot, app: &App) {
        let now = c.game_now();
        let map = c.map.as_deref();
        self.fx.begin(
            now,
            c.effect_epoch(),
            map,
            s.get(6, 0).is_some_and(|g| g[1] & 4 != 0),
        );
        if c.effects.back().is_none_or(|e| e.serial <= self.fx.serial) {
            return;
        }
        for e in &c.effects {
            if e.serial <= self.fx.serial {
                continue;
            }
            self.fx.serial = e.serial;
            if e.kind == Effect::FREEZE_STARS && app.hud.cl_freeze_stars == 0 {
                continue;
            }
            let alpha = if e.player.is_some_and(|id| c.other_team(id)) {
                app.keys.camera.cl_show_others_alpha as f32 / 100.
            } else {
                1.
            };
            if alpha == 0. {
                continue;
            }
            let mut color = WHITE;
            if e.kind == 17
                && let Some(id) = e.player
            {
                if let Some(native) = self.blood7(s, id) {
                    color = native;
                } else if let Some([body, _]) = s.colors(id) {
                    color = skin::tint(body);
                } else {
                    color = self.tee_sheet(&s.skin(id)).blood;
                }
            }
            self.fx.event(
                e,
                now.saturating_duration_since(e.start).as_secs_f32(),
                map,
                color.with_alpha(alpha),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rivive::map::Document;
    use std::time::Duration;
    fn event(kind: i32) -> Effect {
        Effect {
            kind,
            position: [80., 100.],
            start: Instant::now(),
            player: None,
            serial: 1,
            value: 4,
        }
    }
    #[test]
    fn all_groups_share_slots_and_draw_newest_first() {
        let t = Instant::now();
        let mut sys = System::default();
        sys.begin(t, t, None, false);
        for i in 0..LIMIT - 1 {
            let p = Particle::new(Sprite::Ball, vec2(i as f32, 0.), 8., 0.125, WHITE);
            sys.pool.emit(Layer::Trail, p);
        }
        sys.event(&event(14), 0., None, WHITE);
        sys.event(&event(20), 0., None, WHITE);
        assert_eq!(sys.pool.len(), 8192);
        let trails = &sys.pool.groups[Layer::Trail as usize];
        assert_eq!(trails.front().unwrap().pos.x, 8190.);
        assert_eq!(trails.back().unwrap().pos.x, 0.);
        assert_eq!(sys.pool.groups[Layer::Explosion as usize].len(), 1);
        assert!(sys.pool.groups[Layer::General as usize].is_empty());
        assert_eq!(sys.pool.groups[Layer::Damage as usize].len(), 1);
        sys.begin(t + Duration::from_millis(125), t, None, false);
        assert_eq!(sys.pool.len(), LIMIT);
        sys.begin(t + Duration::from_millis(126), t, None, false);
        assert_eq!(sys.pool.len(), 1);
        sys.event(&event(17), 0., None, WHITE);
        assert_eq!(sys.pool.len(), 65);
    }

    #[test]
    fn frame_delta_and_shared_friction_phase() {
        let t = Instant::now();
        let mut sys = System::default();
        let mut p = Particle::new(Sprite::Smoke, Vec2::ZERO, 10., 5., WHITE);
        p.vel.x = 100.;
        p.drag = 0.5;
        p.gravity = 100.;
        p.spin = 4.;
        let layer = Layer::General as usize;
        sys.begin(t, t, None, false);
        sys.pool.emit(Layer::General, p);
        sys.begin(t + Duration::from_millis(50), t, None, false);
        let first = sys.pool.groups[layer][0];
        assert_eq!(first.pos, vec2(5., 0.25));
        assert_eq!(first.angle, 0.2);
        sys.pool.emit(Layer::General, p);
        sys.begin(t + Duration::from_millis(53), t, None, false);
        let second = sys.pool.groups[layer][0];
        assert!((second.pos.x - 0.15).abs() < 1e-6);
        assert!((second.vel.y - 0.15).abs() < 1e-6);
        assert_eq!(second.age, 0.003);
        sys.begin(t + Duration::from_millis(156), t, None, false);
        for p in &sys.pool.groups[layer] {
            assert!((p.vel.x - 12.5).abs() < 1e-5);
        }
        sys.begin(t + Duration::from_millis(2256), t, None, false);
        assert_eq!(sys.friction_fraction, 0.);
        assert!((sys.pool.groups[layer][0].vel.x - 12.5).abs() < 1e-5);
    }

    #[test]
    fn skid_is_general_and_paused_events_are_skipped() {
        let t = Instant::now();
        let mut sys = System::default();
        sys.begin(t, t, None, true);
        sys.event(&event(14), 0., None, WHITE);
        assert_eq!(sys.pool.len(), 0);
        sys.begin(t + Duration::from_millis(10), t, None, false);
        sys.skid(Vec2::ZERO, 1., 1., 1.);
        assert_eq!(
            sys.pool.groups[Layer::General as usize][0].sprite,
            Sprite::Smoke
        );
        assert!(sys.pool.groups[Layer::Trail as usize].is_empty());
    }

    #[test]
    fn emission_frequency_is_game_clock_based() {
        for fps in [30, 60, 144, 237, 2000] {
            let mut sys = System::default();
            let t = Instant::now();
            let mut emitted = [0; 3];
            for i in 0..=fps {
                let clock = t + Duration::from_secs_f64(i as f64 / fps as f64);
                sys.begin(clock, t, None, false);
                for (n, period) in emitted.iter_mut().zip([1, 2, 20]) {
                    *n += sys.count(period);
                }
            }
            assert_eq!(emitted, [100, 50, 5]);
        }
    }
    #[test]
    fn pause_seek_and_switch_clear_only_at_boundaries() {
        let t = Instant::now();
        let mut sys = System::default();
        sys.begin(t, t, None, false);
        sys.event(&event(Effect::AIR_JUMP), 0., None, WHITE);
        let later = t + Duration::from_secs(1);
        sys.begin(later, t, None, true);
        sys.begin(later, t, None, false);
        assert_eq!(sys.pool.groups[Layer::General as usize][0].age, 0.);
        sys.begin(later + Duration::from_millis(20), t, None, false);
        assert!(sys.pool.groups[Layer::General as usize][0].pos.y < 116.);
        sys.begin(t, t, None, false);
        assert_eq!(sys.pool.len(), 0);
        sys.event(&event(14), 0., None, WHITE);
        sys.serial = 9;
        sys.begin(later, later, None, false);
        assert_eq!(sys.pool.len(), 0);
        assert_eq!(sys.serial, 0);
    }
    #[test]
    fn burst_sizes_and_expiration() {
        let mut sys = System::default();
        let t = Instant::now();
        sys.begin(t, t, None, false);
        for (kind, count) in [
            (14, 25),
            (15, 32),
            (16, 1),
            (17, 64),
            (20, 1),
            (Effect::FINISH, 64),
            (Effect::BIRTHDAY, 64),
            (Effect::AIR_JUMP, 2),
            (Effect::FREEZE_STARS, 4),
        ] {
            sys.pool = Pool::default();
            sys.event(&event(kind), 0., None, WHITE);
            assert_eq!(
                sys.pool.groups.iter().map(|g| g.len()).sum::<usize>(),
                count
            );
            sys.event(&event(kind), 1.4, None, WHITE);
            assert_eq!(
                sys.pool.groups.iter().map(|g| g.len()).sum::<usize>(),
                count
            );
        }
        for _ in 0..130 {
            sys.event(&event(17), 0., None, WHITE);
        }
        assert_eq!(sys.pool.len(), LIMIT);
        sys.begin(t + Duration::from_secs(2), t, None, false);
        assert_eq!(sys.pool.len(), 0);
    }
    #[test]
    fn rebound_and_wall_smoke() -> Result<()> {
        let map = Map::read(&Document::new(24, 16)?.playtest()?)?;
        assert_eq!(outside(Some(&map), vec2(31., 80.)), vec2(32., 80.));
        let mut p = Particle::new(Sprite::Smoke, vec2(35., 80.), 32., 0.5, WHITE);
        let mut rng = Random::default();
        p.vel.x = -500.;
        p.gravity = 500.;
        p.drag = 0.7;
        assert!(p.step(Some(&map), &mut rng, 0.01, 0));
        assert!(p.vel.x > 0. && p.vel.y > 0.);
        assert_eq!(p.pos.x, 35.);
        let speed = p.vel.x;
        p.step(Some(&map), &mut rng, 0.04, 1);
        assert!((p.vel.x - speed * 0.7).abs() < 0.001);
        p.sprite = Sprite::Snow;
        p.pos.x = 35.;
        p.vel.x = -500.;
        p.step(Some(&map), &mut rng, 0.01, 0);
        assert!(p.pos.x < 32.);
        Ok(())
    }
    #[test]
    fn projectile_streams_do_not_bridge_portals() {
        let t = Instant::now();
        let mut sys = System::default();
        sys.begin(t, t, None, false);
        sys.begin(t + Duration::from_millis(50), t, None, false);
        let mut shot = Projectile {
            owner: None,
            predicted: true,
            position: [500., 200.],
            weapon: 1,
            trail: [None; 6],
            angle: 0.,
            smoke_velocity: [-1., 0.],
            trail_gap: None,
        };
        shot.trail[1] = Some([10., 10.]); // before the portal
        sys.trail(&shot, WHITE);
        assert_eq!(sys.pool.groups[Layer::Trail as usize].len(), 1);
        assert_eq!(
            sys.pool.groups[Layer::Trail as usize][0].pos,
            vec2(500., 200.)
        );
        shot.weapon = 3;
        shot.trail = [Some([470., 200.]); 6];
        sys.trail(&shot, WHITE);
        assert_eq!(sys.pool.groups[Layer::Trail as usize].len(), 3);
        assert!(
            sys.pool.groups[Layer::Trail as usize]
                .iter()
                .take(2)
                .all(|p| p.sprite == Sprite::Smoke && p.pos.x >= 470. && p.pos.x <= 500.)
        );
        sys.begin(t + Duration::from_micros(53_500), t, None, false);
        shot.trail_gap = Some((5, 23, 12));
        sys.trail(&shot, WHITE);
        assert_eq!(sys.pool.groups[Layer::Trail as usize].len(), 9);
        let trails = &sys.pool.groups[Layer::Trail as usize];
        assert!((trails[0].age - 0.0135).abs() < 1e-6);
        assert!((trails[5].age - 0.1135).abs() < 1e-6);
        sys.trail(&shot, WHITE);
        assert_eq!(
            sys.pool.groups[Layer::Trail as usize].len(),
            9,
            "duplicate reconstruction"
        );
    }
}
