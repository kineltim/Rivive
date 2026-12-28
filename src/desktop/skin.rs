pub(super) mod online;
pub(super) mod roots;
impl App {
    pub(super) fn use_skin7(&self) -> bool {
        if self.client.is_some() {
            self.config.sixup
        } else {
            self.address.trim().starts_with("tw-0.7+udp://")
        }
    }
}

pub(super) mod seven;
use super::{assets::SKINS, *};
use anyhow::ensure;
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 4 * 1024 * 1024;
pub(super) fn names() -> Vec<String> {
    SKINS.iter().map(|(name, _)| name.to_string()).collect()
}
fn decode(data: &[u8]) -> Result<image::RgbaImage> {
    ensure!(data.len() as u64 <= MAX_BYTES, "skin file too large");
    let mut reader = image::io::Reader::with_format(Cursor::new(data), image::ImageFormat::Png);
    let mut limits = image::io::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let pixels = reader.decode()?.into_rgba8();
    let w = pixels.width();
    ensure!(
        valid_grid(w, pixels.height()),
        "expected a 2:1 tee skin with an 8 × 4 grid"
    );
    Ok(if w > 512 {
        image::imageops::resize(&pixels, 512, 256, image::imageops::FilterType::Triangle)
    } else {
        pixels
    })
}
fn valid_grid(w: u32, h: u32) -> bool {
    (8..=2048).contains(&w) && w.is_multiple_of(8) && h == w / 2
}

type Catalog = BTreeMap<String, Vec<PathBuf>>;

// Index headers only. Full decoding and texture uploads are limited to skins in use.
fn custom(roots: &[PathBuf]) -> Catalog {
    let mut catalog = Catalog::new();
    for folder in ["skins", "downloadedskins"] {
        for root in roots {
            let Ok(entries) = fs::read_dir(root.join(folder)) else {
                continue;
            };
            for entry in entries.flatten().take(10000) {
                let path = entry.path();
                let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !online::valid(name)
                    || !path
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("png"))
                    || !entry
                        .metadata()
                        .is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES)
                    || (folder == "downloadedskins" && SKINS.iter().any(|(n, _)| *n == name))
                    || !image::image_dimensions(&path).is_ok_and(|(w, h)| valid_grid(w, h))
                {
                    continue;
                }
                catalog.entry(name.to_owned()).or_default().push(path);
            }
        }
    }
    catalog
}

fn read_skin(paths: &[PathBuf]) -> Option<image::RgbaImage> {
    paths.iter().find_map(|path| {
        let mut bytes = vec![];
        fs::File::open(path)
            .ok()?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        decode(&bytes).ok()
    })
}
impl Renderer {
    pub fn load_custom(&mut self, app: &mut App) {
        app.reload_skins = false;
        self.reload_parts7(app);
        app.settings.refresh_skin_catalog();
        self.downloads.reset(&app.skin_settings);
        let mut files = custom(&roots::read_roots());
        self.local_skins.clear();
        app.skin_names = names();
        // Bundled textures are looked up before the asynchronous cache.
        for name in &app.skin_names {
            if let Some(paths) = files.remove(name)
                && let Some(pixels) = read_skin(&paths)
            {
                self.local_skins
                    .insert(name.clone(), Sheets::from_pixels(&self.canvas, pixels));
            }
        }
        app.skin_names.extend(files.keys().cloned());
        self.downloads.local = files;
        app.skin_names.sort_by_cached_key(|s| s.to_lowercase());
    }
}

/// DDNet 0.6 skin colors are packed HSL, with lightness remapped to [0.5, 1].
pub(super) fn tint(packed: i32) -> Color {
    let component = |shift: u32| ((packed >> shift) & 255) as f32 / 255.;
    hsl(component(16), component(8), 0.5 + component(0) * 0.5)
}
pub(super) fn hsl(hue: f32, s: f32, l: f32) -> Color {
    let h = hue * 6.;
    let c = (1. - (2. * l - 1.).abs()) * s;
    let x = c * (1. - (h % 2. - 1.).abs());
    let m = l - 0.5 * c;
    let [r, g, b] = match h as i32 {
        0 | 6 => [c, x, 0.],
        1 => [x, c, 0.],
        2 => [0., c, x],
        3 => [0., x, c],
        4 => [x, 0., c],
        _ => [c, 0., x],
    };
    Color([r + m, g + m, b + m, 1.])
}
fn grayscale(pixels: &mut image::RgbaImage) {
    let mut frequency = [0usize; 256];
    let size = pixels.width() * 3 / 8;
    for (x, y, p) in pixels.enumerate_pixels_mut() {
        let gray =
            (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])) as u8;
        p.0[..3].fill(gray);
        if x < size && y < size && p[3] > 128 {
            frequency[gray as usize] += 1;
        }
    }
    // Normalize only the body. Feet, eyes and outlines keep their luminance.
    let mut peak = 1;
    for i in 2..256 {
        if frequency[i] > frequency[peak] {
            peak = i;
        }
    }
    let peak = peak as f32;
    for y in 0..size.min(pixels.height()) {
        for x in 0..size {
            let p = pixels.get_pixel_mut(x, y);
            let v = f32::from(p[0]);
            let level = if v <= peak {
                v / peak * 192.
            } else {
                192. + (v - peak) / (255. - peak) * 63.
            };
            p.0[..3].fill(level as u8);
        }
    }
}
fn blood_color(pixels: &image::RgbaImage) -> Color {
    let size = pixels.width() * 3 / 8;
    let mut rgb = [0f32; 3];
    for (x, y, p) in pixels.enumerate_pixels() {
        if x < size && y < size && p[3] > 128 {
            for i in 0..3 {
                rgb[i] += p[i] as f32;
            }
        }
    }
    let length = rgb[0].hypot(rgb[1]).hypot(rgb[2]);
    if length == 0. {
        return WHITE;
    }
    Color([rgb[0] / length, rgb[1] / length, rgb[2] / length, 1.])
}
pub(super) struct Sheets {
    pub blood: Color,
    pub original: Texture,
    pub custom: Texture,
}
impl Sheets {
    pub fn load(canvas: &Canvas, data: &[u8]) -> Result<Self> {
        let pixels =
            image::load_from_memory_with_format(data, image::ImageFormat::Png)?.into_rgba8();
        Ok(Self::from_pixels(canvas, pixels))
    }
    fn from_pixels(canvas: &Canvas, mut pixels: image::RgbaImage) -> Self {
        let original = Self::texture(canvas, &pixels);
        let blood = blood_color(&pixels);
        grayscale(&mut pixels);
        Self {
            original,
            blood,
            custom: Self::texture(canvas, &pixels),
        }
    }
    fn texture(canvas: &Canvas, pixels: &image::RgbaImage) -> Texture {
        canvas
            .gpu
            .texture(pixels.width(), pixels.height(), Some(pixels), false)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_pngs_are_bounded_and_checked() -> Result<()> {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let root = dir;
        let dir = root.join("skins");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("valid.png"), SKINS[0].1)?;
        fs::write(dir.join("broken.png"), b"bad data")?;
        fs::write(
            dir.join("not-a-tee.png"),
            include_bytes!("../../assets/particles.png"),
        )?;
        fs::write(dir.join("very-long-name-over-23-bytes.png"), SKINS[0].1)?;
        let found = custom(std::slice::from_ref(&root));
        assert!(read_skin(&found["valid"]).is_some());
        fs::remove_dir_all(root)?;
        assert_eq!(found.len(), 1);

        Ok(())
    }
    #[test]
    fn packed_hsl_and_body_remapping() {
        assert_eq!(tint(0xff00).0, [1., 0., 0., 1.]);
        assert_eq!(tint(0x55ff00).0, [0., 1., 0., 1.]);
        assert_eq!(tint(0xaaff00).0, [0., 0., 1., 1.]);
        assert_eq!(tint(0xaa00ff).0, [1.; 4]);
        let mut pixels = image::RgbaImage::from_pixel(8, 4, image::Rgba([255, 0, 0, 255]));
        pixels.get_pixel_mut(0, 0)[3] = 40;
        grayscale(&mut pixels);
        assert_eq!(pixels.get_pixel(0, 0).0, [192, 192, 192, 40]);
        assert_eq!(pixels.get_pixel(7, 3).0, [54, 54, 54, 255]);
    }
}
