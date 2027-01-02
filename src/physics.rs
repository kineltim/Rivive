//! Subset of gamecore.cpp and collision.cpp. Reconstruct the character from
//! the server's reckoning tick without modifying the delta base.
use crate::{Input, codec::Reader, map::Map};
use anyhow::Result;
mod contacts;
use contacts::Contacts;
mod entities;
mod ninja;
mod prediction_options;
mod preinput;
pub use prediction_options::PredictionOptions;
mod projectile;
pub(crate) use projectile::WeaponCue;
#[cfg(test)]
mod reference;
pub(crate) use preinput::{PREINPUT, PreInputs};
pub use projectile::{BeamFrame, Projectile};
mod zones;
pub use zones::ZoneSettings;
mod switches;
use switches::Switches;
mod tiles;
mod world;
use tiles::*;
use world::Peer;
pub(crate) use world::Prediction;

#[derive(Clone, Debug)]
pub struct HookPath {
    /// Final part can still intercept a tee, but cannot attach to a wall.
    pub tip: Option<[[f32; 2]; 2]>,
    pub uncertain: bool,
    pub segments: Vec<[[f32; 2]; 2]>,
    pub end: [f32; 2],
    pub attached: bool,
    pub player: Option<i32>,
}

pub(crate) struct Tuning([f32; 47]);
impl Default for Tuning {
    fn default() -> Self {
        Self([
            10., 2., 0.5, 13.2, 12., 5., 1.5, 0.95, 380., 80., 3., 15., 0.5, 550., 2000., 1.4,
            1.25, 2200., 2., 1.25, 2750., 0.8, 0.2, 7., 1000., 2., 800., 150., 1000., 0., 5., 1.,
            1., 400., 10., 6., 1., 1.25, 125., 125., 500., 500., 800., 800., 320., 0., 0.,
        ])
    }
}
impl Tuning {
    pub(crate) fn parameters(&self) -> impl Iterator<Item = (&'static str, f32, f32)> + '_ {
        let defaults = Tuning::default();
        zones::NAMES
            .into_iter()
            .enumerate()
            .map(move |(i, name)| (name, self.0[i], defaults.0[i]))
    }
    fn ramp(&self, speed: f32) -> f32 {
        let t = &self.0;
        if speed <= t[13] || t[14] <= 0. || t[15] <= 0. {
            1.
        } else {
            t[15].powf((t[13] - speed) / t[14]).clamp(0.001, 1.)
        }
    }
    pub(crate) fn hud_speed(&self, x: f32, y: f32) -> [f32; 2] {
        let scale = 50. / 256.;
        let vx = x * scale;
        let vy = y * scale;
        let ramp = self.ramp(vx.hypot(vy));
        [
            if x.abs() <= 1. { 0. } else { vx * ramp / 32. },
            if y.abs() <= 128. { 0. } else { vy / 32. },
        ]
    }
    pub(crate) fn demo_values(&self) -> [i32; 47] {
        self.0.map(|v| (v * 100.).round() as i32)
    }
    pub(crate) fn demo_message(&self, seven: bool) -> crate::codec::Message {
        self.demo_values()
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !seven || *i != 30)
            .fold(crate::codec::Message::game(6), |m, (_, v)| m.int(v))
    }
    pub(crate) fn message(&self) -> crate::codec::Message {
        self.demo_message(false)
    }
    pub fn parse(mut r: Reader<'_>) -> Result<Self> {
        let mut tune = Self::default();
        tune.0[33] = 0.; // old servers omit jetpack strength
        for v in &mut tune.0 {
            if r.0.is_empty() {
                break;
            }
            *v = r.int()? as f32 / 100.;
        }
        Ok(tune)
    }
    /// Simulate a newly launched hook against the map, with a stationary tee.
    /// Use the same tick rounding and tile rules as movement prediction.
    #[cfg(test)]
    fn hook_preview(
        &self,
        map: &Map,
        origin: [i32; 2],
        target: [i32; 2],
        me: Peer,
        peers: &[Peer],
    ) -> Option<([f32; 2], bool)> {
        self.hook_path(map, origin, target, me, peers)
            .map(|p| (p.end, p.attached))
    }
    fn hook_path(
        &self,
        map: &Map,
        origin: [i32; 2],
        target: [i32; 2],
        me: Peer,
        peers: &[Peer],
    ) -> Option<HookPath> {
        if self.0[8] < 42. || self.0[9] <= 0. {
            return None;
        }
        let origin = origin.map(|v| v as f32);
        let mut hook = Hook {
            state: IDLE,
            pos: origin,
            dir: [0.; 2],
            player: -1,
            tick: 0,
            base: None,
            portal: None,
        };
        let input = Input {
            hook: true,
            target,
            ..Default::default()
        };
        let mut segments = Vec::new();
        let mut segment_start = origin;
        for _ in 0..250 {
            let end = hook
                .step::<true>(map, self, Peer { pos: origin, ..me }, Some(input), peers)
                .0
                .map(f32::round);
            hook.quantize();
            if let Some([entry, exit]) = hook.portal {
                segments.push([segment_start, entry]);
                segment_start = exit;
            }
            if hook.state != FLYING {
                let uncertain = hook.state == UNKNOWN_EXIT;
                let retracted = hook.state == RETRACT && hook.pos != end;
                let solid_end = if retracted { hook.pos } else { end };
                segments.push([segment_start, solid_end]);
                return Some(HookPath {
                    tip: (retracted && hook.base.is_none()).then_some([solid_end, end]),
                    uncertain,
                    segments,
                    end,
                    attached: hook.state == ATTACHED || hook.player >= 0,
                    player: (hook.player >= 0).then_some(hook.player),
                });
            }
        }
        // The original client caps the preview at five seconds of flight.
        let end = if segments.is_empty() {
            let end = std::array::from_fn(|i| origin[i] + hook.dir[i] * self.0[8]);
            segments.push([origin, end]);
            end
        } else {
            segments.last()?[1]
        };
        Some(HookPath {
            segments,
            end,
            attached: false,
            player: (hook.player >= 0).then_some(hook.player),
            tip: None,
            uncertain: true,
        })
    }
}

fn solid(map: &Map, x: f32, y: f32) -> bool {
    let tx = (x.round() as i32 / 32).clamp(0, map.width as i32 - 1);
    let ty = (y.round() as i32 / 32).clamp(0, map.height as i32 - 1);
    matches!(map.tile(tx, ty), 1 | 3)
}
fn hits(map: &Map, x: f32, y: f32) -> bool {
    solid(map, x - 14., y - 14.)
        || solid(map, x + 14., y - 14.)
        || solid(map, x - 14., y + 14.)
        || solid(map, x + 14., y + 14.)
}

const IDLE: i32 = 0;
const RETRACT: i32 = 1;
const FLYING: i32 = 4;
const ATTACHED: i32 = 5;

struct Hook {
    state: i32,
    pos: [f32; 2],
    dir: [f32; 2],
    player: i32,
    tick: i32,
    base: Option<[f32; 2]>,
    portal: Option<[[f32; 2]; 2]>,
}

// Check both game and front layers. The older through tile is one cell
// before the wall. Directional tiles use the rotation bits of the tile.
fn hook_hit(map: &Map, [x, y]: [f32; 2], [dx, dy]: [f32; 2]) -> Option<i32> {
    let tx = (x.round() as i32 / 32).clamp(0, map.width as i32 - 1);
    let ty = (y.round() as i32 / 32).clamp(0, map.height as i32 - 1);
    let i = map.index(tx, ty)?;
    let tile = map.tiles[i];
    let flags = map.flags.get(i).copied().unwrap_or(0);
    let [front, rotation, ..] = map.front.get(i).copied().unwrap_or_default();
    let along = |rot| match rot {
        0 => -dy,
        8 => dx,
        3 => dy,
        11 => -dx,
        _ => 0.,
    };
    if matches!(tile, 1 | 3) {
        if matches!(front, 5 | 66) || (front == 67 && along(rotation) > 0.) {
            return None;
        }
        let (ox, oy) = if dx.abs() > dy.abs() {
            (tx - dx.signum() as i32, ty)
        } else {
            (tx, ty - dy.signum() as i32)
        };
        if let Some(j) = map.index(ox, oy)
            && (map.tiles[j] == 6 || map.front.get(j).is_some_and(|t| t[0] == 6))
        {
            return None;
        }
        return Some(if tile == 1 { ATTACHED } else { RETRACT });
    }
    if tile == 66
        || front == 66
        || (tile == 67 && along(flags) < 0.)
        || (front == 67 && along(rotation) < 0.)
    {
        return Some(RETRACT);
    }
    None
}

// All hook tile rules, including teleporters, are constant inside a cell
// for a fixed direction. Each coordinate of a flight step is monotone, so
// once a sample leaves the cell it cannot return. Search the original sample
// indices to preserve rounding at corners and the exact first hit position.
fn next_preview_sample(
    map: &Map,
    sample: impl Fn(usize) -> [f32; 2],
    current: usize,
    steps: usize,
    cell: usize,
) -> usize {
    let mut lo = current + 1;
    let mut hi = steps + 1;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let [x, y] = sample(mid);
        if index(map, x, y) == cell {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

// Preview-only terminal state. The live core must wait for the server to
// choose a random teleporter exit instead of guessing its destination.
const UNKNOWN_EXIT: i32 = -2;
impl Hook {
    fn aim_direction(input: Input) -> [f32; 2] {
        let [x, y] = input.target.map(|v| v as f32);
        let len = x.hypot(y);
        if len > 0. {
            [x / len, y / len]
        } else {
            [0., -1.]
        }
    }

    fn quantize(&mut self) {
        self.pos = self.pos.map(f32::round);
        self.dir = self.dir.map(|v| (v * 256.).round() / 256.);
    }
    // Return the ray endpoint for the preview. At maximum reach the core
    // starts retracting without moving the hook to that endpoint.
    fn step<const PREVIEW: bool>(
        &mut self,
        map: &Map,
        tune: &Tuning,
        me: Peer,
        input: Option<Input>,
        peers: &[Peer],
    ) -> ([f32; 2], bool) {
        // A hook that reached its length limit also retracts, silently.
        let mut hit_nohook = false;
        self.portal = None;
        let origin = me.pos;
        if let Some(i) = input {
            if !i.hook {
                self.pos = origin;
                self.state = IDLE;
                self.player = -1;
                return (origin, false);
            }
            if self.state == IDLE {
                self.dir = Self::aim_direction(i);
                self.pos = std::array::from_fn(|k| origin[k] + self.dir[k] * 42.);
                self.player = -1;
                self.state = FLYING;
                self.base = None;
                self.tick = (50. * (1.25 - tune.0[37])) as i32;
            }
        }
        match self.state {
            1 | 2 => self.state += 1,
            3 => self.state = -1,
            FLYING => {
                let speed = tune.0[9];
                let base = self.base.unwrap_or(origin);
                let mut end: [f32; 2] = std::array::from_fn(|k| self.pos[k] + self.dir[k] * speed);
                let distance = (end[0] - base[0]).hypot(end[1] - base[1]);
                let too_far = distance > tune.0[8] && distance > 0.;
                if too_far {
                    self.state = RETRACT;
                    end = std::array::from_fn(|k| {
                        base[k] + (end[k] - base[k]) * tune.0[8].max(0.) / distance
                    });
                }
                let delta: [f32; 2] = std::array::from_fn(|k| end[k] - self.pos[k]);
                let steps = (delta[0].hypot(delta[1]) + 1.).clamp(1., 2048.) as usize;
                let mut exit = None;
                let sample = |i: usize| {
                    let t = i as f32 / steps as f32;
                    std::array::from_fn(|k| self.pos[k] + delta[k] * t)
                };
                let mut i = 0;
                while i <= steps {
                    let p = sample(i);
                    let cell = index(map, p[0], p[1]);
                    if let Some(&[number, 15]) = map.tele.get(cell) {
                        let dest = if PREVIEW {
                            map.exit(number, 27)
                        } else {
                            map.hook_exits.get(&number).copied()
                        };
                        if let Some(dest) = dest {
                            exit = Some(dest);
                            end = p;
                            break;
                        }
                        if PREVIEW && !too_far && map.exits.contains_key(&(number, 27)) {
                            self.state = UNKNOWN_EXIT;
                            end = p;
                            break;
                        }
                    }
                    if let Some(state) = hook_hit(map, p, delta) {
                        if self.state == FLYING {
                            self.state = state;
                            hit_nohook = state == RETRACT;
                        }
                        end = p;
                        break;
                    }
                    i = if PREVIEW {
                        next_preview_sample(map, sample, i, steps, cell)
                    } else {
                        i + 1
                    };
                }
                // In the preview a tee changes only the color. Continue tracing
                // the same ray through the map, including portals and the tip.
                let hit = if (!PREVIEW || self.player < 0) && (!too_far || self.base.is_none()) {
                    me.intercept(peers, tune, self.pos, end)
                } else {
                    None
                };
                if PREVIEW && let Some(peer) = hit {
                    self.player = peer.id;
                }
                if let Some(peer) = hit.filter(|_| !PREVIEW) {
                    self.state = ATTACHED;
                    self.player = peer.id;
                    self.pos = peer.pos;
                } else if let Some(dest) = exit
                    && self.state == FLYING
                {
                    if let Some(i) = input {
                        self.dir = Self::aim_direction(i);
                    }
                    self.pos = std::array::from_fn(|k| dest[k] + self.dir[k] * 42.);
                    self.base = Some(self.pos);
                    self.portal = Some([end.map(f32::round), dest]);
                } else if !too_far {
                    // The drag impulse uses the unrounded collision point.
                    // Exceeding maximum reach leaves the last flying position intact.
                    self.pos = end;
                } else {
                    return (end, false);
                }
            }
            _ => {}
        }
        if !PREVIEW && self.state == ATTACHED && self.player >= 0 && !peers.is_empty() {
            if me.flags & (ENDLESS_HOOK | SUPER) != 0 {
                self.tick = 0;
            }
            self.tick = self.tick.saturating_add(1);
            if let Some(peer) = peers
                .iter()
                .find(|p| p.id == self.player && me.can_keep_hook(**p))
                && self.tick <= 60
            {
                self.pos = peer.pos;
            } else {
                self.player = -1;
                self.state = -1;
                self.pos = origin;
            }
        }
        (self.pos, hit_nohook && self.state == RETRACT)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub position: [i32; 2],
    /// Horizontal velocity in the same fixed-point units as CHARACTER.VelX.
    pub velocity_x: i32,
    pub hook: Option<[f32; 2]>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WallJump {
    Ready,
    Colliding,
    Spent,
}

pub(crate) struct Body {
    id: i32,
    team: i32,
    flags: i32,
    tick: i32,
    weapon: i32,
    before_ninja: Option<i32>,
    ninja_start: Option<i32>,
    jumps: i32,
    total: i32,
    freeze_end: i32,
    freeze_start: i32,
    just_thawed: bool,
    predict_freeze: bool,
    move_in_freeze: bool,
    previous_tile_pos: Option<[f32; 2]>,
    zone_override: Option<u8>,
    checkpoint: u8,
    refill: bool,
    wall_jump: WallJump,
    pub x: f32,
    pub y: f32,
    vx: f32,
    vy: f32,
    direction: i32,
    jumped: i32,
    hook: Hook,
}
impl Body {
    pub fn read(c: &[i32]) -> Self {
        Self {
            id: 0,
            team: 0,
            flags: 0,
            tick: 0,
            weapon: c[19],
            before_ninja: None,
            ninja_start: None,
            jumps: 2,
            total: 0,
            freeze_end: 0,
            freeze_start: i32::MIN,
            just_thawed: false,
            predict_freeze: true,
            move_in_freeze: false,
            previous_tile_pos: None,
            zone_override: None,
            checkpoint: 0,
            refill: false,
            wall_jump: WallJump::Ready,
            x: c[1] as f32,
            y: c[2] as f32,
            vx: c[3] as f32 / 256.,
            vy: c[4] as f32 / 256.,
            direction: c[6].signum(),
            jumped: c[7],
            hook: Hook {
                state: c[9],
                pos: [c[11] as f32, c[12] as f32],
                dir: [c[13] as f32 / 256., c[14] as f32 / 256.],
                player: c[8],
                tick: c[10],
                base: None,
                portal: None,
            },
        }
    }
    pub(crate) fn reckon(&mut self, tick: i32, base: i32, map: &Map, tune: &Tuning) {
        let age = tick.saturating_sub(base);
        if base > 0 && (1..=150).contains(&age) {
            for _ in 0..age {
                self.step(map, tune, None, &[]);
            }
        }
    }
    pub fn pose(&self) -> Pose {
        Pose {
            position: [self.x as i32, self.y as i32],
            velocity_x: (self.vx * 256.).round() as i32,
            hook: (self.hook.state > 0).then_some(self.hook.pos),
        }
    }
    fn step(&mut self, map: &Map, tune: &Tuning, input: Option<Input>, peers: &[Peer]) {
        let mut switches = Switches::default();
        self.prepare(map, tune, input, peers);
        self.forces(peers, tune);
        self.move_body(map, tune, input, peers, &mut switches, None);
    }
    fn prepare(&mut self, map: &Map, tune: &Tuning, input: Option<Input>, peers: &[Peer]) -> bool {
        let start = self.peer();
        let input = input.map(|i| self.filter_input(i));
        let jumps = self.jumps;
        let t = &tune.0;
        let grounded =
            solid(map, self.x - 14., self.y + 19.) || solid(map, self.x + 14., self.y + 19.);
        let (speed, accel, friction) = if grounded {
            (t[0], t[1], t[2])
        } else {
            (t[5], t[6], t[7])
        };
        self.vy += t[12];
        if let Some(i) = input {
            self.direction = i.direction.signum();
            if !i.jump {
                self.jumped &= !1;
            } else if self.jumped & 1 == 0 {
                if grounded && jumps != 0 {
                    self.vy = -t[3];
                    self.jumped |= if jumps > 1 { 1 } else { 3 };
                    self.total = 0;
                } else if self.jumped & 2 == 0 && (jumps > 0 || self.flags & (SUPER | 16) != 0) {
                    self.vy = -t[4];
                    self.jumped |= 3;
                    self.total += 1;
                }
            }
        }
        if grounded {
            self.jumped &= !2;
            self.total = 0;
        }
        let d = self.direction as f32;
        if d == 0. {
            self.vx *= friction;
        } else if d * self.vx < speed {
            self.vx = d * (d * self.vx + accel).min(speed);
        }
        let (_, hit_nohook) = self.hook.step::<false>(map, tune, start, input, peers);
        if self.hook.state == ATTACHED && self.hook.player == -1 {
            let [hx, hy] = self.hook.pos;
            let (dx, dy) = (hx - self.x, hy - self.y);
            let len = dx.hypot(dy);
            if len > 46. {
                let vx = self.vx + dx / len * t[10] * if dx * d > 0. { 0.95 } else { 0.75 };
                let vy = self.vy + dy / len * t[10] * if dy > 0. { 0.3 } else { 1. };
                if vx.hypot(vy) < t[11].max(self.vx.hypot(self.vy)) {
                    self.vx = vx;
                    self.vy = vy;
                }
            }
        }
        hit_nohook
    }
    fn move_body(
        &mut self,
        map: &Map,
        tune: &Tuning,
        input: Option<Input>,
        peers: &[Peer],
        switches: &mut Switches,
        dash: Option<ninja::Dash>,
    ) {
        let t = &tune.0;
        if let Some(dash) = dash {
            self.dash(dash, map, tune);
        }
        let input = input.map(|i| self.filter_input(i));
        if let Some(i) = input
            && i.fire & 1 != 0
            && self.weapon == 1
            && self.flags & JETPACK != 0
        {
            let [x, y] = i.target.map(|v| v as f32);
            let d = x.hypot(y);
            if d > 0. {
                let f = t[33] / 100. / 6.11;
                self.vx -= x / d * f;
                self.vy -= y / d * f;
            }
        }
        if !peers.is_empty() || input.is_some() {
            self.jumps_after_tick();
            if let Some(&boost) = map.speedup.get(index(map, self.x, self.y)) {
                self.speedup(boost, tune);
            }
            // DDRacePostCoreTick visits the previous movement segment before
            // TickDeferred moves the tee. Entering freeze still allows this tick's input.
            let from = self.previous_tile_pos.unwrap_or([self.x, self.y]);
            self.race_tiles(map, from, switches);
            self.previous_tile_pos = Some([self.x, self.y]);
        }
        let start = self.peer();
        self.restrict(map, switches);
        let speed = self.vx.hypot(self.vy) * 50.;
        let ramp = tune.ramp(speed);
        self.vx = (self.vx * ramp).clamp(-100., 100.);
        self.vy = self.vy.clamp(-100., 100.);
        let old_vx = self.vx;
        self.move_box(map, tune);
        // CCharacterCore::Move: only horizontal motion rearms a wall jump.
        // Pushing into the same wall every tick is still one contact.
        if self.vx.abs() >= 0.001 {
            self.wall_jump = WallJump::Ready;
        } else if self.wall_jump != WallJump::Spent {
            self.wall_jump = if old_vx != 0. {
                WallJump::Colliding
            } else {
                WallJump::Ready
            };
        }
        self.collide_path(start, peers, tune);
        self.hook.quantize();
        self.x = self.x.round();
        self.y = self.y.round();
        self.vx = (self.vx / ramp * 256.).round() / 256.;
        self.vy = (self.vy * 256.).round() / 256.;
    }
    fn move_box(&mut self, map: &Map, tune: &Tuning) {
        let t = &tune.0;
        let steps = self.vx.hypot(self.vy) as usize + 1;
        for _ in 0..steps {
            let nx = self.x + self.vx / steps as f32;
            let ny = self.y + self.vy / steps as f32;
            if hits(map, nx, ny) {
                let hit_y = hits(map, self.x, ny);
                let hit_x = hits(map, nx, self.y);
                if hit_x || !hit_y {
                    self.vx *= -t[45].clamp(-1., 1.);
                } else {
                    self.x = nx;
                }
                if hit_y || !hit_x {
                    if self.vy > 0. && t[46] > 0. {
                        self.jumped = 0;
                        self.total = 0;
                    }
                    self.vy *= -t[46].clamp(-1., 1.);
                } else {
                    self.y = ny;
                }
                if self.vx == 0. && self.vy == 0. {
                    break;
                }
            } else {
                self.x = nx;
                self.y = ny;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hook_flight_grab_release_and_retraction() {
        let mut map = Map {
            width: 20,
            height: 1,
            tiles: vec![0; 20],
            ..Default::default()
        };
        map.tiles[7] = 1;
        let mut tune = Tuning::default();
        tune.0[12] = 0.;
        let mut c = [0; 22];
        c[1] = 48;
        c[2] = 16;
        let mut b = Body::read(&c);
        let fire = Input {
            hook: true,
            target: [1, 0],
            ..Default::default()
        };
        b.step(&map, &tune, Some(fire), &[]);
        assert_eq!(b.pose().hook, Some([170., 16.]));
        b.step(&map, &tune, Some(fire), &[]);
        assert_eq!(b.pose().hook, Some([224., 16.]));
        assert_eq!(b.hook.state, ATTACHED);
        assert!(b.vx > 0.);
        b.step(&map, &tune, Some(Input::default()), &[]);
        assert_eq!(b.pose().hook, None);
        for wall in [3, 0] {
            map.tiles[7] = wall;
            let mut b = Body::read(&c);
            for _ in 0..12 {
                b.step(&map, &tune, Some(fire), &[]);
            }
            assert_eq!(b.pose().hook, None);
            assert_eq!(b.x, 48.);
            assert_eq!(b.hook.state, -1);
        }
    }

    #[test]
    fn preview_visits_first_sample_of_every_cell() {
        let map = Map {
            width: 23,
            height: 17,
            ..Default::default()
        };
        for start in [[-80., 16.], [31.5, 95.5], [320., 256.], [800., 544.]] {
            for dx in [-800., -80., -0.5, 0., 0.5, 80., 800.] {
                for dy in [-800., -80., 0., 80., 800.] {
                    for steps in [1, 17, 81, 2048] {
                        let sample = |i| {
                            let t = i as f32 / steps as f32;
                            [start[0] + dx * t, start[1] + dy * t]
                        };
                        let cell = |i| {
                            let [x, y] = sample(i);
                            index(&map, x, y)
                        };
                        let mut next = 0;
                        for i in 0..=steps {
                            if i == 0 || cell(i) != cell(i - 1) {
                                assert_eq!(next, i);
                                next = next_preview_sample(&map, sample, i, steps, cell(i));
                            }
                        }
                        assert_eq!(next, steps + 1);
                    }
                }
            }
        }
    }

    #[test]
    fn preview_obeys_nohook_and_tuning() {
        let mut map = Map {
            width: 20,
            height: 1,
            tiles: vec![0; 20],
            ..Default::default()
        };
        let mut tune = Tuning::default();
        for (tile, attached) in [(1, true), (3, false)] {
            map.tiles[7] = tile;
            assert_eq!(
                tune.hook_preview(&map, [48, 16], [100, 0], Peer::default(), &[]),
                Some(([224., 16.], attached))
            );
        }
        map.tiles[7] = 0;
        let miss = tune
            .hook_path(&map, [48, 16], [1, 0], Peer::default(), &[])
            .unwrap();
        assert_eq!(miss.tip, Some([[410., 16.], [428., 16.]]));
        assert_eq!(miss.segments.last().unwrap()[1], [410., 16.]);
        assert!(!miss.uncertain);
        tune.0[9] = 0.;
        assert!(
            tune.hook_preview(&map, [48, 16], [1, 0], Peer::default(), &[])
                .is_none()
        );
    }
    #[test]
    fn through_and_directional_tiles() {
        let mut map = Map {
            width: 3,
            height: 1,
            tiles: vec![6, 1, 0],
            front: vec![[0; 4]; 3],
            ..Default::default()
        };
        let pos = [48., 16.];
        assert_eq!(hook_hit(&map, pos, [1., 0.]), None);
        assert_eq!(hook_hit(&map, pos, [-1., 0.]), Some(ATTACHED));
        map.tiles[1] = 0;
        map.front[1] = [67, 8, 0, 0];
        assert_eq!(hook_hit(&map, pos, [1., 0.]), None);
        assert_eq!(hook_hit(&map, pos, [-1., 0.]), Some(RETRACT));
    }

    #[test]
    fn ground_air_and_collision() {
        let mut map = Map {
            width: 8,
            height: 8,
            tiles: vec![0; 64],
            ..Default::default()
        };
        map.tiles[48..].fill(1);
        for row in 0..6 {
            map.tiles[row * 8 + 6] = 3;
        }
        let mut c = [0; 22];
        c[1] = 80;
        c[2] = 177;
        let mut b = Body::read(&c);
        let tune = Tuning::default();
        let right = Input {
            direction: 1,
            ..Default::default()
        };
        b.step(&map, &tune, Some(right), &[]);
        assert_eq!((b.x, b.y), (82., 177.));
        for _ in 0..40 {
            b.step(&map, &tune, Some(right), &[]);
        }
        assert_eq!(b.x, 177.);
        let jump = Input {
            jump: true,
            ..Default::default()
        };
        b.step(&map, &tune, Some(jump), &[]);
        assert_eq!(b.y, 164.);
        b.step(&map, &tune, Some(jump), &[]);
        assert!(b.vy > -13.);
        b.step(&map, &tune, Some(Input::default()), &[]);
        b.step(&map, &tune, Some(jump), &[]);
        assert_eq!(b.vy, -12.);
        for _ in 0..70 {
            b.step(&map, &tune, None, &[]);
        }
        assert_eq!(b.y, 177.);
    }
}

#[cfg(test)]
mod race_tests {
    use super::*;
    fn setup() -> (Map, Tuning, Body) {
        let map = Map {
            width: 24,
            height: 8,
            tiles: vec![0; 192],
            ..Default::default()
        };
        let mut c = [0; 22];
        c[1] = 48;
        c[2] = 80;
        c[8] = -1;
        c[19] = 1;
        let mut tune = Tuning::default();
        tune.0[12] = 0.;
        (map, tune, Body::read(&c))
    }
    const AIM: Input = Input {
        direction: 0,
        target: [100, 0],
        hook: true,
        jump: false,
        fire: 0,
        wanted_weapon: 0,
        next_weapon: 0,
        prev_weapon: 0,
        chatting: false,
        scoreboard: false,
        spec_cam: false,
        show_hook: false,
    };
    #[test]
    fn attached_hook_survives_disabled_drag_but_not_a_team_change() {
        for disable_by_flag in [false, true] {
            let (map, mut tune, mut tee) = setup();
            let mut peer = Peer {
                id: 1,
                pos: [155., 80.],
                hooked: -1,
                ..Default::default()
            };
            tee.step(&map, &tune, Some(AIM), &[peer]);
            assert_eq!(tee.hook.player, peer.id);
            assert!(tee.vx > 0.);
            tee.vx = 0.;
            if disable_by_flag {
                tee.flags |= NO_HOOK;
            } else {
                tune.0[32] = 0.;
            }
            peer.pos[0] += 10.;
            tee.step(&map, &tune, Some(AIM), &[peer]);
            assert_eq!(tee.hook.player, peer.id);
            assert_eq!(tee.hook.pos, peer.pos);
            assert_eq!(tee.vx, 0.);
            peer.team = 1;
            tee.step(&map, &tune, Some(AIM), &[peer]);
            assert_eq!(tee.hook.player, -1);
        }
    }
    #[test]
    fn hook_finds_nearest_compatible_tee_and_releases() {
        let (map, mut tune, mut b) = setup();
        let other = Peer {
            id: 1,
            pos: [155., 80.],
            hooked: -1,
            ..Default::default()
        };
        let near = Peer {
            id: 2,
            pos: [111., 85.],
            ..other
        };
        let peers = [other, near];
        let preview = |players: &[Peer]| {
            tune.hook_path(&map, [48, 80], [1, 0], b.peer(), players)
                .unwrap()
        };
        let empty = preview(&[]);
        let aimed = preview(&peers);
        assert_eq!(aimed.player, Some(near.id));
        assert_eq!(aimed.segments, empty.segments);
        assert_eq!(aimed.tip, empty.tip);
        assert_eq!(aimed.end, empty.end);
        b.step(&map, &tune, Some(AIM), &peers);
        assert_eq!(b.hook.player, 2);
        assert!(b.vx > 0.);
        b.hook.tick = 60;
        b.step(&map, &tune, Some(AIM), &peers);
        assert_eq!(b.hook.player, -1);
        for (flags, team, allowed) in [
            (SOLO, 0, false),
            (0, 1, false),
            (0, 0, true),
            (SUPER | SOLO, 1, true),
        ] {
            let peer = Peer {
                flags,
                team,
                ..other
            };
            let hit = tune
                .hook_preview(&map, [48, 80], [1, 0], b.peer(), &[peer])
                .unwrap();
            assert_eq!(hit.1, allowed);
            assert_eq!(hit.0, [428., 80.]);
        }
        tune.0[32] = 0.;
        assert!(
            !tune
                .hook_preview(&map, [48, 80], [1, 0], b.peer(), &peers)
                .unwrap()
                .1
        );
    }
    #[test]
    fn collision_sweep_and_incoming_hook_respect_team() {
        let (_, tune, mut b) = setup();
        let start = b.peer();
        b.x = 148.;
        let peer = Peer {
            id: 2,
            pos: [100., 80.],
            hooked: -1,
            ..Default::default()
        };
        b.collide_path(start, &[peer], &tune);
        assert_eq!(b.x, 72.);
        b.x = 48.;
        b.forces(
            &[Peer {
                hooked: 0,
                team: 1,
                ..peer
            }],
            &tune,
        );
        assert_eq!(b.vx, 0.);
        b.forces(&[Peer { hooked: 0, ..peer }], &tune);
        assert!(b.vx > 0.);
        b.x = 80.;
        b.vx = 0.;
        b.forces(&[peer], &tune);
        assert!(b.vx < 0.);
    }
    #[test]
    fn partial_freeze_allows_movement_without_bypassing_weapon_freeze() {
        let (_, _, mut b) = setup();
        b.load_race(&[0, 500, 2], 100);
        let input = Input {
            direction: 1,
            jump: true,
            fire: 1,
            ..AIM
        };
        let blocked = b.filter_input(input);
        assert!(blocked.direction == 0 && !blocked.jump && !blocked.hook && blocked.fire == 0);
        b.move_in_freeze = true;
        let partial = b.filter_input(input);
        assert!(partial.direction == 1 && partial.jump && partial.hook && partial.fire == 0);
    }
    #[test]
    fn freeze_keeps_momentum_and_gravity_then_releases() {
        let (map, mut tune, mut b) = setup();
        tune.0[12] = 0.5;
        let input = Input {
            jump: true,
            direction: -1,
            fire: 1,
            ..AIM
        };
        b.vx = 5.;
        b.load_race(&[JETPACK, 123, 2], 122);
        b.step(&map, &tune, Some(input), &[]);
        assert!(b.vx > 4. && b.vy == 0.5 && b.x > 48.);
        assert!(b.pose().hook.is_none());
        b.tick = 123;
        b.step(&map, &tune, Some(input), &[]);
        assert!(b.vy < 0. && b.pose().hook.is_some());
        b.load_race(&[1 << 20, 0], 123);
        let live = b.filter_input(input);
        assert!(!live.jump && live.direction == 0 && live.hook && live.fire == 1);
        b.load_race(&[0, -1], 123);
        assert!(!b.filter_input(input).hook);
    }
    #[test]
    fn speedup_limits_stoppers_and_elasticity() {
        let (mut map, mut tune, mut b) = setup();
        b.speedup([255, 37, 28, 0, 0, 0], &tune);
        assert_eq!(b.vx, 7.);
        b.speedup([3, 40, 29, 0, 0, 0], &tune);
        assert_eq!(b.vx, 8.);
        b.speedup([3, 15, 29, 0, 0, 0], &tune);
        assert_eq!(b.vx, 3.);
        map.front = vec![[0; 4]; 192];
        map.front[50] = [60, 11, 0, 0];
        b.restrict(&map, &Switches::default());
        assert_eq!(b.vx, 0.);
        map.front.clear();
        map.tiles[50] = 1;
        tune.0[45] = 0.5;
        b.vx = 10.;
        b.step(&map, &tune, Some(Input::default()), &[]);
        assert!(b.vx < -4. && b.x < 48.);
    }
    #[test]
    fn freeze_entry_preserves_input_until_post_core_tick() {
        let (mut map, tune, mut b) = setup();
        map.tiles[50] = 9;
        b.x = 62.;
        b.vx = 5.;
        let input = Input {
            direction: 1,
            ..Default::default()
        };
        b.tick = 100;
        b.step(&map, &tune, Some(input), &[]);
        assert!(b.x >= 64.);
        assert_eq!(b.freeze_end, 0);
        b.tick += 1;
        b.step(&map, &tune, Some(input), &[]);
        assert_eq!((b.direction, b.freeze_start), (1, 101));
        b.tick += 1;
        b.step(&map, &tune, Some(input), &[]);
        assert_eq!(b.direction, 0);
    }

    #[test]
    fn hook_portal_uses_aim_on_entry_tick() {
        let (mut map, tune, mut tee) = setup();
        map.tele = vec![[0, 0]; map.tiles.len()];
        map.tele[2 * 24 + 6] = [2, 15];
        map.tele[2 * 24 + 12] = [2, 27];
        map.index_exits();
        map.tiles[6 * 24 + 12] = 1;
        map.tiles[2 * 24 + 15] = 1;

        tee.step(&map, &tune, Some(AIM), &[]);
        assert_eq!(tee.hook.pos, [170., 80.]);
        assert_eq!(tee.hook.dir, [1., 0.]);

        let down = Input {
            target: [0, 100],
            ..AIM
        };
        tee.step(&map, &tune, Some(down), &[]);
        assert_eq!(tee.hook.portal, Some([[192., 80.], [400., 80.]]));
        assert_eq!(tee.hook.state, FLYING);
        assert_eq!(tee.hook.pos, [400., 122.]);
        assert_eq!(tee.hook.base, Some(tee.hook.pos));
        assert_eq!(tee.hook.dir, [0., 1.]);

        tee.step(&map, &tune, Some(AIM), &[]);
        assert_eq!(tee.hook.state, ATTACHED);
        assert_eq!(tee.hook.pos, [400., 192.]);
        assert_eq!(tee.hook.dir, [0., 1.]);
    }
    #[test]
    fn crossing_tiles_and_deterministic_portals() {
        let (mut map, tune, mut b) = setup();
        map.tiles[50] = 9;
        b.x = 130.;
        b.tick = 150;
        b.race_tiles(&map, [48., 80.], &mut Switches::default());
        assert_eq!(b.freeze_end, 300);
        map.tiles[52] = 11;
        map.tele = vec![[0, 0]; 192];
        map.tele[52] = [2, 10];
        map.tele[60] = [2, 27];
        map.index_exits();
        b.vx = 5.;
        b.race_tiles(&map, [129., 80.], &mut Switches::default());
        assert_eq!((b.x, b.vx, b.freeze_end), (400., 0., 0));
        map.tele[52] = [2, 15];
        map.tiles[63] = 1;
        assert_eq!(
            tune.hook_preview(&map, [48, 80], [1, 0], b.peer(), &[]),
            Some(([480., 80.], true))
        );
        let path = tune
            .hook_path(&map, [48, 80], [1, 0], b.peer(), &[])
            .unwrap();
        assert_eq!(path.segments.len(), 2);
        assert_eq!(path.segments[0][1], [128., 80.]);
        assert_eq!(path.segments[1], [[400., 80.], [480., 80.]]);
        map.tele[61] = [2, 27];
        map.index_exits();
        assert_eq!(map.exit(2, 27), None);
        let (_, _, mut tee) = setup();
        tee.step(&map, &tune, Some(AIM), &[]);
        assert_eq!(tee.hook.portal, Some([[128., 80.], [400., 80.]]));
        let path = tune
            .hook_path(&map, [48, 80], [1, 0], b.peer(), &[])
            .unwrap();
        assert!(path.uncertain);
        assert_eq!(path.segments, vec![[[48., 80.], [128., 80.]]]);
    }
    #[test]
    fn ninja_jetpack_uses_gun_thrust_but_real_ninja_does_not() {
        let (map, tune, mut b) = setup();
        b.weapon = 5;
        let flags = JETPACK | (3 << 14);
        b.load_race(&[flags, 0, 2], 100);
        assert_eq!(b.weapon, 1);
        b.step(
            &map,
            &tune,
            Some(Input {
                fire: 1,
                target: [100, 0],
                ..Default::default()
            }),
            &[],
        );
        assert!(b.vx < 0.);
        b.weapon = 5;
        b.load_race(&[flags | (1 << 19), 0, 2], 101);
        assert_eq!(b.weapon, 5);
    }
    #[test]
    fn front_wall_jump_needs_a_new_contact_to_rearm() {
        let (mut map, tune, mut tee) = setup();
        map.front = vec![[0; 4]; map.tiles.len()];
        for row in 0..8 {
            map.tiles[row * 24] = 1;
            map.front[row * 24 + 1][0] = 16;
        }
        tee.x = 46.;
        tee.vy = 2.;
        tee.jumped = 2;
        tee.total = 1;
        let toward = Input {
            direction: -1,
            ..Input::default()
        };
        tee.step(&map, &tune, Some(toward), &[]);
        tee.step(&map, &tune, Some(toward), &[]);
        assert_eq!((tee.jumped, tee.total), (1, 0));
        tee.step(&map, &tune, Some(toward), &[]);
        assert_eq!(tee.jumped, 0);
        // Spending the jump and falling along the same wall cannot refill it.
        tee.jumped = 2;
        tee.total = 1;
        tee.step(&map, &tune, Some(toward), &[]);
        assert_eq!((tee.jumped, tee.total), (2, 1));
        tee.step(
            &map,
            &tune,
            Some(Input {
                direction: 1,
                ..toward
            }),
            &[],
        );
        for _ in 0..5 {
            tee.step(&map, &tune, Some(toward), &[]);
        }
        assert_eq!((tee.jumped, tee.total), (0, 0));
    }
    #[test]
    fn multi_jump_refill_and_jetpack() {
        let (mut map, tune, mut b) = setup();
        b.load_race(&[JETPACK, 0, 3], 100);
        for n in 1..=3 {
            b.step(
                &map,
                &tune,
                Some(Input {
                    jump: true,
                    fire: 1,
                    ..Default::default()
                }),
                &[],
            );
            assert_eq!(b.total, n.min(2));
            b.step(&map, &tune, Some(Input::default()), &[]);
        }
        map.tiles.fill(32);
        b.step(
            &map,
            &tune,
            Some(Input {
                fire: 1,
                target: [1, 0],
                ..Default::default()
            }),
            &[],
        );
        assert_eq!(b.total, 0);
        assert!(b.vx < 0.);
    }
}
