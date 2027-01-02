//! Teeworlds map layers. Coordinates in quads and envelopes use 22.10
//! fixed point. Tile and group offsets are already in world units.
mod clips;
mod coverage;
pub(super) use coverage::Coverage;
mod sounds;
use super::{
    assets::MAPRES,
    canvas::{Canvas, Color, Texture},
};
use anyhow::{Context, Result, ensure};
use glam::{UVec2, Vec2, Vec4, uvec2, vec2, vec4};
use rivive::map::Datafile;
pub(super) use sounds::Ambient;

#[derive(Clone, Copy)]
pub struct View {
    pub center: Vec2,
    pub half: Vec2,
    pub scale: f32,
}
impl View {
    pub fn new(center: Vec2, zoom: f32, size: Vec2) -> Self {
        let base = (size.x * size.y / 1_150_000.)
            .sqrt()
            .max(size.x / 1500.)
            .max(size.y / 1050.);
        Self {
            center,
            half: size * 0.5,
            scale: base / zoom,
        }
    }
    pub fn screen(&self, p: Vec2) -> Vec2 {
        self.half + (p - self.center) * self.scale
    }
    pub fn tiles(&self) -> (std::ops::RangeInclusive<i32>, std::ops::RangeInclusive<i32>) {
        let ext = self.half / self.scale;
        let lo = ((self.center - ext) / 32.).floor().as_ivec2();
        let hi = ((self.center + ext) / 32.).floor().as_ivec2();
        (lo.x..=hi.x, lo.y..=hi.y)
    }

    fn clip_tiles(&self, rect @ [x, y, w, h]: [i32; 4], clip: Vec4) -> Option<[i32; 4]> {
        // The overview shader interpolates across the original rectangle.
        if i64::from(w) * i64::from(h) > 65_536 {
            return Some(rect);
        }
        // Use the group's parallax camera and include the scissor's rounding
        // margin. Intersect after extending the map borders, even outside it.
        let tile = |p: Vec2| {
            (((p - self.half) / self.scale + self.center) / 32.)
                .floor()
                .as_ivec2()
        };
        let lo = tile(vec2(clip.x, clip.y) - 1.).max(glam::ivec2(x, y));
        let hi = tile(vec2(clip.z, clip.w) + 1.).min(glam::ivec2(x + (w - 1), y + (h - 1)));
        if lo.cmpgt(hi).any() {
            return None;
        }
        let size = hi - lo + 1;
        Some([lo.x, lo.y, size.x, size.y])
    }

    // DDNet repeats the outermost cells, including corners. Only cull a
    // side if there is an empty row or column between it and the content.
    pub(super) fn tile_rect(
        &self,
        size: UVec2,
        [left, top, right, bottom]: [i32; 4],
    ) -> Option<[i32; 4]> {
        if right < left || bottom < top {
            return None;
        }
        let (xs, ys) = self.tiles();
        let mut lo = glam::ivec2(*xs.start(), *ys.start());
        let mut hi = glam::ivec2(*xs.end(), *ys.end());
        if left > 0 {
            lo.x = lo.x.max(left);
        }
        if top > 0 {
            lo.y = lo.y.max(top);
        }
        if right < size.x as i32 - 1 {
            hi.x = hi.x.min(right);
        }
        if bottom < size.y as i32 - 1 {
            hi.y = hi.y.min(bottom);
        }
        let w = hi.x.checked_sub(lo.x)?.checked_add(1)?;
        let h = hi.y.checked_sub(lo.y)?.checked_add(1)?;
        (w > 0 && h > 0).then_some([lo.x, lo.y, w, h])
    }
}
pub(super) fn tile_cells(
    size: UVec2,
    [x0, y0, w, h]: [i32; 4],
    mut draw: impl FnMut(i32, i32, usize),
) {
    if size.min_element() == 0 || i64::from(w) * i64::from(h) > 1_000_000 {
        return;
    }
    for y in y0..=y0 + (h - 1) {
        let row = y.clamp(0, size.y as i32 - 1) as usize * size.x as usize;
        for x in x0..=x0 + (w - 1) {
            draw(x, y, row + x.clamp(0, size.x as i32 - 1) as usize);
        }
    }
}

struct Group {
    offset: Vec2,
    parallax: Vec2,
    clip: Option<(Vec2, Vec2)>,
    layers: std::ops::Range<usize>,
}
struct Quad {
    points: [Vec2; 4],
    pivot: Vec2,
    uv: [Vec2; 4],
    colors: [Vec4; 4],
    bounds: [Vec2; 2],
    pos_env: [i32; 2],
    color_env: [i32; 2],
}
impl Quad {
    fn decode(q: &[i32; 38]) -> Self {
        let points = std::array::from_fn(|i| pair(q, i * 2) / 1024.);
        let min = points.into_iter().reduce(Vec2::min).unwrap();
        let max = points.into_iter().reduce(Vec2::max).unwrap();
        Self {
            points,
            pivot: pair(q, 8) / 1024.,
            uv: std::array::from_fn(|i| pair(q, 26 + i * 2) / 1024.),
            colors: std::array::from_fn(|i| four(q, 10 + i * 4) / 255.),
            bounds: [min, max],
            pos_env: [q[34], q[35]],
            color_env: [q[36], q[37]],
        }
    }
}
enum Layer {
    Tiles {
        size: UVec2,
        tiles: Vec<[u8; 2]>,
        grid: Option<wgpu::BindGroup>,
        occupied: Coverage,
        color: Vec4,
        env: [i32; 2],
        image: i32,
    },
    Quads {
        quads: Vec<Quad>,
        clips: Vec<clips::Cluster>,
        visibility: clips::Visibility,
        image: i32,
    },
    Other,
}
struct Tangents {
    in_x: Vec4,
    in_y: Vec4,
    out_x: Vec4,
    out_y: Vec4,
}
impl Tangents {
    fn read(data: &[u8]) -> Option<Self> {
        let w: Vec<_> = words(data).take(16).collect();
        if w.len() != 16 {
            return None;
        }
        Some(Self {
            in_x: four(&w, 0),
            in_y: four(&w, 4) / 1024.,
            out_x: four(&w, 8),
            out_y: four(&w, 12) / 1024.,
        })
    }
}
struct Point {
    tangents: Option<Tangents>,
    time: i32,
    curve: i32,
    values: Vec4,
}
type Envelope = Vec<Point>;
pub struct Scene {
    groups: Vec<Group>,
    layers: Vec<Layer>,
    detail_layers: Vec<bool>,
    pub opacity: f32,
    pub detail: bool,
    pub quads: bool,
    clip_groups: bool,
    debug: clips::Debug,
    images: Vec<Option<Texture>>,
    envelopes: Vec<Envelope>,
    split: usize,
    pub(super) sounds: sounds::Soundscape,
}
fn words(data: &[u8]) -> impl Iterator<Item = i32> + '_ {
    data.as_chunks::<4>()
        .0
        .iter()
        .map(|b| i32::from_le_bytes(*b))
}
fn pair(w: &[i32], i: usize) -> Vec2 {
    vec2(w[i] as f32, w[i + 1] as f32)
}
fn four(w: &[i32], i: usize) -> Vec4 {
    Vec4::from_array(std::array::from_fn(|k| w[i + k] as f32))
}
fn rgba(v: Vec4) -> Color {
    Color(v.clamp(Vec4::ZERO, Vec4::ONE).to_array())
}
fn evaluate(points: &[Point], time: i64, default: Vec4) -> Vec4 {
    let Some(last) = points.last() else {
        return default;
    };
    if last.time <= 0 {
        return last.values;
    }
    let time = time.rem_euclid(last.time as i64) as i32;
    let i = points.partition_point(|p| p.time <= time);
    if i == 0 || i >= points.len() {
        return last.values;
    }
    let (a, b) = (&points[i - 1], &points[i]);
    let t = (time - a.time) as f32 / (b.time - a.time) as f32;
    if a.curve == 5
        && let (Some(left), Some(right)) = (&a.tangents, &b.tangents)
    {
        let span = (b.time - a.time) as f32;
        // Solve time independently for each channel. Control points may
        // coincide and the derivative can vanish, so use bounded bisection.
        let cubic = |a: f32, b: f32, c: f32, d: f32, u: f32| {
            let v = 1. - u;
            v * v * v * a + 3. * v * v * u * b + 3. * v * u * u * c + u * u * u * d
        };
        if t == 0. {
            return a.values;
        }
        return Vec4::from_array(std::array::from_fn(|k| {
            let p = (left.out_x[k] / span).clamp(0., 1.);
            let q = (1. + right.in_x[k] / span).clamp(0., 1.);
            let (mut lo, mut hi) = (0., 1.);
            for _ in 0..22 {
                let mid = (lo + hi) * 0.5;
                let x = cubic(0., p, q, 1., mid);
                if x == t {
                    lo = mid;
                    hi = mid;
                    break;
                }
                if x < t {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            cubic(
                a.values[k],
                a.values[k] + left.out_y[k],
                b.values[k] + right.in_y[k],
                b.values[k],
                (lo + hi) * 0.5,
            )
        }));
    }
    let weight = match a.curve {
        0 => 0.,
        2 => t * t * t,
        3 => 1. - (1. - t).powi(3),
        4 => t * t * (3. - 2. * t),
        _ => t,
    };
    a.values.lerp(b.values, weight)
}

impl Scene {
    pub fn configure(&mut self, options: &super::settings::Options) {
        self.opacity = 1. - options.cl_overlay_entities as f32 / 100.;
        self.detail = options.gfx_high_detail != 0;
        self.quads = options.cl_showquads != 0;
        self.clip_groups = options.gfx_noclip == 0;
        self.debug = options.into();
    }
    pub fn has_art(&self) -> bool {
        self.layers.iter().any(|l| !matches!(l, Layer::Other))
    }
    pub fn load(canvas: &Canvas, bytes: &[u8]) -> Result<Self> {
        let file = Datafile::parse(bytes)?;
        let mut scene = Self {
            groups: vec![],
            layers: vec![],
            detail_layers: vec![],
            opacity: 1.,
            detail: true,
            quads: true,
            clip_groups: true,
            debug: Default::default(),
            images: vec![],
            envelopes: vec![],
            split: usize::MAX,
            sounds: Default::default(),
        };
        let mut env_specs = Vec::new();
        let mut env_points = &[][..];
        let bezier_kind =
            file.extended_type(uuid::uuid!("3ab4f84d-d9cc-3c78-b585-0d6ccdb2e25c"))?;
        let mut bezier_points = &[][..];
        let mut budget = 320usize * 1024 * 1024;
        let mut charge = |n: usize| -> Result<()> {
            budget = budget
                .checked_sub(n)
                .context("visual data budget exceeded")?;
            Ok(())
        };
        for item in file.items() {
            let (kind, raw) = item?;
            if Some(kind) == bezier_kind {
                bezier_points = raw;
                continue;
            }
            if kind == 6 {
                env_points = raw;
                continue;
            }
            if !(2..=5).contains(&kind) {
                continue;
            }
            let w: Vec<_> = words(raw).take(24).collect();
            match kind {
                2 => {
                    ensure!(
                        w.len() >= 6 && scene.images.len() < 128,
                        "invalid image descriptor"
                    );
                    let image = if w[3] != 0 {
                        let name = file.block(w[4] as usize, 256)?;
                        let name = std::str::from_utf8(&name)?.trim_end_matches('\0');
                        if let Some((_, png)) = MAPRES.iter().find(|(key, _)| *key == name) {
                            let decoded =
                                image::load_from_memory_with_format(png, image::ImageFormat::Png)?
                                    .into_rgba8();
                            charge(decoded.len())?;
                            Some(canvas.gpu.texture(
                                decoded.width(),
                                decoded.height(),
                                Some(&decoded),
                                true,
                            ))
                        } else {
                            None
                        }
                    } else {
                        ensure!(
                            (1..=8192).contains(&w[1]) && (1..=8192).contains(&w[2]),
                            "invalid texture dimensions"
                        );
                        let len = w[1] as usize * w[2] as usize * 4;
                        charge(len)?;
                        let data = file.block(w[5] as usize, len)?;
                        ensure!(data.len() == len, "invalid RGBA image");
                        Some(
                            canvas
                                .gpu
                                .texture(w[1] as u32, w[2] as u32, Some(&data), true),
                        )
                    };
                    scene.images.push(image);
                }
                3 => {
                    ensure!(
                        w.len() >= 4 && env_specs.len() < 4096 && w[2] >= 0 && w[3] >= 0,
                        "invalid envelope"
                    );
                    env_specs.push((w[0], w[2] as usize, w[3] as usize, w[1]));
                }
                4 => {
                    ensure!(
                        w.len() >= 7 && scene.groups.len() < 1024 && w[5] >= 0 && w[6] >= 0,
                        "invalid group"
                    );
                    let clip = if w.len() >= 12 && w[7] != 0 {
                        Some((pair(&w, 8), pair(&w, 10)))
                    } else {
                        None
                    };
                    scene.groups.push(Group {
                        offset: pair(&w, 1),
                        parallax: pair(&w, 3) / 100.,
                        clip,
                        layers: w[5] as usize..w[5] as usize + w[6] as usize,
                    });
                }
                5 => {
                    ensure!(w.len() >= 3 && scene.layers.len() < 4096, "invalid layer");
                    let layer = match w[1] {
                        2 if w.len() >= 15 && w[6] == 0 => {
                            ensure!(w[4] > 0 && w[5] > 0, "invalid tile dimensions");
                            let size = uvec2(w[4] as u32, w[5] as u32);
                            let n = size.x as usize * size.y as usize;
                            ensure!(n <= 16 * 1024 * 1024, "oversized tile layer");
                            charge(4 * n)?;
                            let raw = file.block(w[14] as usize, n * 4)?;
                            let mut tiles = Vec::with_capacity(n);
                            for t in raw.as_chunks::<4>().0 {
                                let count = if w[3] >= 4 { t[2] as usize + 1 } else { 1 };
                                ensure!(tiles.len() + count <= n, "tile run too long");
                                tiles.extend(std::iter::repeat_n([t[0], t[1]], count));
                            }
                            ensure!(tiles.len() == n, "missing decorative tiles");
                            let mut occupied = Coverage::new(size);
                            for (i, _) in tiles.iter().enumerate().filter(|(_, t)| t[0] != 0) {
                                occupied.add(i % size.x as usize, i / size.x as usize);
                            }
                            Layer::Tiles {
                                grid: None,
                                occupied,
                                size,
                                tiles,
                                color: four(&w, 7) / 255.,
                                env: [w[11], w[12]],
                                image: w[13],
                            }
                        }
                        3 if w.len() >= 7 => {
                            ensure!((0..=65536).contains(&w[4]), "invalid quad count");
                            let len = w[4] as usize * 152;
                            charge(len)?;
                            let mut quads = Vec::with_capacity(w[4] as usize);
                            if len > 0 {
                                let raw = file.block(w[5] as usize, len)?;
                                ensure!(raw.len() == len, "incomplete quads");
                                for quad in raw.as_chunks::<152>().0 {
                                    let mut iter = words(quad);
                                    let raw_quad = std::array::from_fn(|_| iter.next().unwrap());
                                    quads.push(Quad::decode(&raw_quad));
                                }
                            }
                            Layer::Quads {
                                quads,
                                clips: Vec::new(),
                                visibility: Default::default(),
                                image: w[6],
                            }
                        }
                        _ => {
                            if w[1] == 2 && w.get(6) == Some(&1) {
                                scene.split = scene.layers.len();
                            }
                            Layer::Other
                        }
                    };
                    scene.detail_layers.push(w[2] & 1 != 0);
                    scene.layers.push(layer);
                }
                _ => {}
            }
        }
        let stride = if env_specs.iter().any(|e| e.0 >= 3) {
            88
        } else {
            24
        };
        let mut extrema = Vec::new();
        for (_, first, n, channels) in env_specs {
            ensure!(first + n <= env_points.len() / stride, "truncated envelope");
            charge(n * std::mem::size_of::<Point>())?;
            let mut env = Vec::new();
            for (i, point) in env_points[first * stride..(first + n) * stride]
                .chunks_exact(stride)
                .enumerate()
            {
                let w: Vec<_> = words(point).take(6).collect();
                ensure!(w[0] >= 0, "negative point time");
                let tangents = if stride == 88 {
                    Tangents::read(&point[24..])
                } else if bezier_points.len() / 64 == env_points.len() / 24 {
                    Tangents::read(&bezier_points[(first + i) * 64..])
                } else {
                    None
                };
                env.push(Point {
                    tangents,
                    time: w[0],
                    curve: w[1],
                    values: four(&w, 2) / 1024.,
                });
            }
            ensure!(env.is_sorted_by_key(|p| p.time), "unsorted envelope");
            extrema.push(if channels == 3 {
                clips::extrema(&env)
            } else {
                None
            });
            scene.envelopes.push(env);
        }
        let mut total = 0;
        for g in &scene.groups {
            ensure!(
                g.layers.end <= scene.layers.len(),
                "invalid layer group range"
            );
            total += g.layers.len();
            ensure!(total <= 4096, "too many layers");
        }
        for l in &mut scene.layers {
            if let Layer::Quads {
                quads,
                clips,
                visibility,
                ..
            } = l
            {
                *clips = clips::clusters(quads, &extrema);
                *visibility = clips::Visibility::new(quads, &extrema);
            }
            if let Layer::Tiles {
                size,
                tiles,
                grid,
                image,
                occupied,
                ..
            } = l
                && !occupied.is_empty()
            {
                let atlas = if *image < 0 {
                    &canvas.white
                } else if let Some(Some(t)) = scene.images.get(*image as usize) {
                    t
                } else {
                    continue;
                };
                *grid = canvas.gpu.tile_map(atlas, *size, tiles);
            }
        }
        scene.sounds = sounds::Soundscape::read(&file, &scene.groups).unwrap_or_default();
        Ok(scene)
    }
    fn env(&self, key: [i32; 2], time: i64, default: Vec4) -> Vec4 {
        self.envelopes
            .get(key[0] as usize)
            .map_or(default, |e| evaluate(e, time + i64::from(key[1]), default))
    }

    pub fn draw(&self, canvas: &Canvas, view: View, zoom: f32, time: i64, foreground: bool) {
        self.draw_layers(canvas, view, zoom, time, foreground, None);
    }
    pub(super) fn draw_background(
        &self,
        canvas: &Canvas,
        view: View,
        zoom: f32,
        time: i64,
        options: &super::settings::Options,
    ) {
        self.draw_layers(canvas, view, zoom, time, false, Some(options));
    }
    fn draw_layers(
        &self,
        canvas: &Canvas,
        view: View,
        zoom: f32,
        time: i64,
        foreground: bool,
        background: Option<&super::settings::Options>,
    ) {
        let opacity = if background.is_some() {
            1.
        } else {
            self.opacity
        };
        let detail = background.map_or(self.detail, |o| o.gfx_high_detail != 0);
        let quads_enabled = background.map_or(self.quads, |o| o.cl_showquads != 0);
        let tiles_enabled = background.is_none_or(|o| o.cl_background_show_tiles_layers != 0);
        let mut emitted = 0;
        let clipping = background.map_or(self.clip_groups, |o| o.gfx_noclip == 0);
        let debug = background.map_or(self.debug, clips::Debug::from);
        for (number, group) in self.groups.iter().enumerate() {
            let clip = if let Some((p, size)) = group.clip.filter(|_| clipping) {
                let lo = view.screen(p).max(Vec2::ZERO);
                let hi = view.screen(p + size).min(view.half * 2.);
                if hi.x <= lo.x || hi.y <= lo.y {
                    continue;
                }
                if debug.groups && (foreground || background.is_some()) {
                    let color = Color::from_hex(0x56eaba);
                    for y in [lo.y, hi.y] {
                        canvas.draw_line(lo.x, y, hi.x, y, 2., color);
                    }
                    for x in [lo.x, hi.x] {
                        canvas.draw_line(x, lo.y, x, hi.y, 2., color);
                    }
                    canvas.outlined(&format!("Group {number}"), lo.x + 4., lo.y + 16., 13, color);
                }
                vec4(lo.x, lo.y, hi.x, hi.y)
            } else {
                vec4(0., 0., view.half.x * 2., view.half.y * 2.)
            };
            let parallax_zoom = group.parallax.max_element().clamp(0., 1.);
            let camera = View {
                center: view.center * group.parallax + group.offset,
                scale: view.scale * zoom / (1. + parallax_zoom * (zoom - 1.)),
                ..view
            };
            for index in group.layers.clone() {
                if (index > self.split) != foreground {
                    continue;
                }
                let layer = &self.layers[index];
                if (!detail && self.detail_layers[index])
                    || (!quads_enabled && matches!(layer, Layer::Quads { .. }))
                    || (!tiles_enabled && matches!(layer, Layer::Tiles { .. }))
                {
                    continue;
                }
                let image = match layer {
                    Layer::Tiles { image, .. } | Layer::Quads { image, .. } => *image,
                    Layer::Other => continue,
                };
                let texture = self.images.get(image as usize).and_then(Option::as_ref);
                if image >= 0 && texture.is_none() {
                    continue;
                }
                let mut add = |points: [Vec2; 4], uv: [Vec2; 4], colors: [Color; 4]| {
                    canvas.quad(texture, points, uv, colors, Some(clip));
                    emitted += 1;
                };
                match layer {
                    Layer::Tiles {
                        size,
                        tiles,
                        grid,
                        occupied,
                        color,
                        env,
                        ..
                    } => {
                        let mut tint = rgba(*color * self.env(*env, time, Vec4::ONE));
                        tint.0[3] *= opacity;
                        if tint.0[3] <= 0. {
                            continue;
                        }
                        let Some(rect) = (if grid.is_some() && !debug.tiles {
                            occupied.visible(camera, *size)
                        } else {
                            camera.tile_rect(*size, occupied.bounds)
                        }) else {
                            continue;
                        };
                        let rect = if clipping && group.clip.is_some() && !debug.tiles {
                            let Some(rect) = camera.clip_tiles(rect, clip) else {
                                continue;
                            };
                            rect
                        } else {
                            rect
                        };
                        if grid
                            .as_ref()
                            .is_some_and(|grid| canvas.tile_layer(grid, camera, clip, tint, rect))
                        {
                            if clip == vec4(0., 0., canvas.size.x, canvas.size.y)
                                && let Some(atlas) = texture.and_then(|t| t.solids.as_deref())
                            {
                                canvas.frame.borrow_mut().consider_cover(
                                    atlas,
                                    *size,
                                    tiles,
                                    &canvas.white.binding,
                                );
                            }
                            emitted += 1;
                        } else {
                            let cell = 32. * camera.scale;
                            tile_cells(*size, rect, |x, y, i| {
                                let [id, flags] = tiles[i];
                                if id == 0 {
                                    return;
                                }
                                let p = camera.screen(vec2(x as f32, y as f32) * 32.);
                                let dx = vec2(cell, 0.);
                                let dy = vec2(0., cell);
                                add(
                                    [p, p + dx, p + dy, p + dx + dy],
                                    tile_uv(id, flags),
                                    [tint; 4],
                                );
                            });
                        }
                        if debug.tiles {
                            let [x, y, r, b] = occupied.bounds;
                            clips::draw(
                                canvas,
                                camera,
                                clip,
                                [
                                    vec2(x as f32, y as f32) * 32.,
                                    vec2((r + 1) as f32, (b + 1) as f32) * 32.,
                                ],
                                0xff8000,
                                &format!("Group {number} LayerId {index}"),
                            );
                        }
                    }
                    Layer::Quads {
                        quads,
                        clips,
                        visibility,
                        ..
                    } => {
                        let world_min =
                            (vec2(clip.x, clip.y) - camera.half) / camera.scale + camera.center;
                        let world_max =
                            (vec2(clip.z, clip.w) - camera.half) / camera.scale + camera.center;
                        let env_count = self.envelopes.len();
                        // Adjacent decorations often share the same animation.
                        // Offsets are part of the key, time is fixed for this draw.
                        let sample = |default| {
                            let mut last = None;
                            move |key| {
                                if let Some((previous, value)) = last
                                    && key == previous
                                {
                                    return value;
                                }
                                let value = self.env(key, time, default);
                                last = Some((key, value));
                                value
                            }
                        };
                        let mut position = sample(Vec4::ZERO);
                        let mut color = sample(Vec4::ONE);
                        for q in visibility.candidates(quads, world_min, world_max) {
                            let animated = q.pos_env[0] >= 0 && (q.pos_env[0] as usize) < env_count;
                            let points = if !animated {
                                if q.bounds[1].x < world_min.x
                                    || q.bounds[0].x > world_max.x
                                    || q.bounds[1].y < world_min.y
                                    || q.bounds[0].y > world_max.y
                                {
                                    continue;
                                }
                                q.points.map(|p| camera.screen(p))
                            } else {
                                let pos = position(q.pos_env);
                                let shift = pos.truncate().truncate();
                                if pos.z == 0. {
                                    if q.bounds[1].x + shift.x < world_min.x
                                        || q.bounds[0].x + shift.x > world_max.x
                                        || q.bounds[1].y + shift.y < world_min.y
                                        || q.bounds[0].y + shift.y > world_max.y
                                    {
                                        continue;
                                    }
                                    q.points.map(|p| camera.screen(p + shift))
                                } else {
                                    let rot = Vec2::from_angle(pos.z.to_radians());
                                    let points = q.points.map(|p| {
                                        camera.screen(rot.rotate(p - q.pivot) + q.pivot + shift)
                                    });
                                    if points.iter().all(|p| p.x < clip.x)
                                        || points.iter().all(|p| p.x > clip.z)
                                        || points.iter().all(|p| p.y < clip.y)
                                        || points.iter().all(|p| p.y > clip.w)
                                    {
                                        continue;
                                    }
                                    points
                                }
                            };
                            let mut tint =
                                if q.color_env[0] >= 0 && (q.color_env[0] as usize) < env_count {
                                    color(q.color_env)
                                } else {
                                    Vec4::ONE
                                };
                            tint.w *= opacity;
                            if tint.w <= 0. {
                                continue;
                            }
                            add(points, q.uv, q.colors.map(|c| rgba(c * tint)));
                        }
                        if debug.quads || debug.clusters {
                            debug.draw_quads(canvas, camera, clip, (number, index), clips);
                        }
                    }
                    Layer::Other => {}
                }
                if emitted > 80000 {
                    return;
                }
            }
        }
    }
}

pub(super) fn tile_uv(id: u8, flags: u8) -> [Vec2; 4] {
    let origin = vec2((id % 16) as f32, (id / 16) as f32);
    let mut corners = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE];
    if flags & 1 != 0 {
        corners.swap(0, 1);
        corners.swap(2, 3);
    }
    if flags & 2 != 0 {
        corners.swap(0, 2);
        corners.swap(1, 3);
    }
    if flags & 8 != 0 {
        corners = [corners[2], corners[0], corners[3], corners[1]];
    }
    corners.map(|p| (origin + p * 0.98 + Vec2::splat(0.01)) / 16.)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_clip_limits_tiles_but_preserves_overview_and_repeated_borders() {
        let camera = View {
            half: vec2(512., 384.),
            center: Vec2::ZERO,
            scale: 2.,
        };
        let rect = [-8, -6, 17, 13];
        let clip = vec4(63.8, 63.8, 128.2, 128.2);
        assert_eq!(camera.clip_tiles(rect, clip), Some([-8, -6, 3, 3]));
        assert_eq!(camera.clip_tiles([0, 0, 9, 7], clip), None);
        let overview = [-512, -512, 1024, 1024];
        assert_eq!(camera.clip_tiles(overview, clip), Some(overview));
    }
    #[test]
    fn border_cells_repeat_only_occupied_edges() {
        let view = View {
            center: Vec2::splat(32.),
            half: Vec2::splat(63.),
            scale: 1.,
        };
        let size = uvec2(2, 2);
        let rect = view.tile_rect(size, [0, 0, 1, 1]).unwrap();
        assert_eq!(rect, [-1, -1, 4, 4]);
        let mut indices = Vec::new();
        tile_cells(size, rect, |_, _, i| indices.push(i));
        assert_eq!(indices, [0, 0, 1, 1, 0, 0, 1, 1, 2, 2, 3, 3, 2, 2, 3, 3]);
        assert_eq!(view.tile_rect(size, [1, 0, 1, 0]), Some([1, -1, 2, 2]));
        assert_eq!(view.tile_rect(size, [2, 2, -1, -1]), None);
        let outside = View {
            center: Vec2::splat(-96.),
            ..view
        };
        assert_eq!(outside.tile_rect(size, [1, 1, 1, 1]), None);
        assert_eq!(outside.tile_rect(size, [0, 0, 0, 0]), Some([-5, -5, 4, 4]));
    }

    #[test]
    #[ignore = "requires Vulkan"]
    fn overview_matches_tile_quads_and_handles_extreme_zoom() -> Result<()> {
        use super::super::vulkan::{Capture, Gpu};
        let size = vec2(128., 64.);
        let mut c = Canvas::new(Gpu::new(None)?, size)?;
        let capture = Capture::new(&c.gpu, 128, 64)?;
        let mut rgba = Vec::new();
        for y in 0..256u32 {
            for x in 0..256u32 {
                rgba.extend([x as u8, y as u8, ((x + y) % 16 * 15) as u8, 255]);
            }
        }
        let atlas = c.gpu.texture(256, 256, Some(&rgba), false);
        let cells = [
            [81, 0],
            [41, 1],
            [19, 2],
            [16, 8],
            [22, 9],
            [0, 0],
            [46, 10],
            [220, 11],
        ];
        let grid = c.gpu.tile_map(&atlas, uvec2(4, 2), &cells).unwrap();
        let clip = vec4(0., 0., size.x, size.y);
        let mut pixels = Vec::new();
        for (scale, rect) in [
            (1., [0, 0, 4, 2]),
            (1., [-128, -128, 260, 258]),
            (1. / 240., [-500, -250, 1004, 502]),
            (1. / 2000., [-50000, -50000, 100004, 100002]),
        ] {
            c.begin(size);
            let view = View {
                center: size * 0.5,
                half: size * 0.5,
                scale,
            };
            assert!(c.tile_layer(&grid, view, clip, Color([1., 0.8, 0.9, 0.7]), rect));
            let frame = c.frame.get_mut();
            assert_eq!(
                frame.batches.last().unwrap().indices.end,
                if pixels.is_empty() { 48 } else { 6 }
            );
            let mut out = Vec::new();
            capture.render(&mut c.gpu, frame, &mut out)?;
            assert_ne!(&out[..4], &out[out.len() - 4..]);
            pixels.push(out);
        }
        let error = pixels[0]
            .iter()
            .zip(&pixels[1])
            .map(|(x, y)| x.abs_diff(*y) as usize)
            .sum::<usize>();
        assert!(error < pixels[0].len() / 4, "overview diverged by {error}");
        Ok(())
    }
    #[test]
    #[ignore = "requires Vulkan and ../ddnet/data/maps"]
    fn render_original_maps() -> Result<()> {
        use super::super::vulkan::Gpu;
        let size = vec2(1023., 720.);
        let mut canvas = Canvas::new(Gpu::new(None)?, size)?;
        let capture = super::super::vulkan::Capture::new(&canvas.gpu, 1023, 720)?;
        let mut data = Vec::new();
        let mut count = 0;
        for entry in std::fs::read_dir("../ddnet/data/maps")? {
            let path = entry?.path();
            if path.extension().and_then(|s| s.to_str()) != Some("map") {
                continue;
            }
            let scene = Scene::load(&canvas, &std::fs::read(&path)?)
                .with_context(|| path.display().to_string())?;
            canvas.begin(size);
            for front in [false, true] {
                scene.draw(
                    &canvas,
                    View::new(vec2(640., 512.), 1., size),
                    1.,
                    1234,
                    front,
                );
            }
            data.clear();
            capture.render(&mut canvas.gpu, canvas.frame.get_mut(), &mut data)?;
            assert_eq!(data.len(), 1023 * 720 * 4);
            if path.file_stem().is_some_and(|s| s == "Tutorial") {
                let colors: std::collections::HashSet<_> =
                    data.as_chunks::<4>().0.iter().step_by(113).collect();
                ensure!(colors.len() > 16, "Tutorial frame missing detail");
                println!(
                    "Tutorial readback: {} distinct sampled colors",
                    colors.len()
                );
            }
            count += 1;
        }
        canvas
            .gpu
            .device
            .poll(wgpu::PollType::wait_indefinitely())?;
        println!("Rendered {count} maps on {}", canvas.gpu.backend.name);
        assert!(count > 0);
        Ok(())
    }
    #[test]
    fn flip_and_rotate() {
        let a = tile_uv(17, 0);
        assert_eq!(tile_uv(17, 1), [a[1], a[0], a[3], a[2]]);
        assert_eq!(tile_uv(17, 8), [a[2], a[0], a[3], a[1]]);
    }
    #[test]
    fn bezier_inverts_time_per_channel() {
        let mut bytes = [0u8; 64];
        bytes[48..52].copy_from_slice(&1024i32.to_le_bytes());
        bytes[36..40].copy_from_slice(&1000i32.to_le_bytes());
        let p = [
            Point {
                time: 0,
                curve: 5,
                values: Vec4::ZERO,
                tangents: Tangents::read(&bytes),
            },
            Point {
                time: 1000,
                curve: 1,
                values: Vec4::ONE,
                tangents: Tangents::read(&[0; 64]),
            },
        ];
        let value = evaluate(&p, 500, Vec4::ZERO);
        assert!((value.x - 0.875).abs() < 0.00001);
        assert!(value.y < 0.2 && value.y > 0.1);
        assert_eq!(value.z, 0.5);
        assert_eq!(evaluate(&p, 1000, Vec4::ONE), Vec4::ZERO);
        assert!(Tangents::read(&bytes[..63]).is_none());
    }
    #[test]
    fn loop_envelope() {
        let p = [
            Point {
                tangents: None,
                time: 0,
                curve: 2,
                values: Vec4::ZERO,
            },
            Point {
                tangents: None,
                time: 1000,
                curve: 1,
                values: Vec4::ONE,
            },
        ];
        assert_eq!(evaluate(&p, 1500, Vec4::ZERO), Vec4::splat(0.125));
        assert_eq!(evaluate(&p, -500, Vec4::ZERO), Vec4::splat(0.125));
    }
}

#[cfg(test)]
#[test]
#[ignore = "Vulkan and original DDNet maps required"]
fn tile_shader_matches_cpu() -> Result<()> {
    use super::vulkan::{Capture, Gpu};
    let size = vec2(1023., 720.);
    let mut c = Canvas::new(Gpu::new(None)?, size)?;
    let target = Capture::new(&c.gpu, 1023, 720)?;
    let mut checked = 0;
    let mut worst = 0.;
    for entry in std::fs::read_dir("../ddnet/data/maps")? {
        let path = entry?.path();
        if path.extension().is_none_or(|x| x != "map") {
            continue;
        }
        let mut scene = Scene::load(&c, &std::fs::read(&path)?)?;
        let mut reference = Vec::new();
        for gpu in [true, false] {
            if !gpu {
                for layer in &mut scene.layers {
                    if let Layer::Tiles { grid, .. } = layer {
                        *grid = None;
                    }
                }
            }
            for (index, (center, zoom)) in [
                (vec2(640.25, 512.), 1.),
                (vec2(290.5, 2190.25), 2.3),
                (vec2(640.25, 512.), 1.),
            ]
            .into_iter()
            .enumerate()
            {
                scene.opacity = if index == 2 { 0.5 } else { 1. };
                c.begin(size);
                for front in [false, true] {
                    scene.draw(&c, View::new(center, zoom, size), zoom, 1500, front);
                }
                let mut out = Vec::new();
                target.render(&mut c.gpu, c.frame.get_mut(), &mut out)?;
                if gpu {
                    reference.push(out);
                } else {
                    let error = out
                        .iter()
                        .zip(&reference[index])
                        .map(|(a, b)| a.abs_diff(*b) as u64)
                        .sum::<u64>() as f64
                        / out.len() as f64;
                    if error > worst {
                        worst = error;
                    }
                    ensure!(error < 0.25, "{} mean difference {error}", path.display());
                    checked += 1;
                }
            }
        }
    }
    ensure!(checked > 0, "no maps");
    println!(
        "Compared {checked} {} tile and CPU reference frames, maximum mean channel error {worst:.5} / 255",
        c.gpu.backend.name
    );
    Ok(())
}
