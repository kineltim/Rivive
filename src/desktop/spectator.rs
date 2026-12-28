//! Spectator targets are scoped to one connection. Recheck identity on release.
use super::*;
use anyhow::ensure;
use rivive::snapshot::{CHARACTER, Flag, Snapshot};

mod locations;
pub(super) use locations::Locations;
mod multiview;
pub(super) use multiview::MultiView;

// UI-only IDs, never sent as player IDs.
const RED_FLAG: i32 = -3;
const BLUE_FLAG: i32 = -4;

fn flag_id(flag: Flag) -> i32 {
    match flag {
        Flag::Red => RED_FLAG,
        Flag::Blue => BLUE_FLAG,
    }
}
pub(super) fn flag_for(id: i32) -> Option<Flag> {
    match id {
        RED_FLAG => Some(Flag::Red),
        BLUE_FLAG => Some(Flag::Blue),
        _ => None,
    }
}
pub(super) fn flag_label(flag: Flag, locale: crate::desktop::Locale) -> &'static str {
    let tr = language(locale);
    match flag {
        Flag::Red => tr("Red flag", "Красный флаг"),
        Flag::Blue => tr("Blue flag", "Синий флаг"),
    }
}
pub(super) fn parse_target(arg: &str) -> Result<i32> {
    match arg.trim() {
        "red" => Ok(RED_FLAG),
        "blue" => Ok(BLUE_FLAG),
        arg => {
            let id = arg.parse().context("spectate <id|red|blue>")?;
            ensure!((-2..128).contains(&id), "invalid spectator id");
            Ok(id)
        }
    }
}
pub(super) fn target_command(id: i32) -> String {
    match id {
        RED_FLAG => "spectate red".into(),
        BLUE_FLAG => "spectate blue".into(),
        _ => format!("spectate {id}"),
    }
}

pub(super) fn flag_center(c: &Client, s: &Snapshot, flag: Flag, now: Instant) -> Option<Vec2> {
    let team = flag.team();
    // Object IDs need not match team numbers. Some recordings omit off-screen flags.
    s.objects(5)
        .find(|(_, v)| v.get(2) == Some(&(team as i32)))
        .and_then(|(id, _)| c.flag_position(id, now))
        .map(Vec2::from)
        .or_else(|| position(c, s, s.flag_carriers()?[team], now))
        .or_else(|| {
            if s.spectator_flag() != Some(flag) {
                return None;
            }
            Some(Vec2::from(s.spectator_view()?.1.map(|x| x as f32)))
        })
}

pub(super) fn position(c: &Client, s: &Snapshot, id: i32, now: Instant) -> Option<Vec2> {
    if !(0..128).contains(&id) {
        return None;
    }
    c.render_pose(id, now)
        .map(|p| p.position)
        .or_else(|| s.paused_position(id))
        .map(Vec2::from)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target {
    id: i32,
    name: String,
}
impl Target {
    fn valid(&self, s: &Snapshot, demo: bool) -> bool {
        self.id == -1
            || (demo && self.id == -2)
            || (flag_for(self.id).is_some() && s.with_flags())
            || (eligible(s, self.id, demo) && s.name(self.id) == self.name)
    }
}
fn eligible(s: &Snapshot, id: i32, demo: bool) -> bool {
    (0..128).contains(&id)
        && (demo || s.local_id() != Some(id))
        && s.get(PLAYER_INFO, id).is_some_and(|p| p[2] >= 0)
}
fn roster(c: &Client, s: &Snapshot) -> Vec<Target> {
    let demo = c.playback().is_some();
    let mut list: Vec<_> = s
        .objects(PLAYER_INFO)
        .filter(|(id, _)| eligible(s, *id, demo))
        .map(|(id, _)| Target {
            id,
            name: s.name(id),
        })
        .collect();
    list.sort_by_cached_key(|t| (c.race_team(t.id), t.name.to_lowercase(), t.id));
    list
}
fn cycle(list: &[Target], id: i32, reverse: bool) -> Option<&Target> {
    let at = list.iter().position(|t| t.id == id);
    if reverse {
        at.and_then(|i| i.checked_sub(1))
            .and_then(|i| list.get(i))
            .or_else(|| list.last())
    } else {
        at.and_then(|i| list.get(i + 1)).or_else(|| list.first())
    }
}
mod picker;
pub(super) use picker::Picker;

impl Controls {
    pub(super) fn observed_id(&self, c: &Client, s: &Snapshot) -> Option<i32> {
        if self.multi.count() > 0 {
            return self.multi.solo();
        }
        if c.playback().is_some() {
            if self.camera.is_some() {
                return None;
            }
            if let Some(id) = self.demo_id(s) {
                return (id >= 0).then_some(id);
            }
        }
        if let Some((id, _)) = s.spectator_view() {
            return (id >= 0).then_some(id);
        }
        s.local_id()
    }
    pub(super) fn current_id(&self, c: &Client, s: &Snapshot) -> i32 {
        if c.playback().is_some() {
            self.demo_id(s)
                .unwrap_or(if self.camera.is_some() { -1 } else { -2 })
        } else {
            s.spectator_flag()
                .map(flag_id)
                .unwrap_or_else(|| s.spectator_view().map_or(-1, |v| v.0))
        }
    }
    pub(super) fn demo_id(&self, s: &Snapshot) -> Option<i32> {
        self.demo_target
            .as_ref()
            .filter(|t| t.valid(s, true))
            .map(|t| t.id)
    }
    fn apply_target(&mut self, c: &mut Client, target: Target) -> Result<()> {
        let demo = c.playback().is_some();
        let s = c.snapshot().context("missing player state")?;
        ensure!(
            demo || s.spectating() || s.spectator_view().is_some(),
            "Not spectating"
        );
        let flag = flag_for(target.id);
        ensure!(
            flag.is_none() || c.can_follow_flag(),
            "Flag view requires 0.7 CTF or a CTF demo"
        );
        ensure!(target.valid(s, demo), "Player has left");
        let free = (demo && target.id == -1).then(|| self.center(c, Instant::now()));
        self.multi = MultiView::default();
        self.spec_lock = false;
        self.demo_drag = None;
        if demo || target.id >= 0 || flag.is_some() {
            self.camera = free;
        }
        if demo {
            self.demo_target = (target.id >= 0 || flag.is_some()).then_some(target);
        } else if self.current_id(c, s) != target.id {
            if let Some(flag) = flag {
                c.follow_flag(flag)?;
            } else {
                c.follow((target.id >= 0).then_some(target.id))?;
            }
        }
        Ok(())
    }
    pub(super) fn spectate(
        &mut self,
        c: &mut Client,
        action: Action,
        id: Option<i32>,
    ) -> Result<()> {
        let s = c.snapshot().context("missing player state")?;
        let current = self.current_id(c, s);
        let list = roster(c, s);
        let next = match action {
            Action::Spectate => {
                let id = id.context("spectate <id>")?;
                if id == -1 || flag_for(id).is_some() || (id == -2 && c.playback().is_some()) {
                    return self.apply_target(
                        c,
                        Target {
                            id,
                            name: String::new(),
                        },
                    );
                }
                Some(list.iter().find(|t| t.id == id).context("Unknown player")?)
            }
            Action::SpecClosest => {
                // DDNet compares integer distances between active snapshot
                // characters. A paused position is not a selectable tee here.
                let point = |id| {
                    let ch = s.get(CHARACTER, id)?;
                    Some(vec2(ch[1] as f32, ch[2] as f32))
                };
                let origin = point(current).unwrap_or_else(|| self.center(c, Instant::now()));
                list.iter()
                    .filter(|t| t.id != current)
                    .filter_map(|t| {
                        let d = point(t.id)?.distance(origin) as i32;
                        Some((t, d))
                    })
                    .min_by_key(|(t, d)| (*d, t.id))
                    .map(|p| p.0)
            }
            _ => cycle(&list, current, action == Action::SpecPrevious),
        };
        if let Some(t) = next {
            self.apply_target(c, t.clone())?;
        }
        Ok(())
    }
    pub(super) fn lock_view(&mut self, c: &mut Client, lock: bool) -> Result<()> {
        if lock {
            let at = self.center(c, Instant::now());
            self.spectate(c, Action::Spectate, Some(-1))?;
            self.camera = Some(at);
        }
        self.spec_lock = lock;
        Ok(())
    }
    pub(super) fn select_spectator(
        &mut self,
        c: &mut Client,
        k: &Keys,
        partner: Option<i32>,
        mouse: bool,
    ) -> Result<bool> {
        let Some(s) = c.snapshot() else {
            self.picker = None;
            return Ok(false);
        };
        let demo = c.playback().is_some();
        if !demo && !s.spectating() && s.spectator_view().is_none() {
            self.picker = None;
            return Ok(false);
        }
        if k.pressed(KeyCode::Escape) {
            self.picker = None;
            return Ok(true);
        }
        if k.hit(Action::SpecLock) && self.picker.is_none() {
            self.lock_view(c, !self.spec_lock)?;
            return Ok(true);
        }
        if self.picker.is_some()
            || (k.hit(Action::SpecMenu) && !k.held(Action::Scoreboard) && !k.board.active)
        {
            return self.update_picker(c, k);
        }
        let mut group = None;
        for action in k.actions() {
            match *action {
                Action::SpecAuto => {
                    if !self.auto_multiview(c, k)? {
                        c.echo("No group in view");
                    }
                }
                Action::SpecGroup(id) => {
                    if id >= 0 && !eligible(s, id, demo) {
                        c.echo("Unknown player");
                        return Ok(true);
                    }
                    let targets = group.get_or_insert_with(|| self.multi.targets.clone());
                    multiview::toggle(
                        targets,
                        Target {
                            id,
                            name: s.name(id),
                        },
                    );
                    continue;
                }
                Action::SpecPlayer(id) => {
                    if flag_for(id).is_some() && !c.can_follow_flag() {
                        c.echo("Flag view requires 0.7 CTF or a CTF demo");
                    } else if id == -2 && !demo {
                        c.echo("Recorded camera is available only in demos");
                    } else if id >= 0 && !eligible(s, id, demo) {
                        c.echo("Unknown player");
                    } else {
                        self.spectate(c, Action::Spectate, Some(id))?;
                    }
                }
                _ => continue,
            }
            return Ok(true);
        }
        if let Some(mut targets) = group {
            targets.retain(|t| t.valid(s, demo));
            self.set_multiview(c, targets)?;
            return Ok(true);
        }
        for action in [Action::SpecNext, Action::SpecPrevious, Action::SpecClosest] {
            if k.hit(action.clone()) {
                self.spectate(c, action, None)?;
                return Ok(true);
            }
        }
        if mouse
            && !self.spec_lock
            && self.multi.count() == 0
            && !k.board.active
            && !k.held(Action::Scoreboard)
        {
            if k.button_pressed(winit::event::MouseButton::Right)
                && self.camera_info(c, &k.camera, partner).is_some()
            {
                self.manual_zoom = false;
                return Ok(true);
            }
            if k.camera.cl_spectator_mouseclicks != 0 && k.clicked() {
                if self.current_id(c, s) == -1 {
                    self.spectate(c, Action::SpecClosest, None)?;
                } else {
                    self.spectate(c, Action::Spectate, Some(-1))?;
                }
                return Ok(true);
            }
        }
        Ok(false)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flag_commands_round_trip_and_stay_out_of_groups() {
        for (command, flag) in [("spectate red", Flag::Red), ("spectate blue", Flag::Blue)] {
            let action = Action::parse(command).unwrap();
            assert_eq!(action, Action::SpecPlayer(flag_id(flag)));
            assert_eq!(action.command(), command);
        }
        for bad in [
            "spectate -3",
            "spectate 128",
            "spectate_multiview blue",
            "spectate_multiview -2",
        ] {
            assert!(Action::parse(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn stable_cycle_and_empty_roster() {
        let list = [9, 1, 7].map(|id| Target {
            id,
            name: String::new(),
        });
        assert_eq!(cycle(&list, -1, false).unwrap().id, 9);
        assert_eq!(cycle(&list, -1, true).unwrap().id, 7);
        assert_eq!(cycle(&list, 7, false).unwrap().id, 9);
        assert_eq!(cycle(&list, 1, true).unwrap().id, 9);
        assert!(cycle(&[], 1, false).is_none());
    }
}
