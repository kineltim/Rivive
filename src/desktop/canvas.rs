mod fallback;
pub use super::vulkan::Texture;
use super::vulkan::{Batch, Frame, Gpu, Vertex};
use anyhow::{Error, Result};
use glam::{Vec2, Vec4, vec2};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::Instant,
};

#[derive(Clone, Copy)]
pub struct Color(pub [f32; 4]);
impl Color {
    // Keep coordinates at full precision, pack only display-range tint.
    fn rgba8(self) -> [u8; 4] {
        self.0.map(|v| (v * 255. + 0.5) as u8)
    }
    pub const fn from_hex(v: u32) -> Self {
        Self([
            ((v >> 16) & 255) as f32 / 255.,
            ((v >> 8) & 255) as f32 / 255.,
            (v & 255) as f32 / 255.,
            1.,
        ])
    }
    pub fn with_alpha(mut self, a: f32) -> Self {
        self.0[3] = a;
        self
    }
}
pub const WHITE: Color = Color::from_hex(0xffffff);
pub const BLACK: Color = Color::from_hex(0);
pub const BLUE: Color = Color::from_hex(0x0079f1);
pub const SKYBLUE: Color = Color::from_hex(0x66bfff);
pub const PINK: Color = Color::from_hex(0xff6dc2);

#[derive(Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(self, v: Vec2) -> bool {
        (self.x..self.x + self.w).contains(&v.x) && (self.y..self.y + self.h).contains(&v.y)
    }
    fn corners(self) -> [Vec2; 4] {
        let p = vec2(self.x, self.y);
        [
            p,
            p + vec2(self.w, 0.),
            p + vec2(0., self.h),
            p + vec2(self.w, self.h),
        ]
    }
}

// Bake the stroke once into the glyph atlas. A tinted HUD letter still
// takes one textured quad, including its black outline.
fn outlined_glyph(alpha: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    let stride = w + radius * 2;
    let mut rgba = vec![0; stride * (h + radius * 2) * 4];
    for (i, &a) in alpha.iter().enumerate().filter(|(_, a)| **a != 0) {
        let (x, y) = (i % w, i / w);
        for dy in 0..=2 * radius {
            for dx in 0..=2 * radius {
                if dx.abs_diff(radius).pow(2) + dy.abs_diff(radius).pow(2)
                    <= radius * radius + radius / 2
                {
                    let edge = &mut rgba[((y + dy) * stride + x + dx) * 4 + 3];
                    *edge = (*edge).max(a);
                }
            }
        }
        let offset = ((y + radius) * stride + x + radius) * 4;
        rgba[offset..offset + 3].fill(a);
    }
    // DDNet's default outline is black at 30% opacity. Composite the white
    // glyph over the stroke, then store straight alpha for the sprite shader.
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let ink = u32::from(pixel[0]);
        let alpha = ink + ((255 - ink) * u32::from(pixel[3]) * 3 + 1275) / 2550;
        if let Some(channel) = (ink * 255 + alpha / 2).checked_div(alpha) {
            pixel[..3].fill(channel as u8);
        }
        pixel[3] = alpha as u8;
    }
    rgba
}

#[derive(Clone, Copy)]
struct Glyph {
    rect: Rect,
    offset: Vec2,
    advance: f32,
}
type AsciiPage = Box<[Option<Glyph>; 95]>;

struct Atlas {
    texture: Texture,
    generation: u64,
    x: u32,
    y: u32,
    row: u32,
    glyphs: HashMap<(char, u16, bool), Glyph>,
    ascii_glyphs: Vec<Option<AsciiPage>>,
    ascii_advances: Vec<Option<Box<[f32; 95]>>>,
    advances: HashMap<(char, u16), f32>,
}
impl Atlas {
    const DIM: u32 = 2048;
    fn new_texture(gpu: &Gpu) -> Texture {
        let texture = gpu.texture(Self::DIM, Self::DIM, None, false);
        // Clamp-to-edge at (0, 0) produces solid white. Leave the next row
        // empty so bilinear filtering of the first glyph can't reach it.
        texture.upload(gpu, 0, 0, 1, 1, &[255; 4]);
        texture
    }
    fn new(gpu: &Gpu) -> Self {
        Self {
            texture: Self::new_texture(gpu),
            generation: 0,
            x: 1,
            y: 2,
            row: 0,
            glyphs: HashMap::new(),
            ascii_glyphs: Vec::new(),
            ascii_advances: Vec::new(),
            advances: HashMap::new(),
        }
    }
    fn ascii_table(&mut self, font: &fontdue::Font, size: u16) -> &[f32; 95] {
        let index = usize::from(size);
        if self.ascii_advances.len() <= index {
            self.ascii_advances.resize_with(index + 1, || None);
        }
        self.ascii_advances[index].get_or_insert_with(|| {
            Box::new(std::array::from_fn(|i| {
                fallback::advance(font, (32 + i as u8) as char, size)
            }))
        })
    }
    fn advance(&mut self, font: &fontdue::Font, c: char, size: u16) -> f32 {
        if matches!(c, ' '..='~') {
            return self.ascii_table(font, size)[(c as u32 - 32) as usize];
        }
        *self
            .advances
            .entry((c, size))
            .or_insert_with(|| fallback::advance(font, c, size))
    }
    fn glyph(&mut self, gpu: &Gpu, font: &fontdue::Font, c: char, px: u16, outline: bool) -> Glyph {
        // Physical font size is clamped by the canvas. Keep only the pages
        // actually used, with distinct entries for outlined text.
        let page = usize::from(px) * 2 + usize::from(outline);
        let slot = (c as usize).wrapping_sub(32);
        if slot < 95 {
            if let Some(Some(glyphs)) = self.ascii_glyphs.get(page)
                && let Some(glyph) = glyphs[slot]
            {
                return glyph;
            }
        } else if let Some(&v) = self.glyphs.get(&(c, px, outline)) {
            return v;
        }
        let glyph = self.rasterize(gpu, font, c, px, outline);
        // Rasterizing can replace the atlas, so resolve the slot again.
        if slot < 95 {
            if self.ascii_glyphs.len() <= page {
                self.ascii_glyphs.resize_with(page + 1, || None);
            }
            self.ascii_glyphs[page].get_or_insert_with(|| Box::new([None; 95]))[slot] = Some(glyph);
        } else {
            self.glyphs.insert((c, px, outline), glyph);
        }
        glyph
    }
    #[cold]
    fn rasterize(
        &mut self,
        gpu: &Gpu,
        font: &fontdue::Font,
        c: char,
        px: u16,
        outline: bool,
    ) -> Glyph {
        let (mut m, alpha) = fallback::rasterize(font, c, px);
        let rgba = if outline && m.width > 0 && m.height > 0 {
            let radius = (px as usize).div_ceil(16).min(5);
            let pixels = outlined_glyph(&alpha, m.width, m.height, radius);
            m.width += radius * 2;
            m.height += radius * 2;
            m.xmin -= radius as i32;
            m.ymin -= radius as i32;
            pixels
        } else {
            alpha.into_iter().flat_map(|a| [255, 255, 255, a]).collect()
        };
        let (w, h) = (m.width as u32, m.height as u32);
        if self.x + w + 1 > Self::DIM {
            self.x = 1;
            self.y += self.row + 2;
            self.row = 0;
        }
        // Old batches keep their bindings until this frame has been submitted.
        if self.y + h + 1 > Self::DIM {
            self.texture = Self::new_texture(gpu);
            self.generation += 1;
            self.x = 1;
            self.y = 2;
            self.row = 0;
            self.glyphs.clear();
            self.ascii_glyphs.clear();
        }
        let rect = Rect::new(self.x as f32, self.y as f32, w as f32, h as f32);
        if w > 0 && h > 0 {
            self.texture.upload(gpu, self.x, self.y, w, h, &rgba);
            self.x += w + 2;
            self.row = self.row.max(h);
        }
        Glyph {
            rect,
            offset: vec2(m.xmin as f32, -m.ymin as f32 - rect.h),
            advance: m.advance_width,
        }
    }
}

pub struct Canvas {
    pub gpu: Gpu,
    pub size: Vec2,
    pub start: Instant,
    pub fps: u32,
    pub frame: RefCell<Frame>,
    pixel_to_ndc: Vec2,
    scale: Cell<f32>,
    offset: Cell<Vec2>,
    menu_clip: Cell<Option<[u32; 4]>>,
    pub(super) white: Texture,
    atlas: RefCell<Atlas>,
    font: fontdue::Font,
}
impl Canvas {
    pub fn new(gpu: Gpu, size: Vec2) -> Result<Self> {
        let font = fontdue::Font::from_bytes(
            include_bytes!("../../assets/DejaVuSans.ttf").as_slice(),
            Default::default(),
        )
        .map_err(Error::msg)?;
        Ok(Self {
            white: gpu.white(),
            atlas: RefCell::new(Atlas::new(&gpu)),
            gpu,
            size,
            start: Instant::now(),
            fps: 0,
            frame: RefCell::default(),
            pixel_to_ndc: vec2(2., -2.) / size,
            scale: Cell::new(1.),
            offset: Cell::default(),
            menu_clip: Cell::default(),
            font,
        })
    }
    pub fn begin(&mut self, size: Vec2) {
        self.menu_clip.set(None);
        self.size = size.max(Vec2::ONE);
        self.pixel_to_ndc = vec2(2., -2.) / self.size;
        self.screen_layout();
        let frame = self.frame.get_mut();
        frame.viewport = Some(self.size);
        frame.background_quads = 0;
        frame.cover = None;
        frame.vertices.clear();
        frame.batches.clear();
        frame.tiles.clear();
        self.clear_background(Color::from_hex(0x122644));
    }
    pub fn hud_scale(&self, percent: i32) -> f32 {
        (percent as f32 * 0.01 * (self.size.y / 800.).max(1.))
            .min(self.size.x / 710.)
            .min(self.size.y / 370.)
    }
    // DDNet uses a 300-unit screen. Rivive's default HUD zoom is 135%.
    pub fn hud_unit(&self, percent: i32) -> f32 {
        self.size.y / self.hud_scale(percent) / 300. * percent as f32 / 135.
    }
    pub fn hud_layout(&self, percent: i32) -> Vec2 {
        let scale = self.hud_scale(percent);
        self.scale.set(scale);
        self.offset.set(Vec2::ZERO);
        self.size / scale
    }
    pub fn screen_layout(&self) {
        self.scale.set(1.);
        self.offset.set(Vec2::ZERO);
    }
    pub fn menu_layout(&self, mouse: Vec2) -> Vec2 {
        let scale = (self.size / vec2(1024., 720.)).min_element();
        let offset = self.size * 0.5 - vec2(512., 360.) * scale;
        self.scale.set(scale);
        self.offset.set(offset);
        (mouse - offset) / scale
    }
    pub fn editor_layout(&self, mouse: Vec2) -> (Vec2, f32) {
        let p = self.menu_layout(mouse);
        let margin = self.offset.get().x / self.scale.get();
        self.offset.set(vec2(0., self.offset.get().y));
        (p + vec2(margin, 0.), 1024. + margin * 2.)
    }
    pub fn clear_background(&self, c: Color) {
        self.draw_rectangle(0., 0., self.size.x, self.size.y, c);
        // Keep the geometry for letterboxed targets. Only leading, opaque,
        // unclipped screen fills can replace the render pass clear.
        let mut frame = self.frame.borrow_mut();
        if self.scale.get() == 1.
            && self.offset.get() == Vec2::ZERO
            && self.menu_clip.get().is_none()
            && c.0[3] == 1.
            && frame.tiles.is_empty()
            && frame.vertices.len() == (frame.background_quads + 1) * 4
        {
            frame.background_quads += 1;
        }
    }
    pub fn png(&self, data: &[u8]) -> Result<Texture> {
        let decoded =
            image::load_from_memory_with_format(data, image::ImageFormat::Png)?.into_rgba8();
        Ok(self
            .gpu
            .texture(decoded.width(), decoded.height(), Some(&decoded), false))
    }
    pub fn tile_layer(
        &self,
        binding: &wgpu::BindGroup,
        view: super::scene::View,
        clip: Vec4,
        tint: Color,
        rect: [i32; 4],
    ) -> bool {
        let mut f = self.frame.borrow_mut();
        if f.tiles.len() >= Frame::MAX_TILE_LAYERS {
            return false;
        }
        let lo = vec2(clip.x, clip.y).round().clamp(Vec2::ZERO, self.size);
        let hi = vec2(clip.z, clip.w).round().clamp(Vec2::ZERO, self.size);
        let extent = hi - lo;
        if extent.min_element() <= 0. {
            return true;
        }
        let mul = self.pixel_to_ndc;
        let scale = self.scale.get() * mul;
        let offset = (view.half * self.scale.get() + self.offset.get()) * mul + vec2(-1., 1.);
        let i = f.tiles.len() as u32;
        // Above this point use a single layer quad. A fully zoomed out view
        // can cover more cells than fit in a 32-bit draw count.
        let cells = i64::from(rect[2]) * i64::from(rect[3]);
        let overview = cells > 65_536;
        let edge = if overview { 0. } else { view.scale * 32. };
        f.tiles.push(super::vulkan::TileInstance {
            fill: 0,
            bounds: rect,
            camera: [view.center.x, view.center.y, view.scale, edge],
            ndc: [scale.x, scale.y, offset.x, offset.y],
            color: tint.0,
        });
        f.batches.push(Batch {
            binding: binding.clone(),
            clip: [lo.x as u32, lo.y as u32, extent.x as u32, extent.y as u32],
            indices: 0..if overview { 6 } else { cells as u32 * 6 },
            tile: Some(i),
        });
        true
    }
    pub fn menu_clip(&self, rect: Option<Rect>) {
        self.menu_clip.set(rect.map(|r| {
            let pixel = |x, y| {
                (vec2(x, y) * self.scale.get() + self.offset.get())
                    .round()
                    .clamp(Vec2::ZERO, self.size)
            };
            let lo = pixel(r.x, r.y);
            let hi = pixel(r.x + r.w, r.y + r.h);
            [
                lo.x as u32,
                lo.y as u32,
                (hi.x - lo.x) as u32,
                (hi.y - lo.y) as u32,
            ]
        }));
    }
    pub fn quad(
        &self,
        texture: Option<&Texture>,
        points: [Vec2; 4],
        uv: [Vec2; 4],
        tint: [Color; 4],
        clip: Option<Vec4>,
    ) {
        self.packed_quad(texture, points, uv, tint.map(Color::rgba8), clip);
    }
    fn packed_quad(
        &self,
        texture: Option<&Texture>,
        points: [Vec2; 4],
        uv: [Vec2; 4],
        colors: [[u8; 4]; 4],
        clip: Option<Vec4>,
    ) {
        let size = self.size;
        let clip = if let Some(c) = clip {
            let c = if let Some(t) = texture
                && t.empty_rows >= 8
                && self.scale.get() == 1.
                && self.offset.get() == Vec2::ZERO
            {
                super::vulkan::transparent::trim(c, points, uv, t.size, t.empty_rows)
            } else {
                c
            };
            let min = vec2(c.x, c.y).round().clamp(Vec2::ZERO, size);
            let max = vec2(c.z, c.w).round().clamp(Vec2::ZERO, size);
            let d = max - min;
            if d.min_element() <= 0. {
                return;
            }
            [min.x as u32, min.y as u32, d.x as u32, d.y as u32]
        } else {
            self.menu_clip
                .get()
                .unwrap_or([0, 0, size.x as u32, size.y as u32])
        };
        let mul = self.pixel_to_ndc;
        let offset = self.offset.get() * mul + vec2(-1., 1.);
        let scale = mul * self.scale.get();
        let positions = points.map(|p| p * scale + offset);
        if outside_view(positions) {
            return;
        }
        let texture = texture.unwrap_or(&self.white);
        // Both triangles include the diagonal from corner 0 to corner 3.
        // Full images and wrapping quads already use hardware filtering
        // in quad_color. Keep subregions on the guarded atlas path.
        let binding = if let Some(repeating) = &texture.repeating
            && (uv[0].min(uv[3]).min_element() < -0.0001
                || uv[0].max(uv[3]).max_element() > 1.0001
                || (uv[3] - uv[0]).abs().min_element() >= 1.)
        {
            repeating
        } else {
            &texture.binding
        };
        let mut frame = self.frame.borrow_mut();
        let first = frame.vertices.len() as u32 / 4 * 6;
        if let Some(last) = frame.batches.last_mut()
            && last.tile.is_none()
            && &last.binding == binding
            && last.clip == clip
        {
            last.indices.end += 6;
        } else {
            frame.batches.push(Batch {
                tile: None,
                binding: binding.clone(),
                clip,
                indices: first..first + 6,
            });
        }
        frame
            .vertices
            .extend_from_slice(&[0, 1, 2, 3].map(|k| Vertex {
                position: positions[k].to_array(),
                uv: uv[k].to_array(),
                color: colors[k],
            }));
    }
    #[allow(clippy::too_many_arguments)]
    pub fn sprite(
        &self,
        sheet: &Texture,
        source: Rect,
        p: Vec2,
        size: Vec2,
        angle: f32,
        flip: bool,
        color: Color,
    ) {
        let mut uv = source.corners().map(|v| v / sheet.size);
        if flip {
            uv.swap(0, 2);
            uv.swap(1, 3);
        }
        let half = size * 0.5;
        let points = if angle == 0. {
            let other = vec2(half.x, -half.y);
            [p - half, p + other, p - other, p + half]
        } else {
            let rot = Vec2::from_angle(angle);
            let d = rot.rotate(half);
            let other = rot.rotate(vec2(half.x, -half.y));
            [p - d, p + other, p - other, p + d]
        };
        self.packed_quad(Some(sheet), points, uv, [color.rgba8(); 4], None);
    }
    fn solid(&self, p: [Vec2; 4], color: Color) {
        // Continue a text batch across solid HUD geometry, without changing
        // the order of translucent quads or switching large backgrounds.
        let atlas = self.atlas.borrow();
        let glyphs = self
            .frame
            .borrow()
            .batches
            .last()
            .is_some_and(|b| b.tile.is_none() && b.binding == atlas.texture.binding);
        self.packed_quad(
            glyphs.then_some(&atlas.texture),
            p,
            [Vec2::ZERO; 4],
            [color.rgba8(); 4],
            None,
        );
    }
    pub fn draw_rectangle(&self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        self.solid(Rect::new(x, y, w, h).corners(), c);
    }
    // Non-overlapping strips keep translucent corners the same opacity as the center.
    pub fn rounded(&self, rect: Rect, radius: f32, color: Color) {
        self.rounded_corners(rect, radius, color, [true; 4]);
    }
    // Top left, top right, bottom left, bottom right.
    pub fn rounded_corners(&self, rect: Rect, radius: f32, color: Color, corners: [bool; 4]) {
        let Rect { x, y, w, h } = rect;
        let r = radius.min(w * 0.5).min(h * 0.5);
        if r <= 0. {
            return;
        }
        self.draw_rectangle(x, y + r, w, h - 2. * r, color);
        let mut a = vec2(r, 0.);
        for (u, v) in [
            (0.690983, 0.048943),
            (0.412215, 0.190983),
            (0.190983, 0.412215),
            (0.048943, 0.690983),
            (0., 1.),
        ] {
            let b = vec2(u, v) * r;
            for (edge, sign, i) in [(y, 1., 0), (y + h, -1., 2)] {
                let left = |p: Vec2| vec2(x + if corners[i] { p.x } else { 0. }, edge + sign * p.y);
                let right = |p: Vec2| {
                    vec2(
                        x + w - if corners[i + 1] { p.x } else { 0. },
                        edge + sign * p.y,
                    )
                };
                self.solid([left(a), right(a), left(b), right(b)], color);
            }
            a = b;
        }
    }
    pub fn draw_triangle(&self, a: Vec2, b: Vec2, c: Vec2, tint: Color) {
        self.solid([a, b, a, c], tint);
    }
    pub fn draw_line(&self, x: f32, y: f32, u: f32, v: f32, width: f32, c: Color) {
        let a = vec2(x, y);
        let b = vec2(u, v);
        let n = (b - a).normalize_or_zero().perp() * width * 0.5;
        self.solid([a + n, b + n, a - n, b - n], c);
    }
    pub fn draw_circle(&self, x: f32, y: f32, r: f32, c: Color) {
        let p = vec2(x, y);
        let n = (r * 0.65).clamp(16., 96.) as usize;
        let point =
            |i: usize| p + Vec2::from_angle(std::f32::consts::TAU * i as f32 / n as f32) * r;
        let mut previous = point(0);
        for i in 1..=n {
            let next = point(i);
            self.draw_triangle(p, previous, next, c);
            previous = next;
        }
    }
    pub(super) fn ime_area(&self, x: f32, baseline: f32, font: u16) -> (i32, i32, u32) {
        let h = f32::from(font);
        let p = vec2(x, baseline - h * 0.85) * self.scale.get() + self.offset.get();
        (
            p.x.round() as i32,
            p.y.round() as i32,
            (h * self.scale.get()).ceil() as u32,
        )
    }
    pub fn visible_input<'a>(
        &self,
        shown: &'a str,
        cursor: usize,
        size: u16,
        limit: f32,
    ) -> (&'a str, f32) {
        let mut start = 0;
        let before = &shown[..cursor];
        let mut offset = self.width(before, size);
        for (i, c) in before.char_indices() {
            if offset < limit - 20. {
                break;
            }
            start = i + c.len_utf8();
            offset -= self.width(&before[i..start], size);
        }
        let mut end = cursor;
        let mut width = offset;
        for c in shown[cursor..].chars() {
            let next = end + c.len_utf8();
            width += self.width(&shown[end..next], size);
            if width > limit {
                break;
            }
            end = next;
        }
        let line = &shown[start..end];
        (line, offset)
    }
    pub fn width(&self, s: &str, size: u16) -> f32 {
        if s.is_empty() {
            return 0.;
        }
        let mut atlas = self.atlas.borrow_mut();
        if s.is_ascii() {
            let table = atlas.ascii_table(&self.font, size);
            return s
                .bytes()
                .map(|b| {
                    if (32..=126).contains(&b) {
                        table[(b - 32) as usize]
                    } else {
                        fallback::advance(&self.font, b as char, size)
                    }
                })
                .sum();
        }
        s.chars().map(|c| atlas.advance(&self.font, c, size)).sum()
    }
    pub fn fit(&self, s: &str, width: f32, size: u16) -> String {
        let mut atlas = self.atlas.borrow_mut();
        let mut total = 0.;
        let mut end = 0;
        let mut cut = 0;
        let limit = width - 20.;
        for (i, c) in s.char_indices().take(128) {
            total += atlas.advance(&self.font, c, size);
            end = i + c.len_utf8();
            if total <= limit {
                cut = end;
            }
        }
        if total <= width {
            s[..end].to_owned()
        } else {
            let mut out = String::with_capacity(cut + '…'.len_utf8());
            out.push_str(&s[..cut]);
            out.push('…');
            out
        }
    }
    pub fn text(&self, s: &str, x: f32, y: f32, size: u16, c: Color) {
        self.draw_text(s, x, y, size, c, false);
    }
    pub fn outlined(&self, s: &str, x: f32, y: f32, size: u16, c: Color) {
        self.draw_text(s, x, y, size, c, true);
    }
    fn draw_text(&self, s: &str, mut x: f32, y: f32, size: u16, c: Color, outline: bool) {
        if s.is_empty() {
            return;
        }
        let scale = self.scale.get();
        let px = (size as f32 * scale).round().clamp(1., 192.) as u16;
        let clip = self
            .menu_clip
            .get()
            .unwrap_or([0, 0, self.size.x as u32, self.size.y as u32]);
        let mul = self.pixel_to_ndc;
        let offset = self.offset.get() * mul + vec2(-1., 1.);
        let inv_atlas = Vec2::splat(1. / Atlas::DIM as f32);
        let color = c.rgba8();
        let mut atlas = self.atlas.borrow_mut();
        let mut frame = self.frame.borrow_mut();
        let mut batch_gen = None;
        for ch in s.chars() {
            let glyph = atlas.glyph(&self.gpu, &self.font, ch, px, outline);
            let src = glyph.rect;
            let origin = (vec2(x, y) * scale).round() + glyph.offset;
            x += if size == px {
                glyph.advance
            } else {
                atlas.advance(&self.font, ch, size)
            };
            if src.w != 0. && src.h != 0. {
                let x0 = origin.x * mul.x + offset.x;
                let y0 = origin.y * mul.y + offset.y;
                let x1 = (origin.x + src.w) * mul.x + offset.x;
                let y1 = (origin.y + src.h) * mul.y + offset.y;
                if x0 > 1. || x1 < -1. || y0 < -1. || y1 > 1. {
                    continue;
                }
                if batch_gen != Some(atlas.generation) {
                    let matches = frame.batches.last().is_some_and(|last| {
                        last.tile.is_none()
                            && last.binding == atlas.texture.binding
                            && last.clip == clip
                    });
                    if !matches {
                        let first = frame.vertices.len() as u32 / 4 * 6;
                        frame.batches.push(Batch {
                            tile: None,
                            binding: atlas.texture.binding.clone(),
                            clip,
                            indices: first..first,
                        });
                    }
                    batch_gen = Some(atlas.generation);
                }
                frame.batches.last_mut().unwrap().indices.end += 6;
                let u0 = src.x * inv_atlas.x;
                let v0 = src.y * inv_atlas.y;
                let u1 = (src.x + src.w) * inv_atlas.x;
                let v1 = (src.y + src.h) * inv_atlas.y;
                frame.vertices.extend_from_slice(&[
                    Vertex {
                        position: [x0, y0],
                        uv: [u0, v0],
                        color,
                    },
                    Vertex {
                        position: [x1, y0],
                        uv: [u1, v0],
                        color,
                    },
                    Vertex {
                        position: [x0, y1],
                        uv: [u0, v1],
                        color,
                    },
                    Vertex {
                        position: [x1, y1],
                        uv: [u1, v1],
                        color,
                    },
                ]);
            }
        }
    }
}

// Test the same coordinates sent to the GPU. A rotated sprite or a hook
// line can cross the viewport even when every vertex lies outside it.
fn outside_view([a, b, c, d]: [Vec2; 4]) -> bool {
    a.abs().max_element() > 1.
        && (a.min(b).min(c.min(d)).max_element() > 1. || a.max(b).max(c.max(d)).min_element() < -1.)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_reject_quads_beyond_a_common_view_edge() {
        let strip = [
            vec2(-2., -0.1),
            vec2(2., -0.1),
            vec2(-2., 0.1),
            vec2(2., 0.1),
        ];
        for dir in [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y] {
            let rotated = strip.map(|p| dir.rotate(p));
            assert!(!outside_view(rotated));
            assert!(!outside_view(rotated.map(|p| p + dir * 3.)));
            assert!(outside_view(rotated.map(|p| p + dir * 3.1)));
        }
    }
    #[test]
    #[ignore = "requires a graphics adapter"]
    fn quad_sampling_matches_regular_texture() -> Result<()> {
        use super::super::vulkan::Capture;
        let size = Vec2::new(64., 32.);
        let mut c = Canvas::new(Gpu::new(None)?, size)?;
        let target = Capture::new(&c.gpu, 64, 32)?;
        let mut pixels = [0; 32 * 32 * 4];
        for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            pixel.copy_from_slice(if i % 32 < 16 {
                &[255, 0, 0, 255]
            } else {
                &[0, 255, 0, 255]
            });
        }
        let mut atlas = c.gpu.texture(32, 32, Some(&pixels), true);
        let white = c.gpu.texture(1, 1, Some(&[255; 4]), false);
        let mut reference = Vec::new();
        for fast in [false, true] {
            c.begin(size);
            let repeating = atlas.repeating.take();
            if fast {
                atlas.repeating = repeating.clone();
            }
            c.quad(
                Some(&atlas),
                Rect::new(0., 0., 64., 32.).corners(),
                Rect::new(-1., 0., 3., 1.).corners(),
                [WHITE; 4],
                None,
            );
            c.quad(
                Some(&atlas),
                Rect::new(36., 2., 24., 24.).corners(),
                Rect::new(1., 0., -1., 1.).corners(),
                [WHITE; 4],
                None,
            );
            c.quad(
                Some(&atlas),
                Rect::new(8., 8., 8., 8.).corners(),
                Rect::new(0., 0., 0.5, 1.).corners(),
                [WHITE; 4],
                None,
            );
            c.quad(
                (!fast).then_some(&white),
                Rect::new(20., 2., 14., 24.).corners(),
                [Vec2::ZERO; 4],
                [WHITE, BLUE, SKYBLUE, PINK.with_alpha(0.3)],
                None,
            );
            atlas.repeating = repeating;
            let mut out = Vec::new();
            target.render(&mut c.gpu, c.frame.get_mut(), &mut out)?;
            if fast {
                assert_eq!(out, reference);
            } else {
                reference = out;
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn text_and_solids_share_draws_across_atlas_rollover() -> Result<()> {
        use super::super::vulkan::Capture;
        let size = Vec2::new(192., 96.);
        let mut c = Canvas::new(Gpu::new(None)?, size)?;
        let target = Capture::new(&c.gpu, 192, 96)?;
        let mut reference = Vec::new();
        for batched in [false, true] {
            c.begin(size);
            for (i, label) in ["A", "B"].into_iter().enumerate() {
                if i == 1 {
                    let atlas = c.atlas.get_mut();
                    atlas.ascii_glyphs.clear();
                    atlas.y = Atlas::DIM;
                }
                let y = 33. + i as f32 * 36.;
                c.text(label, 6., y, 22, WHITE);
                let points = Rect::new(4., y - 14., 144., 20.).corners();
                let tint = BLUE.with_alpha(0.35);
                if batched {
                    c.solid(points, tint);
                } else {
                    c.quad(None, points, [Vec2::ZERO; 4], [tint; 4], None);
                }
                c.outlined("x", 26., y, 17, PINK);
            }
            let frame = c.frame.get_mut();
            assert_eq!(frame.batches.len(), if batched { 3 } else { 7 });
            let mut out = Vec::new();
            target.render(&mut c.gpu, frame, &mut out)?;
            if batched {
                assert_eq!(out, reference);
            } else {
                reference = out;
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn glyph_cache_survives_atlas_rollover() -> Result<()> {
        let c = Canvas::new(Gpu::new(None)?, Vec2::splat(128.))?;
        let mut atlas = c.atlas.borrow_mut();
        let glyph = |a: &mut Atlas, ch, size, outline| a.glyph(&c.gpu, &c.font, ch, size, outline);
        let plain = glyph(&mut atlas, 'A', 16, false);
        let outlined = glyph(&mut atlas, 'A', 16, true);
        assert!(outlined.rect.w > plain.rect.w);
        assert_eq!(glyph(&mut atlas, 'A', 16, false).rect.x, plain.rect.x);
        let large = glyph(&mut atlas, 'A', 32, false);
        assert!(large.rect.w > plain.rect.w);
        let other = glyph(&mut atlas, 'Я', 16, false);
        assert_eq!(other.advance, atlas.advance(&c.font, 'Я', 16));
        atlas.y = Atlas::DIM;
        glyph(&mut atlas, 'B', 16, false);
        assert_eq!(atlas.generation, 1);
        assert!(atlas.glyphs.is_empty());
        let refreshed = glyph(&mut atlas, 'A', 16, false);
        assert_ne!(refreshed.rect.x, plain.rect.x);
        assert_eq!(refreshed.advance, plain.advance);
        Ok(())
    }

    #[test]
    fn hud_stroke_extends_on_all_sides_without_filling_corners() {
        let rgba = outlined_glyph(&[255], 1, 1, 1);
        assert_eq!(rgba.len(), 36);
        for i in 0..9 {
            let expected = match i {
                4 => [255; 4],
                1 | 3 | 5 | 7 => [0, 0, 0, 77],
                _ => [0; 4],
            };
            assert_eq!(rgba[i * 4..i * 4 + 4], expected);
        }
    }
}
