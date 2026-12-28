//! Race-only recording is independent of normal demos, replays and ghost files.
use super::*;
use crate::{
    demo::{DemoHeader, Recorder},
    map::Map,
    physics::Body,
    snapshot::{CHARACTER, GAME_INFO_EX, PLAYER_INFO},
};
use std::fs;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum StartRule {
    Tiles,
    Flag(Option<[i32; 2]>),
    Disabled,
}

// GetGameInfo: the flag-start and race overrides appeared in different versions.
fn start_rule(
    info: &[i32],
    game_type: &str,
    stand: impl FnOnce() -> Option<[i32; 2]>,
) -> StartRule {
    const FASTCAP: i32 = 1 << 2;
    const RACE_TYPES: i32 = (1 << 1) | FASTCAP | (1 << 4) | (1 << 5);
    const FLAG_STARTS_RACE: i32 = 1 << 9;
    const RACE: i32 = 1 << 10;
    let flags = info.first().copied().unwrap_or_default();
    let version = info.get(1).copied().unwrap_or_default();
    let enabled = match version {
        ..=0 => game_type
            .as_bytes()
            .windows(7)
            .any(|s| s.eq_ignore_ascii_case(b"fastcap")),
        1 => flags & FASTCAP != 0,
        _ => flags & FLAG_STARTS_RACE != 0,
    };
    if !enabled {
        StartRule::Tiles
    } else if (version >= 3 && flags & RACE == 0) || (version == 2 && flags & RACE_TYPES == 0) {
        StartRule::Disabled
    } else {
        StartRule::Flag(stand())
    }
}

fn flag_stands(map: &Map) -> [Option<[i32; 2]>; 2] {
    let mut stands = [None; 2];
    for (i, &tile) in map.tiles.iter().enumerate() {
        // ENTITY_OFFSET (191) + ENTITY_FLAGSTAND_RED / BLUE (4 / 5).
        if matches!(tile, 195 | 196) {
            stands[usize::from(tile - 195)] = Some([
                (i % map.width) as i32 * 32 + 16,
                (i / map.width) as i32 * 32 + 16,
            ]);
            if stands.iter().all(Option::is_some) {
                break;
            }
        }
    }
    stands
}

#[derive(Default)]
pub(super) struct StartLine {
    last_server: Option<i32>,
    previous: Option<[i32; 2]>,
    on_start: bool,
}
impl StartLine {
    pub fn detect(
        &mut self,
        map: &Map,
        p: [i32; 2],
        tick: i32,
        server: Option<i32>,
        rule: StartRule,
    ) -> Option<i32> {
        let prev = self.previous.replace(p).unwrap_or(p);
        if let Some(start) = server {
            let changed = self.last_server.replace(start) != Some(start);
            return (changed && (0..50).contains(&tick.saturating_sub(start))).then_some(start);
        }
        self.last_server = None;
        match rule {
            StartRule::Disabled | StartRule::Flag(None) => return None,
            StartRule::Flag(Some([x, y])) => {
                let dx = x.abs_diff(p[0]);
                let dy = y.abs_diff(p[1]);
                let on = dx < 32 && dy < 32 && dx * dx + dy * dy < 32 * 32;
                let was = std::mem::replace(&mut self.on_start, on);
                return (on && !was).then_some(tick);
            }
            StartRule::Tiles => {}
        }
        let start = |x: i32, y: i32| {
            map.index(x.div_euclid(32), y.div_euclid(32))
                .is_some_and(|i| map.tiles[i] == 33 || map.front.get(i).is_some_and(|t| t[0] == 33))
        };
        let on = start(p[0], p[1]);
        let was = std::mem::replace(&mut self.on_start, on);
        if was {
            return None;
        }
        // Catch a thin start line between snapshots, without tracing a teleport
        // or a server correction across the entire map.
        let steps = prev[0].abs_diff(p[0]).max(prev[1].abs_diff(p[1]));
        let crossed = steps <= 512
            && (1..steps).any(|i| {
                let at =
                    |axis: usize| prev[axis] + (p[axis] - prev[axis]) * (i as i32) / (steps as i32);
                start(at(0), at(1))
            });
        (on || crossed).then_some(tick)
    }
}
pub(super) fn finish_time(text: &str, name: &str) -> Option<i32> {
    let v = text
        .strip_prefix(name)?
        .strip_prefix(" finished in: ")?
        .split_once(" second(s)")?
        .0;
    let number = |v: &str| {
        v.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| v.parse::<i32>().ok())
            .flatten()
    };
    let (minutes, seconds) = match v.trim().split_once(" minute(s) ") {
        Some((m, s)) => (number(m)?, s),
        None => (0, v.trim()),
    };
    let (whole, ms) = if let Some((sec, fraction)) = seconds.split_once('.') {
        if fraction.len() > 3 {
            return None;
        }
        (
            number(sec)?,
            number(fraction)? * 10i32.pow(3 - fraction.len() as u32),
        )
    } else {
        (number(seconds)?, 0)
    };
    let time = minutes
        .checked_mul(60)?
        .checked_add(whole)?
        .checked_mul(1000)?
        .checked_add(ms)?;
    (time > 0).then_some(time)
}

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}
struct Pending {
    rec: Recorder,
    path: PathBuf,
    prefix: String,
    map: String,
    began: i32,
    start: Option<i32>,
    finish: Option<(i32, i32)>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
fn previous_time(file: &str, prefix: &str) -> Option<i32> {
    let time = file.strip_prefix(prefix)?.strip_suffix(".demo")?;
    let (sec, ms) = time.split_once('.')?;
    if sec.is_empty() || ms.len() != 3 || !sec.bytes().chain(ms.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    sec.parse::<i32>()
        .ok()?
        .checked_mul(1000)?
        .checked_add(ms.parse().ok()?)
}
impl Pending {
    fn publish(mut self) -> Result<()> {
        let Some((_, time)) = self.finish else {
            return Ok(());
        };
        self.rec.finish()?;
        let dir = self.path.parent().context("missing race directory")?;
        let mut old = Vec::new();
        for entry in fs::read_dir(dir)?.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            if let Some(prev) = previous_time(&entry.file_name().to_string_lossy(), &self.prefix)
                && let Ok(mut f) = fs::File::open(entry.path())
                && let Ok(h) = DemoHeader::read(&mut f)
                && h.map_name == self.map
                && h.kind == "client"
            {
                if prev <= time {
                    return Ok(());
                }
                old.push(entry.path());
            }
        }
        let dest = dir.join(format!(
            "{}{}.{:03}.demo",
            self.prefix,
            time / 1000,
            time % 1000
        ));
        fs::hard_link(&self.path, &dest)?;
        for p in old {
            fs::remove_file(p)?;
        }
        Ok(())
    }
}
#[derive(Default)]
pub(super) struct RaceRecorder {
    stands: std::cell::OnceCell<[Option<[i32; 2]>; 2]>,
    pending: Option<Pending>,
    start: StartLine,
    idle: bool,
    failed: bool,
}
impl RaceRecorder {
    pub fn seconds(&self) -> Option<u32> {
        self.pending.as_ref().map(|p| p.rec.seconds())
    }
    pub fn finish(&mut self, tick: i32, time: i32) {
        if let Some(r) = &mut self.pending
            && r.start.is_some()
            && time > 0
        {
            r.finish = Some((tick.saturating_add(50), time));
        }
    }
    pub fn stop(&mut self) -> Result<()> {
        self.start = StartLine::default();
        self.idle = false;
        if let Some(p) = self.pending.take() {
            p.publish()?;
        }
        Ok(())
    }
    pub fn message(&mut self, data: &[u8]) -> Result<()> {
        if let Some(p) = &mut self.pending {
            p.rec.message(data)?;
        }
        Ok(())
    }
}
impl Drop for RaceRecorder {
    fn drop(&mut self) {
        if let Err(e) = self.stop() {
            eprintln!("Race demo: {e:#}");
        }
    }
}
impl Client {
    pub(super) fn start_rule(&self, s: &Snapshot, map: &Map, id: i32) -> StartRule {
        let info = s.extended(GAME_INFO_EX).next().map_or(&[][..], |(_, v)| v);
        let game_type = self
            .server_info
            .as_ref()
            .map_or("", |v| v.game_type.as_str());
        let rule = start_rule(info, game_type, || {
            let team @ 0..=1 = s.get(PLAYER_INFO, id)?[2] else {
                return None;
            };
            let stands = self.race_rec.stands.get_or_init(|| flag_stands(map));
            stands[(team ^ 1) as usize]
        });
        if matches!(rule, StartRule::Flag(_))
            && (s.get(6, 0).is_none()
                || !self.history.previous().is_some_and(|prev| {
                    prev.local_id() == Some(id) && prev.get(CHARACTER, id).is_some()
                }))
        {
            return StartRule::Disabled;
        }
        rule
    }
    pub fn race_recording(&self) -> bool {
        self.race_rec.pending.is_some()
    }
    pub fn set_race_demo(&mut self, dir: Option<PathBuf>, server: bool, named: bool) -> Result<()> {
        if dir != self.config.race_demo_dir
            || named != self.config.demo_name
            || server != self.config.race_server_control
        {
            self.race_rec.stop()?;
            self.race_rec = Default::default();
        }
        self.config.race_demo_dir = dir;
        self.config.race_server_control = server;
        self.config.demo_name = named;
        Ok(())
    }
    pub(super) fn race_result(&mut self, result: Result<()>) {
        if let Err(e) = result {
            self.recording_error = Some(format!("Race demo · {e}"));
            self.race_rec.failed = true;
            self.race_rec.pending = None;
        }
    }
    pub(super) fn race_snapshot(&mut self, native: Option<&Snapshot>) -> Result<()> {
        let Some(dir) = self.config.race_demo_dir.as_ref() else {
            return Ok(());
        };
        if self.playback.is_some() || self.is_dummy || self.race_rec.failed {
            return Ok(());
        }
        let Some(s) = self.history.latest() else {
            return Ok(());
        };
        let Some(map) = self.map.as_deref() else {
            return Ok(());
        };
        let Some(id) = s.local_id() else {
            return Ok(());
        };
        let Some(ch) = s
            .get(CHARACTER, id)
            .filter(|_| !s.spectating() && s.spectator_view().is_none())
        else {
            return self.race_rec.stop();
        };
        let server = s
            .get(6, 0)
            .filter(|v| v[1] & 8 != 0)
            .and_then(|v| v[3].checked_neg());
        let rule = self.start_rule(s, map, id);
        if rule == StartRule::Disabled {
            return self.race_rec.stop();
        }
        if rule == StartRule::Tiles
            && server.is_none()
            && !s.time_score()
            && !s
                .extended(GAME_INFO_EX)
                .any(|(_, v)| v.first().is_some_and(|f| f & (1 << 10) != 0))
        {
            return Ok(());
        }
        let mut body = Body::read(ch);
        body.reckon(s.tick, ch[0], map, &self.tuning);
        let start = self.race_rec.start.detect(
            map,
            body.pose().position,
            s.tick,
            server.filter(|_| self.config.race_server_control),
            rule,
        );
        if let Some(r) = &mut self.race_rec.pending {
            r.rec.snapshot(native.unwrap_or(s))?;
            if let Some((stop, _)) = r.finish {
                if s.tick >= stop {
                    self.race_rec.pending.take().unwrap().publish()?;
                    self.race_rec.idle = true;
                }
                return Ok(());
            }
            if let Some(t) = start {
                if r.start.is_none() {
                    r.start = Some(t);
                    return Ok(());
                }
                if s.tick.saturating_sub(r.start.unwrap()) > 500 {
                    self.race_rec.pending = None;
                }
            } else if r.start.is_none() && s.tick.saturating_sub(r.began) >= 1000 {
                self.race_rec.pending = None;
                self.race_rec.idle = true;
            }
        }
        if self.race_rec.pending.is_none() && (!self.race_rec.idle || start.is_some()) {
            fs::create_dir_all(dir)?;
            let key = self.ghost_key()?;
            let player = if self.config.demo_name {
                format!("{}_", clean(&s.name(id)))
            } else {
                String::new()
            };
            let prefix = format!("rivive_{}_{}_{player}", clean(&self.map_name), &key[..20]);
            let path = dir.join(format!(".race-{}.part", Uuid::new_v4()));
            let rec = match self.make_recorder(&path, self.sixup.is_some()) {
                Ok(rec) => rec,
                Err(e) => {
                    if !e
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|v| v.kind() == std::io::ErrorKind::AlreadyExists)
                    {
                        let _ = fs::remove_file(&path);
                    }
                    return Err(e);
                }
            };
            self.race_rec.pending = Some(Pending {
                rec,
                path,
                prefix,
                map: self.map_name.clone(),
                began: s.tick,
                start,
                finish: None,
            });
            self.race_rec.idle = false;
        }
        Ok(())
    }
}
#[cfg(test)]
mod fastcap;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_race_messages_and_safe_filenames() {
        for (msg, time) in [
            ("0.001", 1),
            ("12.34", 12340),
            ("1 minute(s) 2.5", 62500),
            ("15", 15000),
        ] {
            let text = format!("Tee finished in: {msg} second(s)");
            assert_eq!(finish_time(&text, "Tee"), Some(time));
            assert_eq!(finish_time(&text, "Te"), None);
        }
        for n in ["-3", "0", "99999999", "0.0009", "1.2.3"] {
            assert_eq!(
                finish_time(&format!("T finished in: {n} second(s)"), "T"),
                None
            );
        }
        assert_eq!(clean("../a/b"), "___a_b");
        assert_eq!(
            previous_time("rivive_X_1.520.demo", "rivive_X_"),
            Some(1520)
        );
        for n in [
            "X_1.520.demo",
            "rivive_X_1.52.demo",
            "rivive_X_1.520.demo.bak",
            "rivive_X_1.520-b.demo",
        ] {
            assert_eq!(previous_time(n, "rivive_X_"), None);
        }
    }
    #[test]
    fn detect_start_across_frames_without_teleporting() {
        let mut m = Map {
            width: 64,
            height: 1,
            tiles: vec![0; 64],
            front: vec![[0; 4]; 64],
            ..Default::default()
        };
        m.tiles[2] = 33;
        m.front[6][0] = 33;
        let mut d = StartLine::default();
        for (i, (x, hit)) in [
            (32, false),
            (108, true),
            (120, false),
            (195, true),
            (202, false),
            (236, false),
            (1400, false),
            (5, false),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                d.detect(&m, [x, 0], i as i32, None, StartRule::Tiles)
                    .is_some(),
                hit
            );
        }
        assert_eq!(
            d.detect(&m, [0, 0], 100, Some(99), StartRule::Tiles),
            Some(99)
        );
        assert_eq!(d.detect(&m, [0, 0], 102, Some(99), StartRule::Tiles), None);
    }
}
