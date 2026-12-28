use super::*;
use crate::desktop::skin::roots::read_roots;
use anyhow::{Context, ensure};
use serde_json::Value;
use std::{
    fs,
    io::{Cursor, Read},
    path::PathBuf,
};

pub const ASSETS: &[&str] = &[
    "cl_assets_entities",
    "cl_asset_game",
    "cl_asset_emoticons",
    "cl_asset_particles",
    "cl_asset_hud",
    "cl_asset_extras",
];
const DIRS: [&str; 6] = [
    "entities",
    "game",
    "emoticons",
    "particles",
    "hud",
    "extras",
];
const BASE: [&[u8]; 6] = [
    include_bytes!("../../../assets/entities_default.png"),
    include_bytes!("../../../assets/game.png"),
    include_bytes!("../../../assets/emoticons.png"),
    include_bytes!("../../../assets/particles.png"),
    include_bytes!("../../../assets/hud.png"),
    include_bytes!("../../../assets/extras.png"),
];
fn folder(i: usize) -> Result<PathBuf> {
    Ok(demos::directory()?.with_file_name("assets").join(DIRS[i]))
}
fn valid(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() < 50
        && !matches!(name, "." | "..")
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\'))
}
fn nested_png(i: usize) -> String {
    format!("{}.png", if i == 0 { "ddnet" } else { DIRS[i] })
}

fn external(i: usize, name: &str, roots: &[PathBuf]) -> Result<image::RgbaImage> {
    ensure!(valid(name), "Invalid asset name");
    let mut error = anyhow::anyhow!("Asset not found");
    for root in roots {
        let dir = root.join("assets").join(DIRS[i]);
        let mut paths = [
            dir.join(format!("{name}.png")),
            dir.join(name).join(nested_png(i)),
        ];
        if i == 0 {
            paths.reverse();
        }
        for path in paths {
            if !path.is_file() {
                continue;
            }
            match read_png(i, path) {
                Ok(pixels) => return Ok(pixels),
                Err(e) => error = e,
            }
        }
    }
    Err(error)
}

fn read_png(i: usize, path: PathBuf) -> Result<image::RgbaImage> {
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut data)?;
    ensure!(data.len() <= 16 * 1024 * 1024, "Asset exceeds 16 MiB");
    decode(i, &data)
}

fn decode(i: usize, bytes: &[u8]) -> Result<image::RgbaImage> {
    let mut reader = image::io::Reader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::io::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let pixels = reader.decode()?.into_rgba8();
    let (w, h) = match i {
        0 => (1024, 1024),
        1 => (1024, 512),
        _ => (512, 512),
    };
    ensure!(
        pixels.width() >= 32
            && pixels.width() % 16 == 0
            && pixels.width() * h == pixels.height() * w,
        "Unexpected sprite grid"
    );
    Ok(if pixels.dimensions() == (w, h) {
        pixels
    } else {
        image::imageops::resize(&pixels, w, h, image::imageops::FilterType::Triangle)
    })
}

fn pixels(i: usize, name: &str) -> Result<image::RgbaImage> {
    if name == "default" {
        return decode(i, BASE[i]);
    }
    external(i, name, &read_roots()).or_else(|e| match (i, name) {
        (0, "comfort") => decode(i, include_bytes!("../../../assets/entities.png")),
        (1, "game_06") => decode(i, include_bytes!("../../../assets/game_06.png")),
        _ => Err(e),
    })
}

pub struct Packs {
    names: [String; 6],
    pending: [Option<image::RgbaImage>; 6],
    choices: Vec<String>,
    tab: usize,
    scroll: f32,
    grab: Option<f32>,
    previews: std::collections::HashMap<String, Option<canvas::Texture>>,
    queries: [String; 6],
}
impl Default for Packs {
    fn default() -> Self {
        Self {
            names: std::array::from_fn(|_| "default".into()),
            pending: Default::default(),
            choices: vec![],
            tab: 0,
            scroll: 0.,
            grab: None,
            previews: Default::default(),
            queries: Default::default(),
        }
    }
}
impl Packs {
    pub(in crate::desktop) fn import_ddnet(&mut self, text: &str) -> Vec<String> {
        // Only decode the final value for each slot, even in a large config.
        let mut names = [None; 6];
        for line in text.trim_start_matches('\u{feff}').lines() {
            if let Some((key, value)) = line.trim().split_once(char::is_whitespace)
                && let Some(i) = ASSETS.iter().position(|&k| k == key)
            {
                names[i] = Some(binds::unquote(value));
            }
        }
        self.choices.clear();
        names
            .into_iter()
            .enumerate()
            .filter_map(|(i, name)| {
                let name = name?;
                Some(match self.select(i, name) {
                    Ok(()) => format!("{}  {}", ASSETS[i], name),
                    Err(e) => format!("{}: {e}", ASSETS[i]),
                })
            })
            .collect()
    }
    fn select(&mut self, i: usize, name: &str) -> Result<()> {
        self.pending[i] = Some(pixels(i, name)?);
        self.names[i] = name.into();
        Ok(())
    }
    pub fn command(&mut self, name: &str, arg: &str) -> Result<String> {
        let i = ASSETS
            .iter()
            .position(|&n| n == name)
            .context("Unknown asset")?;
        if !arg.is_empty() {
            self.select(i, binds::unquote(arg))?;
        }
        Ok(format!("{name}  {}", self.names[i]))
    }
    pub fn save(&self, v: &mut Value) {
        for (i, key) in ASSETS.iter().enumerate() {
            v[*key] = self.names[i].clone().into();
        }
    }
    pub fn load(&mut self, v: &Value) {
        for (i, key) in ASSETS.iter().enumerate() {
            if let Some(name) = v[*key].as_str()
                && name != self.names[i]
                && let Err(e) = self.select(i, name)
            {
                eprintln!("{key} {name:?}: {e}");
            }
        }
    }
    fn scan(&mut self) {
        self.scan_in(&read_roots());
    }
    fn scan_in(&mut self, roots: &[PathBuf]) {
        let i = self.tab;
        self.choices = vec!["default".into()];
        if i == 0 {
            self.choices.push("comfort".into());
        }
        if i == 1 {
            self.choices.push("game_06".into());
        }
        for root in roots {
            let Ok(files) = fs::read_dir(root.join("assets").join(DIRS[i])) else {
                continue;
            };
            for entry in files.flatten().take(4096) {
                let path = entry.path();
                let key = if path.is_dir() && path.join(nested_png(i)).is_file() {
                    path.file_name()
                } else if path.extension().is_some_and(|ext| ext == "png") && path.is_file() {
                    path.file_stem()
                } else {
                    continue;
                };
                if let Some(s) = key.and_then(|v| v.to_str()).filter(|n| valid(n)) {
                    self.choices.push(s.into());
                }
            }
        }
        self.choices
            .sort_by_cached_key(|n| (n.to_lowercase(), n.clone()));
        self.choices.dedup();
        self.scroll = 0.;
        self.grab = None;
        self.previews.clear();
    }
}

impl Renderer {
    pub(in crate::desktop) fn update_packs(&mut self, app: &mut App) {
        for (i, p) in app.packs.pending.iter_mut().enumerate() {
            let Some(pixels) = p.take() else { continue };
            let tex =
                self.canvas
                    .gpu
                    .texture(pixels.width(), pixels.height(), Some(&pixels), false);
            *match i {
                0 => &mut self.entities,
                1 => &mut self.game,
                2 => &mut self.icons,
                3 => &mut self.particles,
                4 => &mut self.hud_sheet,
                _ => &mut self.extras,
            } = tex;
            if i == 0 {
                self.invalidate_entity_grid();
            }
        }
    }
    pub(super) fn assets_page(&self, a: &mut App, m: Vec2, left: f32, right: f32) {
        let c = &self.canvas;
        let tr = language(a.locale);
        let k = &a.keys;
        let packs = &mut a.packs;
        let w = (right - left) / 6.;
        for (i, label) in [
            tr("Entities", "Наложение"),
            tr("Game", "Игра"),
            tr("Emoticons", "Эмоции"),
            tr("Particles", "Частицы"),
            "HUD",
            tr("Extras", "Доп."),
        ]
        .into_iter()
        .enumerate()
        {
            let b = Rect::new(left + i as f32 * w, 64.8, w, 24.);
            let hot = b.contains(m);
            let color = if i == packs.tab {
                BLACK.with_alpha(0.5)
            } else if hot {
                WHITE.with_alpha(0.25)
            } else {
                BLACK.with_alpha(0.25)
            };
            c.rounded_corners(b, 4.8, color, [i == 0, i == 5, i == 0, i == 5]);
            c.outlined(label, b.x + (w - c.width(label, 16)) / 2., 83., 16, WHITE);
            if hot && k.clicked() && i != packs.tab {
                packs.tab = i;
                packs.scan();
                a.selected = false;
            }
        }
        let i = packs.tab;
        let reload = Rect::new(right - 30., 660., 30., 24.);
        c.rounded(
            reload,
            5.,
            WHITE.with_alpha(if reload.contains(m) { 0.75 } else { 0.5 }),
        );
        ui::Icon::Refresh.draw(c, vec2(right - 15., 672.), 12, WHITE);
        if (reload.contains(m) && k.clicked())
            || k.pressed(KeyCode::F5)
            || k.ctrl_pressed(KeyCode::KeyR)
            || packs.choices.is_empty()
        {
            packs.scan();
        }
        let filter = &mut packs.queries[i];
        let old = filter.clone();
        let clear = Rect::new(left + 240., 660., 24., 24.);
        if clear.contains(m) && k.clicked() {
            filter.clear();
            a.selected = false;
        }
        k.edit(filter, 48, &mut a.selected);
        if old != *filter {
            packs.scroll = 0.;
        }
        c.outlined("\u{f002}", left + 2., 677., 12, WHITE);
        c.rounded_corners(
            Rect::new(left + 22., 660., 218., 24.),
            4.,
            WHITE.with_alpha(0.5),
            [true, false, true, false],
        );
        c.rounded_corners(
            clear,
            4.,
            WHITE.with_alpha(if clear.contains(m) { 0.5 } else { 0.33 }),
            [false, true, false, true],
        );
        ui::Icon::Close.draw(c, vec2(clear.x + 12., 672.), 12, WHITE);
        let hint = if filter.is_empty() {
            tr("Search", "Поиск")
        } else {
            filter.as_str()
        };
        let tint = WHITE.with_alpha(if filter.is_empty() { 0.75 } else { 1. });
        c.outlined(&fit(c, hint, 207., 17), left + 26., 678., 17, tint);
        let query = filter.to_lowercase();
        let names: Vec<_> = packs
            .choices
            .iter()
            .filter(|n| n.to_lowercase().contains(&query))
            .collect();
        let height = if i == 1 { 90. } else { 180. };
        let row = height + 42.;
        let columns = ((right - left) / 192.).floor().max(1.) as usize;
        let total = names.len().div_ceil(columns) as f32 * row;
        let mut grid = Rect::new(left, 100.8, right - left, 547.2);
        if total > grid.h {
            let max = total - grid.h;
            let page =
                i32::from(k.pressed(KeyCode::PageDown)) - i32::from(k.pressed(KeyCode::PageUp));
            packs.scroll = (packs.scroll - k.wheel * row + page as f32 * grid.h).clamp(0., max);
            grid.w -= 24.;
            let rail = Rect::new(right - 18., 106., 12., grid.h - 12.);
            let h = (rail.h * grid.h / total).max(18.);
            let y = rail.y + (rail.h - h) * packs.scroll / max;
            if !k.left_down() {
                packs.grab = None;
            }
            if k.clicked() && rail.contains(m) {
                packs.grab = Some(if (y..=y + h).contains(&m.y) {
                    m.y - y
                } else {
                    h / 2.
                });
            }
            if let Some(grab) = packs.grab {
                packs.scroll = max * ((m.y - rail.y - grab) / (rail.h - h)).clamp(0., 1.);
            }
            c.rounded(rail, 6., WHITE.with_alpha(0.25));
            c.rounded(Rect::new(rail.x, y, rail.w, h), 6., WHITE.with_alpha(0.6));
        } else {
            packs.scroll = 0.;
        }
        let width = grid.w / columns as f32;
        let start = (packs.scroll / row).floor() as usize * columns;
        let end = ((packs.scroll + grid.h) / row).ceil() as usize * columns;
        let visible = &names[start..end.min(names.len())];
        packs.previews.retain(|name, _| visible.contains(&name));
        c.menu_clip(Some(grid));
        let mut pick = if k.enter() && names.len() == 1 {
            Some(names[0].clone())
        } else {
            None
        };
        for (j, &name) in visible.iter().enumerate() {
            let x = left + (j % columns) as f32 * width;
            let y = grid.y + ((j + start) / columns) as f32 * row - packs.scroll;
            let b = Rect::new(x, y, width, row);
            let hot = grid.contains(m) && b.contains(m);
            if hot && k.clicked() {
                pick = Some(name.clone());
            }
            if packs.names[i] == *name || hot {
                c.rounded(
                    b,
                    6.,
                    WHITE.with_alpha(if packs.names[i] == *name { 0.5 } else { 0.15 }),
                );
            }
            let label = fit(c, name, width - 12., 16);
            c.outlined(
                &label,
                x + (width - c.width(&label, 16)) / 2.,
                y + 21.,
                16,
                WHITE,
            );
            let tex = packs.previews.entry(name.clone()).or_insert_with(|| {
                let image = pixels(i, name).ok()?;
                let preview = image::imageops::thumbnail(&image, 256, 256);
                Some(
                    c.gpu
                        .texture(preview.width(), preview.height(), Some(&preview), false),
                )
            });
            if let Some(tex) = tex {
                c.sprite(
                    tex,
                    Rect::new(0., 0., tex.size.x, tex.size.y),
                    vec2(x + width / 2., y + 36. + height / 2.),
                    vec2(180., height),
                    0.,
                    false,
                    WHITE,
                );
            }
        }
        c.menu_clip(None);
        if let Some(name) = pick {
            a.settings.error = packs
                .select(i, &name)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        let directory = Rect::new(right - 210., 660., 168., 24.);
        let hot = directory.contains(m);
        c.rounded(
            directory,
            5.,
            WHITE.with_alpha(if hot { 0.75 } else { 0.5 }),
        );
        let label = tr("Assets directory", "Расп. текстур");
        center(c, label, directory.x + 84., 678., 16, WHITE);
        if hot && k.clicked() {
            a.settings.error = folder(i)
                .and_then(files::directory)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ddnet_selection_leaves_missing_and_invalid_slots_alone() {
        let mut p = Packs::default();
        let report=p.import_ddnet("exec bad.cfg\ncl_assets_entities \"comfort\"\ncl_asset_game \"../bad\"\ncl_asset_hud \"default\"; quit");
        assert_eq!(report.len(), 3);
        assert_eq!(p.names[0], "comfort");
        assert_eq!(p.names[1], "default");
        assert!(p.pending[0].is_some() && p.pending[1..].iter().all(Option::is_none));
    }
    #[test]
    fn ddnet_directories_and_flat_packs_share_selection_priority() -> Result<()> {
        let tmp = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let roots = [tmp.join("rivive"), tmp.join("ddnet")];
        for (i, kind) in DIRS.iter().enumerate() {
            let dir = roots[1].join("assets").join(kind);
            let nested = dir.join("Custom");
            fs::create_dir_all(&nested)?;
            let png = if i == 0 {
                "ddnet.png".to_owned()
            } else {
                format!("{kind}.png")
            };
            fs::write(nested.join(png), BASE[i])?;
            fs::write(dir.join("Flat.png"), BASE[i])?;
            let mut packs = Packs {
                tab: i,
                ..Default::default()
            };
            packs.scan_in(&roots);
            for name in ["Flat", "Custom"] {
                assert!(packs.choices.iter().any(|n| n == name));
                assert_eq!(external(i, name, &roots)?, decode(i, BASE[i])?);
            }
        }
        let local = roots[0].join("assets/game");
        fs::create_dir_all(&local)?;
        let file = local.join("Custom.png");
        fs::write(&file, include_bytes!("../../../assets/game_06.png"))?;
        let mut packs = Packs {
            tab: 1,
            ..Default::default()
        };
        packs.scan_in(&roots);
        assert_eq!(packs.choices.iter().filter(|n| *n == "Custom").count(), 1);
        assert_eq!(
            external(1, "Custom", &roots)?,
            decode(1, include_bytes!("../../../assets/game_06.png"))?
        );
        fs::write(file, b"broken")?;
        assert_eq!(external(1, "Custom", &roots)?, decode(1, BASE[1])?);
        assert!(external(1, "../Flat", &roots).is_err());
        assert_eq!(
            fs::read(roots[1].join("assets/game/Custom/game.png"))?,
            BASE[1]
        );
        fs::remove_dir_all(tmp)?;
        Ok(())
    }
    #[test]
    fn asset_selection_rejects_bad_paths_and_wrong_grid() -> Result<()> {
        let mut p = Packs::default();
        for key in ASSETS {
            p.command(key, "default")?;
        }
        p.command("cl_asset_game", "game_06")?;
        let mut value = Value::Null;
        p.save(&mut value);
        let mut another = Packs::default();
        another.load(&value);
        assert_eq!(p.names, another.names);
        assert_eq!(
            another.pending[1].as_ref().unwrap().dimensions(),
            (1024, 512)
        );
        assert!(p.command("cl_asset_game", "../no").is_err());
        assert_eq!(p.names[1], "game_06");
        assert!(decode(1, BASE[0]).is_err());
        assert!(decode(3, b"not a PNG").is_err());
        Ok(())
    }
}
