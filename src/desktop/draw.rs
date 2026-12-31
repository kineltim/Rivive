use super::{
    assets::SKINS,
    ui::{MINT, center, fit},
    *,
};
use rivive::{
    map::Map,
    snapshot::{CHARACTER, DDNET_CHARACTER, DDNET_LASER, DDNET_PLAYER, GAME_INFO_EX, Snapshot},
};
use std::collections::HashMap;

pub(super) mod emote;
mod entities;
mod entity_grid;
mod hook_preview;
mod lower_hud;
mod particles;
mod pickup;
mod plates;
mod tee;
mod tee7;
mod weapon;
use tee::Stance;
struct Nameplate {
    bar_label_y: f32,
    movement: (i32, bool),
    id: i32,
    position: Vec2,
    freeze: i32,
    freeze_start: i32,
    tick: i32,
    alpha: f32,
}

// Do not flash the counter for someone cycling through spectator targets.
// The server tick follows demo playback speed, including pauses and seeks.
#[derive(Default, Clone, Copy)]
struct WatchDelay {
    owner: Option<i32>,
    start: i32,
    last: i32,
}

impl WatchDelay {
    fn visible(&mut self, owner: Option<i32>, tick: i32, count: u8) -> bool {
        if count == 0
            || self.owner != owner
            || tick < self.last
            || tick.saturating_sub(self.last) > 50
        {
            self.start = tick;
        }
        self.owner = owner;
        self.last = tick;
        count > 0 && tick.saturating_sub(self.start) >= 50
    }
}

pub(super) struct Renderer {
    fx: particles::System,
    pub(super) canvas: Canvas,
    pub(super) theme: Option<Scene>,
    pub(super) menu_fade: Texture,
    pub(super) menu_camera: settings::MenuCamera,
    pub(super) start_art: ui::StartArt,
    pub(super) flags: country::Flags,
    pub(super) gui_icons: Texture,
    pub(super) gui_cursor: Texture,
    pub(super) downloads: skin::online::Downloads,
    parts: tee7::Textures,
    pub(super) skins: HashMap<&'static str, skin::Sheets>,
    pub(super) local_skins: HashMap<String, skin::Sheets>,
    pub(super) game: Texture,
    pub(super) hud_sheet: Texture,
    pub(super) entities: Texture,
    entity_grid: entity_grid::Grid,
    trap_icons: std::cell::OnceCell<Option<Texture>>,
    pub(super) particles: Texture,
    pub(super) extras: Texture,
    pub(super) icons: Texture,
    direction: Texture,
    priority: Texture,
    spec_cursor: cursor::Samples,
    watch_delay: std::cell::Cell<WatchDelay>,
    speed_trend: std::cell::Cell<lower_hud::SpeedTrend>,
}
pub(super) fn game_rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect::new(
        (x * 32) as f32,
        (y * 32) as f32,
        (w * 32) as f32,
        (h * 32) as f32,
    )
}
pub(super) fn weapon(id: i32) -> Rect {
    match id {
        0 => game_rect(2, 1, 4, 3),
        2 => game_rect(2, 6, 8, 2),
        3 => game_rect(2, 8, 7, 2),
        4 => game_rect(2, 12, 7, 3),
        5 => game_rect(2, 10, 8, 2),
        _ => game_rect(2, 4, 4, 2),
    }
}
pub(super) fn race_time(ms: i64, precise: bool) -> String {
    rivive::snapshot::format_race_time(ms, if precise { 2 } else { 0 })
}
fn visible_split(c: &Client, show_diff: bool) -> Option<&rivive::Split> {
    c.race.split.as_ref().filter(|split| {
        (show_diff || split.time.is_some())
            && c.game_now()
                .saturating_duration_since(split.received)
                .as_secs()
                < 6
    })
}
fn split_text(label: &str, split: &rivive::Split, show_diff: bool, digits: usize) -> String {
    let mut msg = label.to_owned();
    if let Some(time) = split.time {
        msg.push_str(&format!(
            "   {}",
            rivive::snapshot::format_race_time(time, digits)
        ));
    }
    if show_diff {
        let precision = if split.time.is_some() {
            digits.min(3)
        } else {
            3
        };
        let diff = split.difference.unsigned_abs();
        let sign = if split.difference < 0 { '-' } else { '+' };
        msg.push_str(&format!("   {sign}{}", diff / 1000));
        if precision > 0 {
            let fraction = format!("{:03}", diff % 1000);
            msg.push('.');
            msg.push_str(&fraction[..precision]);
        }
    }
    msg
}
impl Renderer {
    pub fn new(canvas: Canvas) -> Result<Self> {
        Ok(Self {
            theme: None,
            menu_fade: ui::menu_fade(&canvas),
            menu_camera: Default::default(),
            fx: Default::default(),
            start_art: ui::StartArt::load(&canvas)?,
            flags: country::Flags::load(&canvas)?,
            gui_cursor: canvas.png(include_bytes!("../../assets/gui_cursor.png"))?,
            gui_icons: canvas.png(include_bytes!("../../assets/gui_icons.png"))?,
            local_skins: Default::default(),
            downloads: Default::default(),
            parts: tee7::Textures::new(&canvas)?,
            skins: SKINS
                .iter()
                .map(|&(name, data)| Ok((name, skin::Sheets::load(&canvas, data)?)))
                .collect::<Result<_>>()?,
            direction: canvas.png(include_bytes!("../../assets/arrow.png"))?,
            spec_cursor: Default::default(),
            watch_delay: Default::default(),
            speed_trend: Default::default(),
            priority: canvas.png(include_bytes!("../../assets/strong_weak.png"))?,
            hud_sheet: canvas.png(include_bytes!("../../assets/hud.png"))?,
            game: canvas.png(include_bytes!("../../assets/game.png"))?,
            extras: canvas.png(include_bytes!("../../assets/extras.png"))?,
            particles: canvas.png(include_bytes!("../../assets/particles.png"))?,
            icons: canvas.png(include_bytes!("../../assets/emoticons.png"))?,
            entities: canvas.png(include_bytes!("../../assets/entities_default.png"))?,
            entity_grid: Default::default(),
            trap_icons: Default::default(),
            canvas,
        })
    }
    pub(super) fn editor_atlas(&self) -> &Texture {
        self.trap_icons
            .get_or_init(|| {
                self.canvas
                    .png(include_bytes!("../../assets/entities_default.png"))
                    .ok()
            })
            .as_ref()
            .unwrap_or(&self.entities)
    }
    pub(super) fn editor_tile(&self, id: u8, flags: u8, p: Vec2, size: f32, alpha: f32) {
        if id == 192 {
            self.tee(
                ("default", None, alpha),
                p,
                size / 47.,
                0.,
                Stance::default(),
                0,
            );
        } else if id != 0 {
            // Gameplay packs such as Comfort leave map construction markers
            // transparent. Only upload the editor atlas when actually needed.
            let atlas = if id >= 192 {
                self.editor_atlas()
            } else {
                &self.entities
            };
            self.canvas.quad(
                Some(atlas),
                [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE].map(|v| p + (v - 0.5) * size),
                scene::tile_uv(id, flags),
                [WHITE.with_alpha(alpha); 4],
                None,
            );
        }
    }
    fn entity_view(
        &mut self,
        view: View,
        map: &std::sync::Arc<Map>,
        options: &settings::Options,
        alpha: f32,
    ) {
        let z = view.scale;
        let size = 32. * z;
        let label_font = (options.cl_text_entities != 0 && size >= options.gfx_text_overlay as f32)
            .then(|| {
                (size * 0.49 * options.cl_text_entities_size as f32 / 100.).clamp(4., 48.) as u16
            });
        let (xs, ys) = view.tiles();
        let (x0, y0) = ((*xs.start()).max(0), (*ys.start()).max(0));
        let (x1, y1) = (
            (*xs.end()).min(map.width as i32 - 1),
            (*ys.end()).min(map.height as i32 - 1),
        );
        // Only labels and arrows stop at the map boundary.
        let (w, h) = ((x1 - x0 + 1).max(0), (y1 - y0 + 1).max(0));
        if self.draw_entity_grid(view, map, alpha, [x0, y0, w, h], label_font) {
            return;
        }
        self.entity_view_cpu(view, map, alpha, label_font);
    }
    fn entity_view_cpu(&self, view: View, map: &Map, alpha: f32, label_font: Option<u16>) {
        let z = view.scale;
        let size = 32. * z;
        let dims = glam::uvec2(map.width as u32, map.height as u32);
        let [w, h] = dims.as_ivec2().to_array();
        let Some(rect) = view.tile_rect(dims, [0, 0, w - 1, h - 1]) else {
            return;
        };
        scene::tile_cells(dims, rect, |x, y, i| {
            let p = view.screen(vec2(x as f32, y as f32) * 32. + Vec2::splat(16.));
            for [id, flags] in entity_grid::cells(map, i) {
                if id > 0 && id < 190 {
                    self.editor_tile(id, flags, p, size, alpha);
                }
            }
            if !(0..w).contains(&x) || !(0..h).contains(&y) {
                return;
            }
            if let Some(t) = map.speedup.get(i)
                && t[0] > 0
            {
                self.speedup_arrow(p, z, t, alpha);
            }
            if let Some(font) = label_font {
                self.entity_tile_labels(map, i, p, size, font, alpha);
            }
        });
    }
    fn player_hook(&self, view: View, p: Vec2, endpoint: Option<[f32; 2]>, tint: Color) {
        let z = view.scale;
        if let Some(endpoint) = endpoint {
            let hook = view.screen(endpoint.into());
            // A rotated 24x16 link fits inside a radius of 15. Both ends
            // can be off screen while the chain itself crosses the view.
            let margin = Vec2::splat(z * 15. + 1.);
            let lo = -margin;
            let hi = view.half * 2. + margin;
            if hook.max(p).cmplt(lo).any() || hook.min(p).cmpgt(hi).any() {
                return;
            }
            let visible = |at: Vec2| at.cmpge(lo).all() && at.cmple(hi).all();
            let dir = (hook - p).normalize_or_zero();
            let len = (hook - p).length() / z;
            let angle = dir.to_angle();
            for i in 1..((len / 24.).ceil() as i32).min(1025) {
                let at = hook - dir * i as f32 * 24. * z;
                if !visible(at) {
                    continue;
                }
                self.canvas.sprite(
                    &self.game,
                    game_rect(2, 0, 1, 1),
                    at,
                    vec2(24., 16.) * z,
                    angle,
                    false,
                    tint,
                );
            }
            if !visible(hook) {
                return;
            }
            self.canvas.sprite(
                &self.game,
                game_rect(3, 0, 2, 1),
                hook,
                vec2(24., 16.) * z,
                angle,
                false,
                tint,
            );
        }
    }
    pub(super) fn weapon_icon(&self, id: i32, p: Vec2) {
        let rect = weapon(id);
        self.canvas.sprite(
            &self.game,
            rect,
            p,
            vec2(44., 44. * rect.h / rect.w),
            0.,
            false,
            WHITE,
        );
    }
    fn ghost(
        &self,
        ghost: &rivive::ghost::Ghost,
        pose: rivive::ghost::GhostPose,
        view: View,
        alpha: f32,
    ) {
        let p = view.screen(pose.position.into());
        let z = view.scale;
        let tint = WHITE.with_alpha(alpha);
        self.player_hook(view, p, pose.hook, tint);
        self.player_weapon(p, z, pose.angle, pose.weapon, pose.attack_age as f32, tint);
        let step = Stance::moving(pose.position[0], if pose.moving { 200 } else { 0 }, false);
        self.tee(
            (&ghost.skin(), ghost.colors(), alpha),
            p,
            z,
            pose.angle,
            step,
            0,
        );
        let label = format!(
            "{}   {}",
            ghost.owner,
            race_time(i64::from(ghost.time_ms), true)
        );
        center(
            &self.canvas,
            &label,
            p.x,
            p.y - 42. * z,
            15,
            MINT.with_alpha(alpha.sqrt()),
        );
    }
    fn players(
        &mut self,
        s: &Snapshot,
        c: &Client,
        view: View,
        app: &App,
        now: Instant,
    ) -> Vec<Nameplate> {
        let mut labels = Vec::new();
        let local = s.local_id();
        let z = view.scale;
        let partner = app.partner_client();
        let partner_id = partner
            .and_then(Client::snapshot)
            .and_then(Snapshot::local_id);
        let preview = hook_preview::Overlay::new(app, c, view, now);
        let render_tick = c.render_tick(now);
        let keep_frozen_skin = s
            .extended(GAME_INFO_EX)
            .any(|(_, data)| matches!(data,[_,version,flags,..] if *version>=9 && flags&(1<<8)!=0));
        for (id, pos) in s.paused_players() {
            let p = view.screen(pos.into());
            if (p - view.half)
                .abs()
                .cmpgt(view.half + Vec2::splat(z * 100.))
                .any()
            {
                continue;
            }
            let alpha = if c.other_team(id) {
                app.keys.camera.cl_show_others_alpha as f32 / 100.
            } else {
                1.
            };
            if alpha > 0. {
                self.tee(("x_spec", None, alpha), p, z, 0., Stance::default(), 5);
                labels.push(Nameplate {
                    bar_label_y: 0.,
                    id,
                    position: p,
                    alpha: alpha * 0.4,
                    movement: (0, false),
                    freeze: 0,
                    freeze_start: -1,
                    tick: s.tick,
                });
            }
        }
        // Keep the observed tee visible even when several tees overlap.
        let last = app.controls.observed_id(c, s).or(local);
        let others = s.objects(CHARACTER).filter(|(id, _)| Some(*id) != last);
        let own = last.and_then(|id| s.get(CHARACTER, id).map(|ch| (id, ch)));
        // Draw every chain and aim line behind every tee, regardless of ID.
        let mut players = Vec::new();
        for (id, ch) in others.chain(own) {
            let mine = Some(id) == local;
            let alpha = if !mine && c.other_team(id) {
                app.keys.camera.cl_show_others_alpha as f32 / 100.
            } else {
                1.
            };
            if alpha == 0. {
                continue;
            }
            let Some(pose) = c.render_pose(id, now) else {
                continue;
            };
            let p = view.screen(Vec2::from(pose.position));
            players.push((id, ch, pose, p, alpha));
            self.player_hook(view, p, pose.hook, WHITE.with_alpha(alpha));
        }
        if let Some(preview) = &preview {
            for &(id, ch, pose, _, alpha) in &players {
                preview.draw(
                    &self.canvas,
                    id,
                    pose,
                    ch[15],
                    alpha,
                    Some(id) == partner_id,
                );
            }
        }
        for (id, ch, pose, p, alpha) in players {
            let mine = Some(id) == local;
            if (p - view.half)
                .abs()
                .cmpgt(view.half + Vec2::splat(z * 100.))
                .any()
            {
                continue;
            }
            let [tx, ty] = app.controls.input.target;
            let angle = if mine && c.playback().is_none() {
                (ty as f32).atan2(tx as f32)
            } else {
                pose.angle
            };
            let self_client = if mine {
                Some(c)
            } else if Some(id) == partner_id
                && c.prediction_options().get("cl_predict_dummy") == Some(1)
            {
                partner
            } else {
                None
            };
            let active = self_client.and_then(Client::predicted_weapons).map_or(
                ch[19],
                |(weapon, owned)| {
                    // Preserve the server's ninja jetpack skin for the gun.
                    if ch[19] == 5
                        && weapon == 1
                        && owned & (1 << 5) == 0
                        && s.extended_get(DDNET_CHARACTER, id)
                            .is_some_and(|ext| ext.first().is_some_and(|flags| flags & 2 != 0))
                    {
                        5
                    } else {
                        weapon
                    }
                },
            );
            let age = self_client
                .and_then(|client| client.predicted_attack_age(now))
                .unwrap_or_else(|| {
                    if ch[21] <= 0 {
                        f32::INFINITY
                    } else {
                        (render_tick - f64::from(ch[21])).max(0.) as f32
                    }
                });
            let status = s
                .extended_get(DDNET_PLAYER, id)
                .and_then(|v| v.first())
                .copied()
                .unwrap_or(0);
            let step = Stance::player(app, c, pose, ch, status & 3 != 0, angle);
            let ext = s.extended_get(DDNET_CHARACTER, id).unwrap_or_default();
            let (freeze_start, freeze, tick) = self_client
                .and_then(Client::predicted_freeze)
                .unwrap_or_else(|| {
                    (
                        ext.get(7).copied().unwrap_or(-1),
                        ext.get(1).copied().unwrap_or_default(),
                        s.tick,
                    )
                });
            let frozen = freeze < 0 || freeze > tick;
            let flags = ext.first().copied().unwrap_or_default();
            let pos = Vec2::from_array(pose.position);
            if frozen || flags & (1 << 20) != 0 {
                self.fx.snow(pos + step.body, alpha);
            }
            if flags & (1 << 25) != 0 {
                self.fx.sparkle(pos + step.body, alpha);
            }
            if self.fx.stepped() && c.skidding(pose.position, ch) {
                self.fx.skid(
                    pos,
                    ch[6].signum() as f32,
                    (ch[3] as f32).hypot(ch[4] as f32) / 256.,
                    alpha,
                );
            }
            let ninja = app.hud.cl_show_ninja != 0 && (active == 5 || frozen && !keep_frozen_skin);
            let style = tee7::Appearance::player(s, id, alpha, ninja);
            if let Some(hook) = pose.hook {
                let dir = (Vec2::from(hook) - Vec2::from(pose.position)).normalize_or_zero();
                self.hand(&style, p, z, dir, -1);
            }
            if !frozen
                && let Some(base) = self.player_weapon(
                    p + (step.weapon_offset() + app.hud.gun_offset(active)) * z,
                    z,
                    angle,
                    active,
                    age,
                    WHITE.with_alpha(alpha),
                )
            {
                if active == 5 {
                    self.fx.shine(
                        pos + (base - p) / z + vec2(angle.cos().signum() * 32., 0.),
                        vec2(32., 12.),
                        alpha,
                    );
                }
                if active == 5 && age <= 50. / 6. {
                    let motion = self_client
                        .unwrap_or(c)
                        .ninja_motion(id)
                        .unwrap_or([1., 0.]);
                    self.ninja_trail(p, z, Vec2::from_array(motion), age, WHITE.with_alpha(alpha));
                }
                self.hand(&style, base, z, Vec2::from_angle(angle), active);
            }
            if let Some(opacity) = app.hud.shadow_alpha(mine)
                && let Some(server) = c.server_position(id, now)
            {
                let shadow = tee7::Appearance::player(s, id, opacity, ninja);
                self.draw_player(
                    &shadow,
                    view.screen(Vec2::from(server)),
                    z,
                    angle,
                    step,
                    ch[20],
                );
            }
            self.draw_player(&style, p, z, angle, step, ch[20]);
            let afk = status & 1 != 0;
            let emote_scale = z * app.hud.plates.cl_emote_size as f32 / 100.;
            if afk && app.hud.cl_afk_emote != 0 && Some(id) != partner_id || !afk && ch[15] & 4 != 0
            {
                self.icon(
                    if afk { 12 } else { 4 },
                    p + vec2(24., -40.) * z,
                    64. * emote_scale,
                    alpha,
                );
            }
            if app.hud.cl_showemotes != 0
                && let Some(&(icon, time)) = c.emoticons.get(&id)
                && c.chat.show_emoticon(s, id)
                && let Some(age) = c.game_now().checked_duration_since(time)
                && let Some((points, opacity)) =
                    overhead_emote(p, emote_scale, age.as_secs_f32(), alpha)
            {
                let cell = vec2((icon % 4) as f32, (icon / 4) as f32);
                self.canvas.quad(
                    Some(&self.icons),
                    points,
                    ICON_CORNERS.map(|v| (cell + v) * 0.25),
                    [WHITE.with_alpha(opacity); 4],
                    None,
                );
            }
            let movement = if c.playback().is_none() && mine {
                app.controls.displayed_move
            } else if c.playback().is_none()
                && Some(id) == partner_id
                && let Some(d) = &app.dummy
            {
                d.other.displayed_move
            } else {
                (ch[6], ch[7] & 1 != 0)
            };
            labels.push(Nameplate {
                bar_label_y: 0.,
                movement,
                id,
                position: p,
                freeze,
                freeze_start,
                tick,
                alpha,
            });
        }
        labels
    }

    fn nameplates(
        &self,
        mut labels: Vec<Nameplate>,
        app: &App,
        c: &Client,
        s: &Snapshot,
        view: View,
    ) {
        let z = view.scale;
        let layout = plates::Layout::new(app, c, s, z);
        let opt = &app.hud;
        for label in &mut labels {
            label.bar_label_y = self.draw_plate(&layout, label);
        }
        self.fx.draw(self, view, particles::Layer::Extra);
        self.fx.draw(self, view, particles::Layer::General);
        for Nameplate {
            id,
            position: p,
            freeze,
            freeze_start,
            tick,
            alpha,
            bar_label_y: y,
            ..
        } in labels
        {
            if freeze > tick && freeze_start > 0 && freeze_start < freeze {
                let size = (18. * z).round() as u16;
                let alpha = opt.bar_alpha(
                    s.extended_get(DDNET_CHARACTER, id).unwrap_or_default(),
                    alpha,
                );
                if alpha == 0. {
                    continue;
                }
                {
                    let left = (i64::from(freeze) - i64::from(tick)) as f32
                        / (freeze - freeze_start) as f32;
                    self.freeze_bar(p, z, left, alpha);
                }
                if size < 5 {
                    continue;
                }
                center(
                    &self.canvas,
                    &format!("{:.1}", (i64::from(freeze) - i64::from(tick)) as f32 / 50.),
                    p.x,
                    y,
                    size,
                    SKYBLUE.with_alpha(alpha),
                );
            }
        }
    }
    fn freeze_bar(&self, p: Vec2, z: f32, left: f32, alpha: f32) {
        let unit = self.hud_sheet.width() / 16.;
        let cut = 8. + 48. * left.clamp(0., 1.);
        // The end caps are square. Only the inner half of each cap fills.
        for (start, width, full, empty) in
            [(0., 16., 0., 3.), (16., 32., 1., 2.), (48., 16., 0., 3.)]
        {
            let split = cut.clamp(start, start + width);
            for (a, b, cell, mirror) in [
                (start, split, full, start == 48.),
                (split, start + width, empty, start == 0.),
            ] {
                if a >= b {
                    continue;
                }
                let uv = |x| {
                    let t = (x - start) / width;
                    if mirror { 1. - t } else { t }
                };
                self.canvas.sprite(
                    &self.hud_sheet,
                    Rect::new(
                        (cell + uv(a)) * unit,
                        2. * unit,
                        (uv(b) - uv(a)) * unit,
                        unit,
                    ),
                    p + vec2((a + b) * 0.5 - 32., 40.) * z,
                    vec2(b - a, 16.) * z,
                    0.,
                    false,
                    WHITE.with_alpha(alpha),
                );
            }
        }
    }
    fn icon(&self, id: i32, p: Vec2, size: f32, alpha: f32) {
        let u = self.icons.width() / 4.;
        self.canvas.sprite(
            &self.icons,
            Rect::new((id % 4) as f32 * u, (id / 4) as f32 * u, u, u),
            p,
            Vec2::splat(size),
            0.,
            false,
            WHITE.with_alpha(alpha),
        );
    }
    pub fn world(&mut self, app: &App, center: Vec2, now: Instant) {
        self.entity_grid.release_unused();
        let c = app.active_client();
        let Some(s) = c.snapshot() else { return };
        let view = View::new(center, app.view_zoom(), self.canvas.size);
        let z = view.scale;
        let overlay = app.options.cl_overlay_entities;
        let map = app.map.as_ref().filter(|m| overlay < 100 && m.has_art());
        let alpha = if map.is_some() {
            overlay as f32 / 100.
        } else {
            1.
        };
        self.canvas.clear_background(settings::color(if alpha > 0. {
            app.options.cl_background_entities_color
        } else {
            app.options.cl_background_color
        }));
        let time = (c.render_tick(now) * 20.) as i64;
        if overlay == 100
            && let Some(bg) = app.entity_background.scene(app.map.as_ref())
        {
            bg.draw_background(&self.canvas, view, app.view_zoom(), time, &app.options);
        }
        if let Some(scene) = map {
            scene.draw(&self.canvas, view, app.view_zoom(), time, false);
        }
        self.begin_effects(c, s, app);
        self.fx.draw(self, view, particles::Layer::Trail);
        self.fx.draw(self, view, particles::Layer::TrailExtra);
        for (id, l) in s
            .objects(3)
            .chain(s.extended(DDNET_LASER).filter(|(_, l)| l.len() >= 5))
        {
            if l.len() >= 7 && c.beam_replaced(id, now) {
                continue;
            }
            if self.map_laser(app, view, id, l, now) {
                continue;
            }
            let to = vec2(l[0] as f32, l[1] as f32);
            let from = vec2(l[2] as f32, l[3] as f32);
            let colors = app.options.laser(l.get(6).copied().unwrap_or_default(), 0);
            let alpha = if l.get(5).is_some_and(|&id| id >= 0 && c.other_team(id)) {
                app.keys.camera.cl_show_others_alpha as f32 / 100.
            } else {
                1.
            };
            let tick = c.render_tick(now);
            let width = c.laser_width(from.into(), tick - f64::from(l[4]));
            self.rifle(
                view,
                [from, to],
                (colors.0.with_alpha(alpha), colors.1.with_alpha(alpha)),
                width,
                tick,
            );
        }
        if let Some(beam) = c.predicted_laser(now) {
            self.rifle(
                view,
                beam.segment.map(Vec2::from_array),
                app.options.laser(i32::from(beam.shotgun), 0),
                beam.width,
                c.render_tick(now),
            );
        }
        for (id, flag) in s.objects(5) {
            let source = game_rect(if flag[2] == 0 { 16 } else { 12 }, 8, 4, 8);
            let Some(pos) = c.flag_position(id, now) else {
                continue;
            };
            let p = view.screen(Vec2::from_array(pos) - vec2(0., 31.5));
            self.canvas
                .sprite(&self.game, source, p, vec2(42., 84.) * z, 0., false, WHITE);
        }
        for shot in c.render_projectiles(now) {
            let kind = shot.weapon;
            let p = view.screen(shot.position.into());
            if (p - view.half)
                .abs()
                .cmpgt(view.half + Vec2::splat(z * 100.))
                .any()
            {
                continue;
            }
            let alpha = if shot.owner.is_some_and(|id| c.other_team(id)) {
                app.keys.camera.cl_show_others_alpha as f32 / 100.
            } else {
                1.
            };
            if alpha <= 0. {
                continue;
            }
            let tint = WHITE.with_alpha(alpha);
            self.fx.trail(&shot, tint);
            self.canvas.sprite(
                &self.game,
                match kind {
                    2 => game_rect(10, 6, 2, 2),
                    3 => game_rect(10, 8, 2, 2),
                    _ => game_rect(6, 4, 2, 2),
                },
                p,
                Vec2::splat(28. * z),
                shot.angle,
                false,
                tint,
            );
        }
        let phase = (time as f64 * 0.002 % std::f64::consts::TAU) as f32;
        for (id, sprite) in pickup::sprites(s, app.hud.cl_freeze_hearts != 0) {
            if sprite.switch > 0
                && !c.super_mode()
                && !c.switch_active(sprite.switch)
                && entities::blinking(s.tick, 0)
            {
                continue;
            }
            let pos = sprite.position + Vec2::from_array(c.pickup_offset(id, now));
            let offset = Vec2::from_angle(phase + (pos.x + pos.y) / 32.) * 2.5;
            let screen = view.screen(pos + offset);
            if (screen - view.half)
                .abs()
                .cmpgt(view.half + Vec2::splat(z * 80.))
                .any()
            {
                continue;
            }
            if sprite.ninja {
                self.fx.shine(pos + offset, sprite.size.abs(), 1.);
            }
            self.canvas.sprite(
                &self.game,
                sprite.source,
                screen,
                sprite.size * z,
                sprite.angle,
                false,
                WHITE,
            );
        }
        if app.show_ghost && app.ghost_alpha > 0 {
            for (ghost, pose) in c.ghost_poses(c.render_tick(now)) {
                self.ghost(ghost, pose, view, f32::from(app.ghost_alpha) / 100.);
            }
        }
        let labels = self.players(s, c, view, app, now);
        if alpha > 0.
            && let Some(m) = &c.map
        {
            self.entity_view(view, m, &app.options, alpha);
        }
        if let Some(scene) = map {
            scene.draw(&self.canvas, view, app.view_zoom(), time, true);
        }
        self.fx.draw(self, view, particles::Layer::Explosion);
        self.nameplates(labels, app, c, s, view);
        self.fx.draw(self, view, particles::Layer::Damage);
        let visible = if app.exporting {
            app.hud.cl_video_showhud != 0
        } else {
            app.hud.cl_showhud != 0
        };
        if visible {
            self.indicators(app, c, s, now);
        }
        let follow = self.spec_cursor.follow(app, c, s, view, now);
        if let Some((weapon, position, alpha)) = follow
            && app.reports.drawing.is_none()
            && !app.controls.input.scoreboard
            && !app.controls.stats
            && (!app.exporting || visible)
        {
            self.draw_cursor(weapon, position, alpha);
        }
        self.hud(app, c, s);
        if app.keys.game_menu {
            return;
        }
        app.draw_touch(&self.canvas);
        app.draw_welcome(&self.canvas);
        app.draw_alert(&self.canvas);
    }
    // HUD panels are scaled, event text stays in screen pixels.
    fn below_status(&self, app: &App) -> f32 {
        if app.exporting {
            return 12.;
        }
        let height = if app.dummy.is_some() && app.hud.cl_showhud_dummy_actions != 0 {
            66.
        } else {
            46.
        };
        height * self.canvas.hud_scale(app.keys.camera.cl_hud_scale) + app.touch_margin(true, false)
    }
    fn recording_label(app: &App, c: &Client) -> Option<&'static str> {
        let rec = app
            .client
            .as_ref()
            .is_some_and(|c| c.recording() || c.auto_recording() || c.race_recording());
        match (rec, c.ghost_recording()) {
            (true, true) => Some("REC   GHOST"),
            (true, false) => Some("REC"),
            (false, true) => Some("GHOST"),
            _ => None,
        }
    }
    fn event_top(&self, app: &App, c: &Client) -> f32 {
        let timer = 32. * self.canvas.hud_scale(app.keys.camera.cl_hud_scale);
        (timer
            + if Self::recording_label(app, c).is_some() {
                25.
            } else {
                4.
            })
        .max(46.)
    }
    fn broadcast_height(app: &App, c: &Client) -> f32 {
        c.broadcast
            .as_ref()
            .filter(|_| app.show_broadcasts())
            .map_or(0., |(s, _)| s.lines().take(3).count() as f32 * 23.)
    }
    fn indicators(&self, app: &App, c: &Client, s: &Snapshot, now: Instant) {
        let opt = &app.hud;
        let canvas = &self.canvas;
        let local = s.local_id();
        let tr = language(app.locale);
        let target = app.controls.observed_id(c, s);
        let scale = canvas.hud_scale(app.keys.camera.cl_hud_scale);
        let size = canvas.hud_layout(app.keys.camera.cl_hud_scale);
        let w = size.x;
        // The translucent pause tabs cover the same HUD as the game.
        let equipment_bottom = target.map_or(0., |id| self.equipment(app, c, s, id));
        let status_bottom = self.round_status(app, c, s, size, equipment_bottom);
        let top = app.touch_margin(true, false) / scale;
        let right = |msg: &str, y: f32, font: u16, tint: Color| {
            canvas.outlined(msg, w - 9. - canvas.width(msg, font), y, font, tint);
        };
        if !app.exporting && !app.keys.game_menu {
            if opt.cl_showfps != 0 {
                let unit = canvas.hud_unit(app.keys.camera.cl_hud_scale);
                let fps = canvas.fps.to_string();
                let font = (12. * unit).round() as u16;
                canvas.outlined(
                    &fps,
                    w - 10. * unit - canvas.width(&fps, font),
                    top + 15. * unit,
                    font,
                    WHITE,
                );
            }
            let n = s
                .spectator_count_without(app.partner_client().and_then(Client::snapshot))
                .unwrap_or_default();
            let mut delay = self.watch_delay.get();
            let visible = delay.visible(local, s.tick, n);
            self.watch_delay.set(delay);
            if opt.cl_showhud_spectator_count != 0 && visible {
                right(
                    &format!("{} {n}", tr("Spec", "Зрит.")),
                    top + 80.,
                    14,
                    WHITE,
                );
            }
        }
        if !app.exporting
            && !app.keys.game_menu
            && (opt.cl_show_local_time_always != 0
                || app.controls.input.scoreboard
                || scoreboard::automatic(app, c, s))
        {
            let clock = chrono::Local::now().format("%H:%M").to_string();
            let x = w * 3. / 7. - 59.;
            canvas.rounded(Rect::new(x, -5., 49., 30.), 7., BLACK.with_alpha(0.4));
            canvas.outlined(
                &clock,
                x + (49. - canvas.width(&clock, 10)) * 0.5,
                16.,
                10,
                WHITE,
            );
        }
        if opt.cl_showrecord != 0 {
            let records = [
                (
                    tr("Server best", "Рекорд сервера"),
                    s.map_best().or(c.race.server_best),
                ),
                (
                    tr("Personal best", "Личный рекорд"),
                    local
                        .and_then(|id| s.player_time(id))
                        .or(c.race.personal_best),
                ),
            ];
            let y = (size.y * 0.25).max(status_bottom + 20.);
            for (i, (label, value)) in records.into_iter().enumerate() {
                if let Some(ms) = value.filter(|&n| n >= 0) {
                    canvas.outlined(
                        &format!(
                            "{label}   {}",
                            rivive::snapshot::format_race_time(ms, s.race_precision())
                        ),
                        10.,
                        y + i as f32 * 18.,
                        15,
                        WHITE,
                    );
                }
            }
        }

        let bottom = self.lower_hud(app, c, s, now, size);
        if opt.cl_showhud_dummy_actions != 0
            && let Some(d) = &app.dummy
        {
            if !app.exporting && !app.controls.input.scoreboard && !scoreboard::automatic(app, c, s)
            {
                let name = local.map_or_else(String::new, |id| s.name(id));
                let label = d.status(app, &fit(canvas, &name, 98., 14));
                right(&fit(canvas, &label, w * 0.40, 14), top + 60., 14, WHITE);
            }
            if d.client.state() == State::Online && !s.game_over() {
                // In short windows dock beside the movement box if the score
                // and spectator panels already occupy the lower edge.
                let side = bottom < 135.;
                let edge = if side { w - 156. } else { w };
                let bottom = if side { bottom + 71. } else { bottom };
                canvas.rounded(
                    Rect::new(edge - 38., bottom - 65., if side { 38. } else { 46. }, 65.),
                    8.,
                    BLACK.with_alpha(0.46),
                );
                for (i, active) in d.actions().into_iter().enumerate() {
                    canvas.sprite(
                        &self.hud_sheet,
                        game_rect(6 + 2 * i as i32, 6, 2, 2),
                        vec2(edge - 19., bottom - 48. + i as f32 * 31.),
                        Vec2::splat(27.),
                        0.,
                        false,
                        WHITE.with_alpha(if active { 1. } else { 0.4 }),
                    );
                }
            }
        }
        canvas.screen_layout();
        let w = canvas.size.x;
        let show_diff = opt.cl_showhud_time_cp_diff != 0;
        if let Some(split) = visible_split(c, show_diff) {
            let label = if split.finish {
                tr("Finish", "Финиш")
            } else {
                tr("Checkpoint", "Отсечка")
            };
            let msg = split_text(label, split, show_diff, s.race_precision());
            let width = canvas.width(&msg, 20);
            let y = self.event_top(app, c) + Self::broadcast_height(app, c) + 21.;
            canvas.outlined(
                &msg,
                (w - width) * 0.5,
                y,
                20,
                if split.difference > 0 { PINK } else { MINT },
            );
        }
        if opt.cl_showkillmessages != 0 || app.options.cl_show_finish_messages != 0 {
            // CInfoMessages maps the entire display to a height of 1800.
            let unit = canvas.size.y / 1800.;
            let font = (36. * unit).round().max(1.) as u16;
            let start = 30.
                + if opt.cl_showfps != 0 && !app.exporting {
                    100.
                } else {
                    0.
                };
            let own = s.local_id().map(|id| s.name(id));
            let team_ink =
                |team: i32| skin::hsl(((team - 1) as f32 * (137.50776 / 360.)).fract(), 1., 0.75);
            let ink = |name: &str, team: i32| {
                let color = settings::color(if own.as_deref() == Some(name) {
                    app.options.cl_kill_message_highlight_color
                } else {
                    app.options.cl_kill_message_normal_color
                });
                if team > 0 {
                    let tint = team_ink(team);
                    Color(std::array::from_fn(|i| color.0[i] * tint.0[i]))
                } else {
                    color
                }
            };
            for (row, (_, notice)) in c
                .race
                .notices
                .iter()
                .filter(|(at, _)| {
                    c.game_now().saturating_duration_since(*at) <= Duration::from_secs(10)
                })
                .filter(|(_, n)| {
                    if matches!(n, rivive::Notice::Finish { .. }) {
                        app.options.cl_show_finish_messages != 0
                    } else {
                        opt.cl_showkillmessages != 0
                    }
                })
                .enumerate()
            {
                use rivive::Notice;
                let y = (start + row as f32 * 46.) * unit;
                let mut x = w - 10. * unit;
                let label = |x: &mut f32, name: &str, color| {
                    *x -= canvas.width(name, font);
                    canvas.outlined(name, *x, y + 36. * unit, font, color);
                };
                let tee = |s: &Snapshot, x: f32, id: i32, emote: i32| {
                    self.player_tee(
                        (s, id, 1.),
                        vec2(x, y + 23. * unit),
                        unit,
                        if emote == 4 { 0. } else { std::f32::consts::PI },
                        Stance::default(),
                        emote,
                    );
                };
                match notice {
                    Notice::Kill {
                        portraits,
                        team,
                        killer,
                        victim,
                        weapon,
                        killer_id,
                        victim_id,
                        special,
                        blue,
                    } => {
                        let team = *team;
                        label(&mut x, victim, ink(victim, team));
                        x -= 24. * unit;
                        let flag = |x: f32, id: i32, mask| {
                            if let Some(carrier) = blue
                                && special & mask != 0
                            {
                                self.flag_icon(
                                    usize::from(*carrier == id),
                                    vec2(x, y + 16. * unit),
                                    64. * unit,
                                );
                            }
                        };
                        flag(x, *victim_id, 1);
                        tee(portraits, x, *victim_id, 1);
                        x -= 76. * unit;
                        if *weapon >= 0 {
                            let rect = self::weapon(*weapon);
                            canvas.sprite(
                                &self.game,
                                rect,
                                vec2(x, y + 28. * unit),
                                vec2(rect.w, rect.h).normalize() * 96. * unit,
                                0.,
                                false,
                                WHITE,
                            );
                        }
                        if killer_id != victim_id {
                            x -= 76. * unit;
                            flag(x - 32. * unit, *killer_id, 2);
                            tee(portraits, x, *killer_id, 4);
                            x -= 32. * unit;
                            label(&mut x, killer, ink(killer, team));
                        }
                    }
                    Notice::TeamKill {
                        team,
                        ids,
                        portraits,
                    } => {
                        label(
                            &mut x,
                            &format!("{} {team}", tr("Team", "Команда")),
                            team_ink(*team),
                        );
                        x -= 24. * unit;
                        for &id in ids.iter().rev() {
                            tee(portraits, x, id, 1);
                            x -= 44. * unit;
                        }
                    }
                    Notice::Finish {
                        portraits,
                        id,
                        name,
                        time,
                        personal,
                        server,
                        ..
                    } => {
                        let record = if *server {
                            tr("Record", "Рекорд")
                        } else if *personal {
                            tr("PB", "Личный")
                        } else {
                            tr("Finish", "Финиш")
                        };
                        label(
                            &mut x,
                            &format!(
                                "{name}   {record}   {}",
                                rivive::snapshot::format_race_time(*time, s.race_precision())
                            ),
                            MINT,
                        );
                        tee(portraits, x - 24. * unit, *id, 2);
                    }
                };
            }
        }
        if app.show_broadcasts()
            && let Some((broadcast, until)) = &c.broadcast
        {
            let remaining = until
                .saturating_duration_since(c.game_now())
                .as_secs_f32()
                .min(1.);
            for (i, line) in broadcast.lines().take(3).enumerate() {
                let label = fit(canvas, line, w * 0.75, 21);
                canvas.outlined(
                    &label,
                    (w - canvas.width(&label, 21)) * 0.5,
                    self.event_top(app, c) + 21. + i as f32 * 23.,
                    21,
                    WHITE.with_alpha(remaining),
                );
            }
        }
        self.vote_hud(app, c, s);
    }
    fn hud(&self, app: &App, c: &Client, s: &Snapshot) {
        let w = self.canvas.size.x;
        let canvas = &self.canvas;
        let local = s.local_id();
        let tr = language(app.locale);
        let report = app.reports.drawing;
        if report.is_none() {
            chat::draw(self, app, c);
        }
        if report == Some(reports::Kind::Stats) || (report.is_none() && app.controls.stats) {
            self.statboard(app, c, s);
        } else if report == Some(reports::Kind::Score)
            || app.controls.input.scoreboard
            || scoreboard::automatic(app, c, s)
        {
            self.scoreboard(app, c, s, report.is_none());
        }
        if report.is_some() {
            return;
        }
        let notice = if app.exporting {
            None
        } else if app.keys.released {
            Some(tr(
                "Mouse released  ·  F10 or click to capture",
                "Мышь свободна  ·  F10 или щелчок для захвата",
            ))
        } else {
            app.notice
                .as_ref()
                .filter(|(_, t)| t.elapsed().as_secs_f32() < 1.6)
                .map(|(s, _)| s.as_str())
        };
        if let Some(label) = notice {
            let label = fit(canvas, label, w - 48., 18);
            let width = canvas.width(&label, 18) + 30.;
            let split = visible_split(c, app.hud.cl_showhud_time_cp_diff != 0).is_some();
            let top = self.below_status(app).max(
                self.event_top(app, c)
                    + Self::broadcast_height(app, c)
                    + if split { 30. } else { 0. },
            );
            canvas.rounded(
                Rect::new((w - width) * 0.5, top, width, 34.),
                8.,
                BLACK.with_alpha(0.55),
            );
            center(canvas, &label, w * 0.5, top + 23., 18, WHITE);
        }
        if !app.keys.game_menu
            && !app.controls.input.scoreboard
            && !scoreboard::automatic(app, c, s)
            && let Some(msg) = Self::recording_label(app, c)
        {
            let x = (w - canvas.width(msg, 14)) * 0.5;
            let y = if app.hud.cl_showhud_timer != 0
                || s.round_info().is_some_and(|g| g.sudden_death)
            {
                32. * canvas.hud_scale(app.keys.camera.cl_hud_scale) + 16.
            } else {
                22.
            };
            canvas.draw_circle(x - 10., y - 5., 4., Color::from_hex(0xff5959));
            canvas.outlined(msg, x, y, 14, WHITE);
        }
        if let Some(info) = c.playback() {
            if !app.exporting {
                demos::draw(canvas, c, app, info);
            }
            return;
        }
        if s.game_over()
            || s.spectating()
            || s.spectator_view().is_some()
            || app.controls.input.scoreboard
            || app.keys.released
            || app.keys.overlay_open()
            || !app.keys.focused
            || app.controls.chat.is_some()
        {
            return;
        }
        let weapon = local
            .and_then(|id| s.get(CHARACTER, id))
            .map_or(1, |ch| ch[19]);
        self.draw_cursor(weapon, app.cursor_screen(), 1.);
        if app.controls.icons {
            self.emote_wheel(s, app.keys.emote_cursor, c.eye_wheel_allowed());
        }
    }

    fn draw_cursor(&self, weapon: i32, position: Vec2, alpha: f32) {
        // CHud::RenderCursor uses a 64-unit diagonal at zoom 1.
        let scale = View::new(Vec2::ZERO, 1., self.canvas.size).scale;
        let row = match weapon {
            0 => 0,
            2 => 6,
            3 => 8,
            4 => 12,
            5 => 10,
            _ => 4,
        };
        self.canvas.sprite(
            &self.game,
            game_rect(0, row, 2, 2),
            position,
            Vec2::splat(64. * std::f32::consts::FRAC_1_SQRT_2 * scale),
            0.,
            false,
            WHITE.with_alpha(alpha),
        );
    }
}

const ICON_CORNERS: [Vec2; 4] = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE];

fn overhead_emote(p: Vec2, z: f32, t: f32, alpha: f32) -> Option<([Vec2; 4], f32)> {
    use std::f32::consts::{FRAC_PI_6, TAU};

    if !(0.0..2.0).contains(&t) {
        return None;
    }
    let h = (t * 10.).min(1.);
    let angle = if t < 0.2 {
        FRAC_PI_6 * (TAU * (t * 5.)).sin()
    } else {
        0.
    };
    let rotation = Vec2::from_angle(angle);
    let center = p - Vec2::Y * ((23. + 32. * h) * z);
    // DDNet's Vulkan shader rotates the square before the projection scales Y.
    let size = vec2(1., h) * (64. * z);
    let points = ICON_CORNERS.map(|v| center + rotation.rotate(v - Vec2::splat(0.5)) * size);
    Some((points, alpha * ((2. - t) * 5.).min(1.)))
}

#[cfg(test)]
mod hud_tests {
    use super::*;
    #[test]
    #[ignore = "requires a graphics adapter"]
    fn hook_culling_keeps_links_crossing_the_screen() -> Result<()> {
        let size = Vec2::splat(128.);
        let r = Renderer::new(Canvas::new(vulkan::Gpu::new(None)?, size)?)?;
        let view = View {
            center: size * 0.5,
            half: size * 0.5,
            scale: 1.,
        };
        let start = vec2(-100., 64.);
        r.player_hook(view, start, Some([-30., 64.]), WHITE);
        assert!(r.canvas.frame.borrow().vertices.is_empty());
        r.player_hook(view, start, Some([222., 64.]), WHITE);
        // The visible centers are 126, 102, 78, 54, 30 and 6. Clipping
        // must not restart the chain at the edge or move its spacing.
        let frame = r.canvas.frame.borrow();
        assert_eq!(frame.vertices.len(), 6 * 4);
        for (i, quad) in frame.vertices.as_chunks::<4>().0.iter().enumerate() {
            let x = (quad[0].position[0] + quad[3].position[0]) * 0.5;
            assert!((x - (62. - i as f32 * 24.) / 64.).abs() < 0.0001);
        }
        Ok(())
    }

    #[test]
    fn overhead_emote_grows_vertically_and_swings_for_ten_ticks() {
        let p = vec2(80., 200.);
        let frame = |t| overhead_emote(p, 2., t, 1.).unwrap().0;
        let a = frame(0.05);
        assert_eq!((a[0] + a[3]) * 0.5, p - vec2(0., 78.));
        // At +30 degrees the horizontal edge is rotated before Y is halved.
        assert!((a[1] - a[0]).distance(vec2(110.85125, 32.)) < 0.001);
        assert!(frame(0.1)[2].distance(p + vec2(-64., -46.)) < 0.001);
        let b = frame(0.15);
        assert!((b[1] - b[0]).distance(vec2(110.85125, -64.)) < 0.001);
        assert_eq!(frame(0.2)[0], p + vec2(-64., -174.));
    }

    #[test]
    fn overhead_emote_fades_at_full_size_and_expires_after_two_seconds() {
        let frame = |t| overhead_emote(Vec2::ZERO, 1., t, 0.4);
        let (points, alpha) = frame(1.8).unwrap();
        assert_eq!(alpha, 0.4);
        let (late, alpha) = frame(1.9).unwrap();
        assert_eq!(late, points);
        assert_eq!(late[3] - late[0], Vec2::splat(64.));
        assert!((alpha - 0.2).abs() < 0.00001);
        assert!(frame(2.).is_none());
    }

    #[test]
    fn hud_waits_one_second_for_watchers_and_resets_after_switches() {
        let mut delay = WatchDelay::default();
        assert!(!delay.visible(Some(1), 200, 1));
        assert!(!delay.visible(Some(1), 249, 2));
        assert!(delay.visible(Some(1), 250, 1));
        assert!(!delay.visible(Some(2), 251, 1));
        assert!(delay.visible(Some(2), 301, 1));
        assert!(!delay.visible(Some(2), 230, 1));
        assert!(!delay.visible(Some(2), 250, 0));
        assert!(!delay.visible(Some(2), 276, 1));
        assert!(delay.visible(Some(2), 300, 1));
    }

    #[test]
    fn checkpoint_hud_keeps_milliseconds_without_making_up_a_time() {
        let mut split = rivive::Split {
            time: None,
            difference: -747,
            finish: false,
            received: Instant::now(),
        };
        assert_eq!(split_text("CP", &split, true, 2), "CP   -0.747");
        split.difference = 1;
        assert_eq!(split_text("CP", &split, true, 2), "CP   +0.001");
        split.time = Some(42010);
        split.difference = 540;
        assert_eq!(split_text("CP", &split, true, 2), "CP   00:42.01   +0.54");
        assert_eq!(split_text("CP", &split, false, 2), "CP   00:42.01");
        split.difference = -1999;
        assert_eq!(split_text("CP", &split, true, 0), "CP   00:42   -1");
        assert_eq!(split_text("CP", &split, true, 2), "CP   00:42.01   -1.99");
        assert_eq!(split_text("CP", &split, true, 3), "CP   00:42.010   -1.999");
    }
}
