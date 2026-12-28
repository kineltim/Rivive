use super::*;
use anyhow::ensure;
use chrono::{Datelike, Timelike};
use std::io::BufReader;
use std::path::PathBuf;

fn custom_icon(c: &Canvas, name: &str) -> Option<Texture> {
    if !valid(name) {
        return None;
    }
    let name = if name.is_empty() { "none" } else { name };
    let path = directory().ok()?.join(format!("{name}.png"));
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 2 * 1024 * 1024 {
        return None;
    }
    let file = BufReader::new(std::fs::File::open(path).ok()?);
    let mut reader = image::io::Reader::with_format(file, image::ImageFormat::Png);
    let mut limits = image::io::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    reader.limits(limits);
    let pixels = reader.decode().ok()?.thumbnail(96, 64).into_rgba8();
    Some(
        c.gpu
            .texture(pixels.width(), pixels.height(), Some(&pixels), false),
    )
}

fn theme_icon(c: &Canvas, name: &str, icon: Option<&Texture>, x: f32, y: f32) {
    if let Some(texture) = icon {
        c.sprite(
            texture,
            Rect::new(0., 0., texture.size.x, texture.size.y),
            vec2(x + 12., y + 8.),
            vec2(33.6, 16.8),
            0.,
            false,
            WHITE,
        );
        return;
    }
    let rect = |dx, dy, w, h, rgb| c.draw_rectangle(x + dx, y + dy, w, h, Color::from_hex(rgb));
    if name.is_empty() {
        for i in 0..6 {
            for j in 0..4 {
                rect(
                    i as f32 * 4.,
                    j as f32 * 4.,
                    4.,
                    4.,
                    if (i + j) % 2 == 0 { 0xcccccc } else { 0x969696 },
                );
            }
        }
        return;
    }
    let (sky, land, symbol) = match name {
        "auto" => (0x78a9dc, 0x68b652, "\u{f2f1}"),
        "rand" => (0x57595b, 0x57595b, "\u{f522}"),
        "autumn" => (0xb7c9cd, 0xb5723a, ""),
        "heavens" => (0x6799eb, 0xe4eeff, ""),
        "jungle" => (0x82c654, 0x17603b, "\u{f06c}"),
        "winter" => (0x5987b7, 0xd4edff, "\u{f2dc}"),
        "newyear" => (0x282f61, 0x506293, "\u{f005}"),
        _ => (0x547992, 0x39556d, "\u{f03e}"),
    };
    rect(0., 0., 24., 16., sky);
    if symbol.is_empty() {
        c.draw_circle(x + 6., y + 5., 3.5, Color::from_hex(0xfff4bc));
    }
    for (dx, r) in [(4., 4.), (10., 3.), (16., 4.), (21., 3.)] {
        c.draw_circle(x + dx, y + 12., r, Color::from_hex(land));
    }
    rect(0., 13., 24., 3., land);
    if !symbol.is_empty() {
        c.outlined(
            symbol,
            x + 12. - c.width(symbol, 13) / 2.,
            y + 13.,
            13,
            WHITE,
        );
    }
}

// Order follows CMenuBackground::POS_* and time checkpoint tiles 35..57.
const CENTERS: [[f32; 2]; 23] = [
    [500., 500.],
    [900., 100.],
    [500., 750.],
    [500., 1200.],
    [500., 1000.],
    [600., 1000.],
    [700., 1000.],
    [200., 1000.],
    [800., 1000.],
    [900., 1000.],
    [1000., 1000.],
    [1200., 200.],
    [500., 500.],
    [1100., 1000.],
    [0., 0.],
    [1000., 1000.],
    [1100., 1000.],
    [1250., 500.],
    [500., 650.],
    [575., 575.],
    [650., 500.],
    [725., 425.],
    [800., 350.],
];

pub(in crate::desktop) struct MenuCamera {
    positions: [Vec2; 23],
    pub(in crate::desktop) center: Vec2,
    orbit: Option<(usize, i32)>,
    from: Vec2,
    direction: Vec2,
    progress: f32,
}

impl Default for MenuCamera {
    fn default() -> Self {
        Self {
            positions: CENTERS.map(Vec2::from),
            center: CENTERS[0].into(),
            orbit: None,
            from: Vec2::ZERO,
            direction: Vec2::X,
            progress: 1.,
        }
    }
}
impl MenuCamera {
    fn load(&mut self, data: &[u8]) {
        *self = Self::default();
        if let Ok(map) = rivive::map::Map::read(data) {
            for (i, &id) in map.tiles.iter().enumerate() {
                if let Some(point) = self.positions.get_mut(id.wrapping_sub(35) as usize) {
                    *point = vec2((i % map.width) as f32, (i / map.width) as f32) * 32.
                        + Vec2::splat(16.);
                }
            }
        }
    }
    pub(in crate::desktop) fn advance(&mut self, app: &App) {
        let b = &app.browser;
        let page = if app.start_settings {
            3 + app.options.ui_settings_page as usize
        } else if app.library.is_some() {
            1
        } else if app.news_scroll.is_some() {
            2
        } else if app.practice.is_some() {
            16
        } else if !app.browsing {
            0
        } else if b.lan {
            16
        } else if b.favorites_only {
            17
        } else if let Some(id) = &b.groups.active {
            18 + b
                .groups
                .favorites
                .iter()
                .position(|name| name == id)
                .unwrap_or_default()
                .min(4)
        } else {
            15
        };
        let o = &app.options;
        let destination = self.positions[page];
        let orbit = (page, o.cl_rotation_radius);
        if self.orbit != Some(orbit) {
            self.from = self.center;
            self.direction = (self.from - destination).try_normalize().unwrap_or(Vec2::X);
            self.progress = if self.orbit.is_none() { 1. } else { 0. };
            self.orbit = Some(orbit);
        }
        let dt = app.keys.dt.clamp(0., 0.1);
        if self.progress < 1. {
            self.progress = (self.progress + dt * o.cl_camera_speed as f32 / 10.).min(1.);
        } else {
            let angle = std::f32::consts::TAU * dt / o.cl_rotation_speed as f32;
            self.direction = Vec2::from_angle(angle)
                .rotate(self.direction)
                .normalize_or_zero();
        }
        let target = destination + self.direction * o.cl_rotation_radius as f32;
        self.center = target.lerp(self.from, (1. - self.progress).powi(7));
    }
}

pub(super) fn directory() -> Result<PathBuf> {
    Ok(demos::directory()?.with_file_name("themes"))
}
fn valid(key: &str) -> bool {
    key.len() < 100
        && !matches!(key, "." | "..")
        && !key.contains(['/', '\\'])
        && !key.chars().any(char::is_control)
}
fn season(month: u32, day: u32) -> &'static str {
    match (month, day) {
        (12, 31) | (1, 1) => "newyear",
        (3..=5, _) => "heavens",
        (6..=8, _) => "jungle",
        (9..=11, _) => "autumn",
        _ => "winter",
    }
}
fn variants(base: &str, hour: u32) -> [String; 3] {
    let (a, b) = if (6..18).contains(&hour) {
        ("day", "night")
    } else {
        ("night", "day")
    };
    [format!("{base}_{a}"), base.into(), format!("{base}_{b}")]
}
#[derive(Default)]
struct Choice {
    name: String,
    day: bool,
    night: bool,
}
impl Choice {
    fn label(&self, locale: crate::desktop::Locale) -> std::borrow::Cow<'_, str> {
        let tr = language(locale);
        match self.name.as_str() {
            "" => tr("(none)", "(нет)").into(),
            "auto" => tr("(seasons)", "(по сезону)").into(),
            "rand" => tr("(random)", "(случайная)").into(),
            name if self.day != self.night => {
                let part = if self.day {
                    tr("day", "день")
                } else {
                    tr("night", "ночь")
                };
                format!("{name} ({part})").into()
            }
            name => name.into(),
        }
    }
}
fn add_map(keys: &mut std::collections::BTreeMap<String, Choice>, name: &str) {
    let key = name
        .strip_suffix("_day")
        .or_else(|| name.strip_suffix("_night"))
        .unwrap_or(name);
    if !valid(key) || matches!(key, "" | "none" | "auto" | "rand") {
        return;
    }
    let choice = keys.entry(key.to_owned()).or_insert_with(|| Choice {
        name: key.into(),
        ..Default::default()
    });
    choice.day |= name.ends_with("_day");
    choice.night |= name.ends_with("_night");
}
fn list() -> Vec<Choice> {
    let mut keys = std::collections::BTreeMap::new();
    for (name, _) in assets::THEMES {
        add_map(&mut keys, name);
    }
    if let Ok(dir) = directory()
        && let Ok(entries) = std::fs::read_dir(dir)
    {
        for entry in entries.flatten().take(512) {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_file())
                && path.extension().is_some_and(|ext| ext == "map")
                && let Some(s) = path.file_stem().and_then(|s| s.to_str())
            {
                add_map(&mut keys, s);
            }
        }
    }
    ["", "auto", "rand"]
        .into_iter()
        .map(|name| Choice {
            name: name.into(),
            ..Default::default()
        })
        .chain(keys.into_values())
        .collect()
}
pub(in crate::desktop) struct Theme {
    pub(in crate::desktop) name: String,
    choices: Vec<Choice>,
    dirty: bool,
    failed: bool,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            name: "auto".into(),
            choices: Vec::new(),
            dirty: true,
            failed: false,
        }
    }
}
impl Theme {
    pub(in crate::desktop) fn select(&mut self, name: &str) -> Result<()> {
        ensure!(valid(name), "Invalid theme name");
        self.name = name.to_owned();
        self.dirty = true;
        Ok(())
    }
    fn load(&self, c: &Canvas, camera: &mut MenuCamera) -> Result<Option<Scene>> {
        let now = chrono::Local::now();
        let base = match self.name.as_str() {
            "" => return Ok(None),
            "auto" => season(now.month(), now.day()),
            "rand" if self.choices.len() <= 3 => return Ok(None),
            "rand" => {
                &self.choices
                    [3 + (uuid::Uuid::new_v4().as_u128() as usize % (self.choices.len() - 3))]
                    .name
            }
            n => n,
        };
        let mut failure = None;
        for key in variants(base, now.hour()) {
            if let Ok(dir) = directory() {
                let path = dir.join(format!("{key}.map"));
                if path.exists() {
                    match editor::read(&path).and_then(|bytes| {
                        let scene = Scene::load(c, &bytes)?;
                        ensure!(scene.has_art(), "No visible map layers");
                        camera.load(&bytes);
                        Ok(scene)
                    }) {
                        Ok(scene) => return Ok(Some(scene)),
                        Err(e) => failure = Some(e.context(format!("{key}.map"))),
                    }
                }
            }
            if let Some((_, data)) = assets::THEMES.iter().find(|(name, _)| *name == key) {
                let scene = Scene::load(c, data)?;
                camera.load(data);
                return Ok(Some(scene));
            }
        }
        Err(failure.unwrap_or_else(|| anyhow::anyhow!("Unknown menu theme '{base}'")))
    }
    pub(in crate::desktop) fn update(&mut self, renderer: &mut Renderer) -> Result<()> {
        if self.dirty {
            self.dirty = false;
            if self.choices.is_empty() {
                self.choices = list();
            }
            renderer.theme = None;
            renderer.menu_camera = MenuCamera::default();
            let result = self.load(&renderer.canvas, &mut renderer.menu_camera);
            self.failed = result.is_err();
            renderer.theme = result?;
        }
        Ok(())
    }
}
impl App {
    pub(super) fn theme_list(&mut self, c: &Canvas, m: Vec2, area: Rect) {
        let tr = language(self.locale);
        let theme = &mut self.menu_theme;
        if theme.choices.is_empty() || self.keys.pressed(KeyCode::F5) {
            theme.choices = list();
            theme.dirty = true;
        }
        let title = if theme.failed {
            fit(
                c,
                &format!(
                    "{}: {}",
                    tr("Cannot load theme", "Не удалось загрузить тему"),
                    theme.name
                ),
                area.w,
                16,
            )
        } else {
            tr("Theme", "Тема").to_owned()
        };
        c.outlined(
            &title,
            area.x + (area.w - c.width(&title, 16)) / 2.,
            area.y - 9.,
            16,
            if theme.failed { PINK } else { WHITE },
        );
        let total = theme.choices.len() as f32 * 24.;
        let max = (total - area.h).max(0.);
        let scroll = &mut self.settings.theme_scroll;
        let current = theme
            .choices
            .iter()
            .position(|choice| choice.name == theme.name);
        let mut next = current;
        if self.settings.number.is_none() {
            if self.keys.pressed(KeyCode::Home) {
                next = Some(0);
            } else if self.keys.pressed(KeyCode::End) {
                next = Some(theme.choices.len() - 1);
            } else if self.keys.pressed(KeyCode::ArrowDown) {
                next = Some(current.map_or(0, |i| (i + 1).min(theme.choices.len() - 1)));
            } else if self.keys.pressed(KeyCode::ArrowUp) {
                next = Some(current.unwrap_or_default().saturating_sub(1));
            }
        }
        if next != current
            && let Some(index) = next
        {
            theme.name.clone_from(&theme.choices[index].name);
            theme.dirty = true;
            self.settings.error.clear();
        }
        if self.settings.theme_shown.as_ref() != Some(&theme.name) || self.keys.pressed(KeyCode::F5)
        {
            let top = next.unwrap_or_default() as f32 * 24.;
            *scroll = scroll.clamp(top + 24. - area.h, top);
            self.settings.theme_shown = Some(theme.name.clone());
        }
        *scroll = scroll.clamp(0., max);
        if area.contains(m) {
            *scroll = (*scroll - self.keys.wheel * 72.).clamp(0., max);
        }
        if !self.keys.left_down() {
            self.settings.theme_grab = None;
        }
        if max > 0. {
            let rail = Rect::new(area.x + area.w - 18., area.y + 6., 12., area.h - 12.);
            let height = (rail.h * area.h / total).max(20.);
            let travel = rail.h - height;
            let y = rail.y + travel * *scroll / max;
            if rail.contains(m) && self.keys.clicked() {
                self.settings.theme_grab = Some(if (y..=y + height).contains(&m.y) {
                    m.y - y
                } else {
                    height / 2.
                });
            }
            if let Some(grab) = self.settings.theme_grab {
                *scroll = max * ((m.y - rail.y - grab) / travel).clamp(0., 1.);
            }
            let y = rail.y + travel * *scroll / max;
            c.rounded(rail, 6., WHITE.with_alpha(0.25));
            c.rounded(
                Rect::new(rail.x, y, rail.w, height),
                6.,
                WHITE.with_alpha(0.75),
            );
        }
        c.menu_clip(Some(area));
        if self.keys.pressed(KeyCode::F5) {
            self.settings.theme_icons.clear();
        }
        for (i, choice) in theme.choices.iter().enumerate() {
            let name = &choice.name;
            let b = Rect::new(area.x, area.y + i as f32 * 24. - *scroll, area.w - 24., 24.);
            if b.y + b.h <= area.y || b.y >= area.y + area.h {
                continue;
            }
            let hot = area.contains(m) && b.contains(m) && self.settings.theme_grab.is_none();
            if hot && self.keys.clicked() {
                theme.name.clone_from(name);
                theme.dirty = true;
                self.settings.error.clear();
            }
            if theme.name == *name || hot {
                c.rounded(
                    b,
                    5.,
                    WHITE.with_alpha(if theme.name == *name { 0.5 } else { 0.2 }),
                );
            }
            let icons = &mut self.settings.theme_icons;
            if !icons.contains_key(name) {
                icons.insert(name.clone(), custom_icon(c, name));
            }
            theme_icon(c, name, icons[name].as_ref(), b.x + 12., b.y + 4.);
            let label = choice.label(self.locale);
            c.outlined(
                &fit(c, &label, b.w - 54., 16),
                b.x + 48.,
                b.y + 18.,
                16,
                WHITE,
            );
        }
        c.menu_clip(None);
    }

    pub(super) fn theme_buttons(&mut self, c: &Canvas, m: Vec2) {
        let tr = language(self.locale);
        let theme = &mut self.menu_theme;
        if theme.choices.is_empty() {
            theme.choices = list();
        }
        let label = match theme.name.as_str() {
            "" => tr("None", "Нет"),
            "auto" => tr("Seasonal", "По сезону"),
            "rand" => tr("Random", "Случайная"),
            n => n,
        };
        text(c, tr("Menu theme", "Фон меню"), 55., 143., 18, WHITE);
        center(
            c,
            &fit(c, label, 181., 17),
            315.,
            143.,
            17,
            if theme.failed { PINK } else { MINT },
        );
        for (x, step, caption) in [(176., -1, "‹"), (411., 1, "›")] {
            if button(
                &self.keys,
                c,
                Rect::new(x, 116., 40., 40.),
                caption,
                m,
                false,
            ) {
                let current = theme
                    .choices
                    .iter()
                    .position(|k| k.name == theme.name)
                    .unwrap_or_default();
                let next =
                    (current as isize + step).rem_euclid(theme.choices.len() as isize) as usize;
                theme.name.clone_from(&theme.choices[next].name);
                theme.dirty = true;
                self.settings.error.clear();
            }
        }
        if button(
            &self.keys,
            c,
            Rect::new(465., 116., 161., 40.),
            tr("Themes folder", "Папка тем"),
            m,
            false,
        ) {
            self.settings.error = directory()
                .and_then(files::directory)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        if button(
            &self.keys,
            c,
            Rect::new(633., 116., 143., 40.),
            tr("Refresh  F5", "Обновить  F5"),
            m,
            false,
        ) || self.keys.pressed(KeyCode::F5)
        {
            theme.choices = list();
            self.settings.theme_icons.clear();
            theme.dirty = true;
            self.settings.error.clear();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn variants_share_one_row_and_reserved_names_are_ignored() {
        let mut keys = std::collections::BTreeMap::new();
        for file in [
            "none",
            "rand_day",
            "auto_night",
            "_day",
            "plain",
            "dawn_day",
            "dark_night",
            "both_night",
            "both",
            "both_day",
        ] {
            add_map(&mut keys, file);
        }
        assert_eq!(keys.len(), 4);
        assert_eq!(
            keys["plain"].label(crate::desktop::Locale::ENGLISH),
            "plain"
        );
        assert_eq!(
            keys["dawn"].label(crate::desktop::Locale::ENGLISH),
            "dawn (day)"
        );
        assert_eq!(
            keys["dark"].label(crate::desktop::Locale::RUSSIAN),
            "dark (ночь)"
        );
        assert_eq!(keys["both"].label(crate::desktop::Locale::ENGLISH), "both");
    }
    #[test]
    fn theme_variants_and_paths() -> Result<()> {
        assert_eq!(season(1, 1), "newyear");
        assert_eq!(season(12, 30), "winter");
        assert_eq!(
            variants("autumn", 6),
            ["autumn_day", "autumn", "autumn_night"]
        );
        assert_eq!(variants("winter", 18)[0], "winter_night");
        let mut t = Theme::default();
        for name in ["../bad", "/tmp/map", "..", "x\\y", "a\nb"] {
            assert!(t.select(name).is_err());
        }
        for name in ["", "auto", "rand", "jungle", "heavens_night"] {
            t.select(name)?;
        }
        Ok(())
    }
    #[test]
    #[ignore = "requires Vulkan"]
    fn supplied_menu_themes() -> Result<()> {
        let canvas = Canvas::new(vulkan::Gpu::new(None)?, vec2(1280., 800.))?;
        for (name, data) in assets::THEMES {
            assert!(Scene::load(&canvas, data)?.has_art(), "{name}");
        }
        Ok(())
    }
}
