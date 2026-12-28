use super::*;
use ui::fit;

fn choices(c: &Client, s: &Snapshot) -> Vec<Target> {
    let mut ids = vec![-1];
    if c.playback().is_some() {
        ids.push(-2);
    }
    if c.can_follow_flag() {
        ids.extend([RED_FLAG, BLUE_FLAG]);
    }
    ids.into_iter()
        .map(|id| Target {
            id,
            name: String::new(),
        })
        .chain(roster(c, s))
        .collect()
}

struct Layout {
    first: usize,
    rows: usize,
    half: f32,
}

impl Layout {
    fn new(list: &[Target]) -> Self {
        let first = list.partition_point(|t| t.id < 0);
        let count = list.len() - first;
        let rows = match count {
            0..=32 => 8,
            33..=64 => 16,
            65..=96 => 24,
            _ => 32,
        };
        Self {
            first,
            rows,
            half: if count > 16 || first > 2 { 360. } else { 180. },
        }
    }
    fn header(&self, slot: usize) -> Rect {
        let width = self.half * 2. / (self.first + 1).max(3) as f32;
        Rect::new(
            512. - self.half + 12. + slot as f32 * width,
            192.,
            width - 24.,
            36.,
        )
    }
    fn row(&self, i: usize) -> Rect {
        if i < self.first {
            return self.header(if i == 0 { 0 } else { i + 1 });
        }
        let index = i - self.first;
        let h = match self.rows {
            8 => 36.,
            16 => 18.,
            24 => 11.4,
            _ => 9.,
        };
        Rect::new(
            512. - self.half + 12. + 174. * (index / self.rows) as f32,
            246. - h / 6. + (index % self.rows) as f32 * h,
            174.,
            h,
        )
    }
}

pub(in crate::desktop) struct Picker {
    list: Vec<Target>,
    tick: i32,
    layout: Layout,
    selected: Option<usize>,
    mouse: Vec2,
    absolute: Option<Vec2>,
    group: Vec<Target>,
    changed: bool,
    auto: bool,
}
impl Picker {
    fn new(list: Vec<Target>, tick: i32, id: i32, group: Vec<Target>) -> Self {
        let index = list.iter().position(|t| t.id == id).unwrap_or_default();
        let mut p = Self {
            layout: Layout::new(&list),
            list,
            tick,
            selected: None,
            mouse: Vec2::ZERO,
            absolute: None,
            group,
            changed: false,
            auto: false,
        };
        p.point_at(index);
        p
    }
    fn point_at(&mut self, i: usize) {
        let r = self.layout.row(i);
        self.selected = Some(i);
        self.mouse = vec2(r.x + 8., r.y + r.h / 2.);
    }
    fn refresh(&mut self, list: Vec<Target>, tick: i32) {
        self.tick = tick;
        if list == self.list {
            return;
        }
        let next = self
            .selected
            .and_then(|i| list.iter().position(|t| t == &self.list[i]));
        let over_auto = self.layout.header(1).contains(self.mouse);
        self.group.retain(|t| list.contains(t));
        self.layout = Layout::new(&list);
        self.list = list;
        self.selected = next;
        if let Some(i) = next {
            if !self.layout.row(i).contains(self.mouse) {
                self.point_at(i);
            }
        } else if over_auto {
            let r = self.layout.header(1);
            self.mouse = vec2(r.x + 8., r.y + 18.);
        } else {
            self.mouse = vec2(512., 234.);
        }
    }
    fn move_cursor(&mut self, k: &Keys, demo: bool) {
        let i = self.selected.unwrap_or_default();
        let stride = if i < self.layout.first {
            1
        } else {
            self.layout.rows
        };
        let next = if k.pressed(KeyCode::PageUp) {
            Some(0)
        } else if k.pressed(KeyCode::PageDown) {
            Some(self.list.len() - 1)
        } else if k.pressed(KeyCode::ArrowLeft) {
            Some(i.saturating_sub(stride))
        } else if k.pressed(KeyCode::ArrowRight) {
            Some(i + stride)
        } else if k.pressed(KeyCode::ArrowUp) || k.wheel > 0. {
            Some(i.saturating_sub(1))
        } else if k.pressed(KeyCode::ArrowDown) || k.wheel < 0. {
            Some(i + 1)
        } else {
            None
        };
        if let Some(i) = next {
            self.point_at(i.min(self.list.len() - 1));
            return;
        }
        let scale = (k.size / vec2(1024., 720.)).min_element().max(0.001);
        if demo || k.pointer_fallback() {
            let position = (k.cursor - k.size * 0.5) / scale + vec2(512., 360.);
            if self.absolute.replace(position) == Some(position) {
                return;
            }
            self.mouse = position;
        } else if k.motion_delta != Vec2::ZERO {
            let half = self.layout.half - 12.;
            self.mouse = (self.mouse + k.motion_delta / scale)
                .clamp(vec2(512. - half, 192.), vec2(512. + half - 0.1, 527.9));
        } else {
            return;
        }
        self.selected = (0..self.list.len()).find(|&i| self.layout.row(i).contains(self.mouse));
    }
    pub fn draw(&self, app: &App, renderer: &Renderer) {
        let c = &renderer.canvas;
        let client = app.active_client();
        let Some(s) = client.snapshot() else { return };
        let demo = client.playback().is_some();
        let tr = language(app.locale);
        let current = app.controls.current_id(client, s);
        let half = self.layout.half;
        c.menu_layout(Vec2::ZERO);
        c.rounded(
            Rect::new(512. - half, 180., half * 2., 360.),
            12.,
            BLACK.with_alpha(0.3),
        );
        let header = |r: Rect, label: &str, active: bool, hot: bool| {
            if active {
                c.rounded(r, 12., WHITE.with_alpha(0.25));
            }
            let size = if c.width(label, 12) > r.w - 4. {
                10
            } else {
                12
            };
            c.outlined(
                label,
                r.x + (r.w - c.width(label, size)) / 2.,
                r.y + 22.,
                size,
                WHITE.with_alpha(if hot { 1. } else { 0.6 }),
            );
        };
        let auto = self.layout.header(1);
        header(
            auto,
            tr("Multi-View", "Общая камера"),
            self.auto || !self.group.is_empty(),
            auto.contains(self.mouse),
        );
        for (i, t) in self.list.iter().enumerate() {
            let r = self.layout.row(i);
            let hot = self.selected == Some(i);
            let active = current == t.id && self.group.is_empty() && !self.auto;
            if t.id < 0 {
                let label = if let Some(flag) = flag_for(t.id) {
                    flag_label(flag, app.locale)
                } else if t.id == -2 {
                    tr("Follow", "Камера записи")
                } else {
                    tr("Free-View", "Свободный обзор")
                };
                header(r, label, active, hot);
                continue;
            }
            if active {
                c.rounded(r, r.h * 0.4, WHITE.with_alpha(0.25));
            }
            let y = r.y + r.h / 2.;
            let faded = demo && s.get(CHARACTER, t.id).is_none();
            let alpha = if faded {
                0.25
            } else if hot {
                1.
            } else {
                0.55
            };
            let size = match self.layout.rows {
                8 => 12,
                16 => 11,
                24 => 10,
                _ => 9,
            };
            let scale = match self.layout.rows {
                8 => 0.6,
                16 => 0.42,
                24 => 0.27,
                _ => 0.18,
            };
            renderer.player_tee(
                (s, t.id, if faded { 0.5 } else { 1. }),
                vec2(r.x + 18., y),
                scale,
                0.,
                Default::default(),
                0,
            );
            let name = if app.hud.cl_show_ids != 0 {
                format!("{}  {}", t.id, t.name)
            } else {
                t.name.clone()
            };
            let baseline = y + f32::from(size) * 0.34;
            c.outlined(
                &fit(c, &name, 107., size),
                r.x + 39.,
                baseline,
                size,
                WHITE.with_alpha(alpha),
            );
            if self.group.contains(t) {
                c.draw_circle(r.x + 151., y, 3., Color::from_hex(0x33ff33));
            }
            if let Some(team) = client.race_team(t.id).filter(|n| *n > 0) {
                c.outlined(
                    &team.to_string(),
                    r.x + 156.,
                    baseline,
                    9,
                    WHITE.with_alpha(alpha),
                );
            }
            if let Some(team) = s
                .flag_carriers()
                .and_then(|flags| flags.iter().position(|&id| id == t.id))
            {
                renderer.flag_icon(team, vec2(r.x + 31., y), r.h.min(18.));
            }
        }
        if !demo && !app.keys.pointer_fallback() {
            c.sprite(
                &renderer.gui_cursor,
                Rect::new(0., 0., 64., 64.),
                self.mouse + Vec2::splat(7.),
                Vec2::splat(16.),
                0.,
                false,
                WHITE,
            );
        }
        c.screen_layout();
    }
}

impl Controls {
    pub(super) fn update_picker(&mut self, c: &mut Client, k: &Keys) -> Result<bool> {
        let Some(s) = c.snapshot() else {
            return Ok(false);
        };
        let demo = c.playback().is_some();
        let mut p = self.picker.take().unwrap_or_else(|| {
            Picker::new(
                choices(c, s),
                s.tick,
                self.current_id(c, s),
                self.multi.targets.clone(),
            )
        });
        if p.tick != s.tick {
            p.refresh(choices(c, s), s.tick);
        }
        p.move_cursor(k, demo);
        let over_auto = p.layout.header(1).contains(p.mouse);
        if over_auto && k.clicked() {
            p.auto = !p.auto;
        } else if k.button_pressed(winit::event::MouseButton::Right)
            && let Some(i) = p.selected
            && p.list[i].id >= -1
            && p.list[i].valid(s, demo)
        {
            multiview::toggle(&mut p.group, p.list[i].clone());
            p.changed = true;
            p.auto = false;
        }
        if k.held(Action::SpecMenu) {
            self.picker = Some(p);
        } else if p.auto || (!p.changed && over_auto) {
            if !self.auto_multiview(c, k)? {
                c.echo("No group in view");
            }
        } else if p.changed {
            if p.group.iter().all(|t| t.valid(s, demo)) {
                self.set_multiview(c, p.group)?;
            }
        } else if let Some(i) = p.selected
            && p.list[i].valid(s, demo)
        {
            self.apply_target(c, p.list[i].clone())?;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(n: i32) -> Vec<Target> {
        (-1..n)
            .map(|id| Target {
                id,
                name: id.to_string(),
            })
            .collect()
    }

    #[test]
    fn every_player_has_a_distinct_hit_area() {
        for n in [0, 1, 16, 17, 32, 33, 64, 65, 96, 97, 128] {
            let p = Picker::new(list(n), 0, n - 1, vec![]);
            for i in 0..p.list.len() {
                let r = p.layout.row(i);
                assert!(r.x >= 512. - p.layout.half && r.x + r.w <= 512. + p.layout.half);
                assert!(r.y >= 192. && r.y + r.h <= 540.);
                let pos = vec2(r.x + r.w / 2., r.y + r.h / 2.);
                assert!(!p.layout.header(1).contains(pos));
                for j in 0..p.list.len() {
                    assert_eq!(p.layout.row(j).contains(pos), i == j);
                }
            }
        }
    }
    #[test]
    fn departures_preserve_identity_across_layout_changes() {
        let mut players = list(17);
        let mut p = Picker::new(players.clone(), 0, 16, players[1..3].to_vec());
        players.remove(1);
        p.refresh(players.clone(), 1);
        assert_eq!(p.group, players[1..2]);
        assert_eq!(p.selected, Some(16));
        assert!(p.layout.row(16).contains(p.mouse));
        players[16].name = "replacement".into();
        p.refresh(players, 2);
        assert_eq!(p.selected, None);
        assert!(!p.layout.header(1).contains(p.mouse));
    }
}
