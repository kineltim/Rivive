//! Shared settings menu for the start screen and a live connection.
//! The order of the tabs is part of the persisted ui_settings_page interface.
use super::{
    scroll::{Region as Scroll, page_step},
    ui::{MINT, MUTED, button, center, fit, text},
    *,
};
mod appearance;
pub(super) use appearance::check;
mod background;
mod bindings;
mod ddnet;
mod display;
pub(super) use background::Background;
mod files;
mod general;
mod languages;
pub(super) use display::Display;
pub(super) use files::{directory as open_directory, open as open_link};
mod options;
mod packs;
mod player;
mod rows;
mod tee;
mod themes;
pub(super) use options::{NAMES, Options, color};
pub(super) use packs::{ASSETS, Packs};
use rows::{Row, rows};
use serde_json::Value;
pub(super) use themes::{MenuCamera, Theme};

#[derive(Default)]
pub(super) struct Panel {
    pub(super) import: Option<std::thread::JoinHandle<Result<prefs::Preferences>>>,
    pub(super) import_message: String,
    languages: languages::List,
    sub: usize,
    pub(super) preview_sound: Option<i32>,
    volume_row: usize,
    drag: Option<(&'static str, usize)>,
    slider_grab_offset: f32,
    field: Option<usize>,
    flags: player::FlagList,
    skins: tee::SkinList,
    content: Scroll,
    theme_scroll: Scroll,
    theme_shown: Option<String>,
    theme_icons: std::collections::HashMap<String, Option<Texture>>,
    video_menu: Option<(usize, usize)>,
    mode_scroll: Scroll,
    bindings: bindings::List,
    number: Option<(&'static str, i32, i32)>,
    hook_pressed: bool,
    preview_dummy: bool,
    swatch: Option<&'static str>,
    draft: String,
    pub(super) error: String,
    pub(super) values: Value,
}
const TABS: [(&str, &str); 11] = [
    ("Language", "Язык"),
    ("General", "Основное"),
    ("Player", "Игрок"),
    ("Tee", "Тии"),
    ("Appearance", "Отображение"),
    ("Controls", "Управление"),
    ("Graphics", "Графика"),
    ("Sound", "Звук"),
    ("DDNet", "DDNet"),
    ("Assets", "Текстуры"),
    ("Credits", "Авторы"),
];

impl App {
    pub(super) fn settings_shortcuts(&mut self) {
        if self.client.is_none()
            || self.keys.overlay_open()
            || self.controls.chat.is_some()
            || self.active_client().playback().is_some()
            || self.active_client().state() != State::Online
        {
            return;
        }
        let page = if self.keys.ctrl_pressed(KeyCode::F1) {
            5
        } else if self.keys.ctrl_pressed(KeyCode::F9) {
            4
        } else if self.keys.hit(Action::SoundPanel) {
            7
        } else {
            return;
        };
        self.options.ui_settings_page = page;
        self.open_game_settings();
    }
    pub(super) fn close_settings(&mut self) {
        if self.keys.game_menu {
            self.leave_menu();
        } else {
            self.start_settings = false;
            self.keys.reset();
        }
    }
    pub(super) fn open_settings(&mut self) {
        self.start_settings = true;
        self.settings = Panel::default();
        self.selected = false;
        self.keys.reset();
    }
    fn edit_profile(&mut self, values: &[(&'static str, String, usize)], i: usize) {
        self.keys.ime_prompt_changed();
        self.settings.field = Some(i);
        self.settings.draft.clone_from(&values[i].1);
        self.selected = true;
    }
    pub(super) fn commit_profile(&mut self) -> bool {
        if let Some(i) = self.settings.field {
            let key = match (i, self.edit_dummy) {
                (0, false) => "player_name",
                (0, true) => "dummy_name",
                (1, false) => "player_clan",
                (1, true) => "dummy_clan",
                (3, _) => "cl_background_entities",
                _ => "cl_run_on_join",
            };
            if let Err(e) = self.command(&format!("{key} \"{}\"", self.settings.draft)) {
                self.settings.error = e.to_string();
                return false;
            }
            self.settings.field = None;
            self.selected = false;
            self.settings.error.clear();
        }
        true
    }
    fn set_row(&mut self, key: &str, v: i32) {
        self.settings.error.clear();
        if key == "snd_background_music_volume" && v > 0 && v != i32::from(self.levels.music) {
            self.options.snd_enable_music = 1;
        }
        if key == "cl_chat_width" {
            if let Err(e) = self.keys.chat.set_menu_width(v) {
                self.settings.error = e.to_string();
            }
        } else if matches!(
            key,
            "cl_hook_coll_tip_color" | "cl_chat_background_color" | "ui_color"
        ) {
            if let Err(e) = self.command(&format!("{key} {}", v as u32)) {
                self.settings.error = e.to_string();
            }
        } else if let Err(e) = self.command(&format!("{key} {v}")) {
            self.settings.error = e.to_string();
        }
        self.settings.values = Value::Null;
    }
    fn finish_number(&mut self) -> bool {
        let Some((key, min, max)) = self.settings.number else {
            return true;
        };
        let Ok(value) = self.settings.draft.trim().parse::<i32>() else {
            self.settings.error = format!("{key}   {min} … {max}");
            return false;
        };
        if !(min..=max).contains(&value) {
            self.settings.error = format!("{key}   {min} … {max}");
            return false;
        }
        self.set_row(key, value);
        if !self.settings.error.is_empty() {
            return false;
        }
        self.settings.number = None;
        self.selected = false;
        true
    }
    pub(super) fn settings_menu(&mut self, r: &Renderer, m: Vec2) {
        self.keys.scroll_ms = self.options.ui_smooth_scroll_time;
        let c = &r.canvas;
        let tr = language(self.locale);
        let tab = self.options.ui_settings_page as usize;
        if self.skin_dialog(c, m) {
            return;
        }
        if let Some(key) = self.settings.swatch {
            if self.keys.pressed(KeyCode::Escape)
                || self.keys.enter()
                || self.keys.clicked() && !Rect::new(130., 295., 764., 130.).contains(m)
            {
                self.settings.swatch = None;
                self.settings.drag = None;
                self.keys.reset();
                return;
            }
            if !self.keys.left_down() {
                self.settings.drag = None;
            }
            let items = rows(self, tab as i32, self.settings.sub);
            if let Some(row) = items.iter().find(|row| row.key == key) {
                if self.settings.values.is_null() {
                    self.settings.values = prefs::Preferences::panel(self);
                }
                c.rounded(
                    Rect::new(130., 295., 764., 130.),
                    12.,
                    BLACK.with_alpha(0.85),
                );
                center(c, row.label, 512., 331., 22, WHITE);
                if let Some(value) = self.color_picker(c, m, row) {
                    self.set_row(key, value);
                }
            } else {
                self.settings.swatch = None;
            }
            return;
        }
        let online = self.client.is_some();
        let edge = (360. * c.size.x / c.size.y).max(512.) - 12.;
        let left = 512. - edge;
        let sidebar = 512. + edge - 144.;
        let active = if online {
            self.hud.menu_color(true)
        } else {
            BLACK.with_alpha(0.5)
        };
        let inactive = if online {
            self.hud.menu_color(false)
        } else {
            BLACK.with_alpha(0.25)
        };
        c.rounded_corners(
            Rect::new(left, 40., sidebar - left, 668.),
            12.,
            active,
            [false, false, true, true],
        );
        c.rounded_corners(
            Rect::new(sidebar, 40., 144., 60.),
            12.,
            active,
            [false, false, false, true],
        );
        if self.keys.pressed(KeyCode::Escape) && self.settings.video_menu.take().is_some() {
            self.keys.reset();
            return;
        }
        if self.keys.pressed(KeyCode::Escape)
            && (self.settings.field.is_some() || self.settings.number.is_some())
        {
            self.settings.number = None;
            self.settings.field = None;
            self.settings.error.clear();
            self.selected = false;
            return;
        }
        // Enter may share a frame with the last digit. Only the original field owns it.
        let editing_number = self.settings.number.is_some();
        if editing_number {
            self.keys
                .edit(&mut self.settings.draft, 11, &mut self.selected);
            if (self.keys.enter()
                || self.keys.clicked()
                || self.keys.wheel != 0.
                || self.keys.pressed(KeyCode::PageUp)
                || self.keys.pressed(KeyCode::PageDown))
                && !self.finish_number()
            {
                self.selected = true;
                self.keys.reset();
            }
        }
        let block_bar = self.settings.video_menu.is_some() || self.keys.binding.is_some();
        if !online && r.menu_bar(self, m) {
            return;
        }
        if self.keys.pressed(KeyCode::Escape)
            || online
                && !editing_number
                && match tab {
                    4 => self.keys.pressed(KeyCode::F9),
                    5 => self.keys.ctrl_pressed(KeyCode::F1),
                    7 => self.keys.pressed(KeyCode::F9) || self.keys.enter(),
                    _ => false,
                }
        {
            if self.commit_profile() {
                self.close_settings();
            }
            return;
        }
        for (i, &(en, ru)) in TABS.iter().enumerate() {
            let rect = Rect::new(sidebar, 112. + i as f32 * 43.2, 144., 31.2);
            let hot = rect.contains(m);
            let selected = i == tab;
            c.rounded_corners(
                Rect::new(
                    rect.x,
                    rect.y,
                    rect.w + if selected || hot { 6. } else { 0. },
                    rect.h,
                ),
                12.,
                if i == tab {
                    active
                } else if hot {
                    BLACK.with_alpha(0.38)
                } else {
                    inactive
                },
                [false, true, false, true],
            );
            let label = if i == 3 && self.config.sixup {
                tr("Tee 0.7", "Персонаж 0.7")
            } else {
                tr(en, ru)
            };
            let size = (12..=21)
                .rev()
                .find(|&s| c.width(label, s) <= 138.)
                .unwrap_or(12);
            let label = fit(c, label, 138., size);
            c.outlined(
                &label,
                sidebar + (144. - c.width(&label, size)) * 0.5,
                rect.y + 23.,
                size,
                WHITE,
            );
            if hot && self.keys.clicked() && self.commit_profile() {
                self.options.ui_settings_page = i as i32;
                self.settings = Panel::default();
                self.selected = false;
                return;
            }
        }
        if !self.keys.left_down() {
            self.settings.drag = None;
        }
        if tab == 4 && !editing_number && self.keys.pressed(KeyCode::F3) {
            self.settings.sub = if self.settings.sub == 2 { 0 } else { 2 };
            self.settings.drag = None;
        }
        match tab {
            0 => self.language_page(r, m, left + 24., sidebar - 24.),
            1 => self.general_page(r, m, left + 24., sidebar - 24.),
            2 => self.player_page(r, m, left + 24., sidebar - 24.),
            3 => self.tee_page(r, m, left + 24., sidebar - 24.),
            4 => self.appearance_page(r, m, left + 24., sidebar - 24.),
            5 => self.bindings_page(r, m, left + 24., sidebar - 24., editing_number),
            6 => self.graphics_page(r, m, left + 24., sidebar - 24., editing_number),
            7 => self.sound_page(c, m, left + 24., sidebar - 24.),
            8 => self.ddnet_page(r, m, left + 24., sidebar - 24.),
            9 => r.assets_page(self, m, left + 24., sidebar - 24.),
            10 => credits(
                c,
                self.locale,
                &self.keys,
                m,
                &mut self.settings,
                left + 24.,
                sidebar - 24.,
            ),
            _ => unreachable!("ui_settings_page is bounded by the settings registry"),
        }
        if !self.settings.error.is_empty() {
            text(
                c,
                &fit(c, &self.settings.error, 718., 15),
                54.,
                670.,
                15,
                Color::from_hex(0xffb3a5),
            );
        }
        if online {
            self.pause_bar(c, if block_bar { Vec2::splat(-10000.) } else { m });
        }
    }

    // CSkins::RandomizeSkin pairs complementary, triadic or analogous hues.
    fn random_skin(&mut self, seed: [u8; 16]) -> Result<()> {
        let eligible: Vec<_> = self
            .skin_names
            .iter()
            .filter(|s| {
                !s.starts_with("x_") && skin::online::valid(s) && self.skin_settings.allows(s)
            })
            .collect();
        let index = u16::from_be_bytes([seed[0], seed[1]]) as usize % eligible.len().max(1);
        let mut cfg = self.config.clone();
        let (name, colors) = if self.edit_dummy {
            (&mut cfg.dummy_skin, &mut cfg.dummy_colors)
        } else {
            (&mut cfg.skin, &mut cfg.colors)
        };
        *name = eligible
            .get(index)
            .map_or_else(|| "default".into(), |s| (*s).clone());
        if colors.enabled {
            let unit = |i: usize| seed[i] as f32 / 255.;
            let sat = (0.3 + 0.7 * unit(2)).powi(2);
            let pack = |h: f32, l: f32| {
                let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as i32;
                (byte(h.rem_euclid(1.)) << 16) | (byte(sat / (1. - l)) << 8) | byte(l)
            };
            let delta = [0.5, 1. / 3., -1. / 3., 1. / 12., -1. / 12.][seed[5] as usize % 5];
            colors.body = pack(unit(3), unit(4) * (1. - sat));
            colors.feet = pack(unit(3) + delta, unit(7));
        }
        if let Some(main) = &mut self.client {
            main.update_profile(&cfg)?;
        }
        if let Some(d) = &mut self.dummy {
            d.client.update_profile(&cfg)?;
        }
        self.config = cfg;
        self.settings.values = Value::Null;
        Ok(())
    }

    fn set_lasers(&mut self, items: &[Row], copy_rifle: bool) {
        for row in items.iter().filter(|row| row.key.starts_with("cl_laser_")) {
            let value = if !copy_rifle {
                default_color(row.key)
            } else if row.key.ends_with("_inner_color") {
                self.options.cl_laser_rifle_inner_color
            } else {
                self.options.cl_laser_rifle_outline_color
            };
            self.set_row(row.key, value);
        }
    }

    fn color_picker(&mut self, c: &Canvas, m: Vec2, row: &Row) -> Option<i32> {
        let k = &self.keys;
        let value = self.settings.values[row.key].as_i64()? as i32;
        let y = 373.;
        let tip = row.max == i32::MAX;
        let tr = language(self.locale);
        if button(
            k,
            c,
            Rect::new(315., y - 15., 82., 30.),
            tr("Reset", "Сброс"),
            m,
            false,
        ) {
            return Some(default_color(row.key));
        }
        let tint = if tip {
            color(value).with_alpha((value as u32 >> 24) as f32 / 255.)
        } else {
            color(value)
        };
        c.rounded(Rect::new(408., y - 15., 42., 30.), 5., tint);
        let width = if tip { 64. } else { 87. };
        for i in 0..if tip { 4 } else { 3 } {
            let shift = [16, 8, 0, 24][i];
            let x = 466. + i as f32 * if tip { 76. } else { 102. };
            let track = Rect::new(x, y - 13., width + 4., 26.);
            let n = ((value >> shift) & 255) as f32;
            for j in 0..22 {
                let part = (j * 255 / 21) << shift;
                let col = if i == 3 {
                    WHITE.with_alpha(j as f32 / 21.)
                } else {
                    color((value & !(255 << shift)) | part)
                };
                c.draw_rectangle(
                    x + j as f32 * width / 22.,
                    y - 6.,
                    width / 22. + 0.1,
                    12.,
                    col,
                );
            }
            c.draw_rectangle(x + width * n / 255., y - 10., 2., 20., WHITE);
            if track.contains(m) && k.clicked() {
                self.settings.drag = Some((row.key, i));
            }
            if self.settings.drag == Some((row.key, i)) {
                let next = (value & !(255 << shift))
                    | ((((m.x - x) / width).clamp(0., 1.) * 255.).round() as i32) << shift;
                if next != value {
                    return Some(next);
                }
            }
        }
        None
    }
}

fn default_color(key: &str) -> i32 {
    if let Some(i) = hud::PACKED_COLORS.iter().position(|k| *k == key) {
        hud::Settings::default().packed_colors[i] as i32
    } else {
        Options::default_value(key).unwrap_or(65408)
    }
}

fn credits(
    c: &Canvas,
    locale: crate::desktop::Locale,
    k: &Keys,
    m: Vec2,
    p: &mut Panel,
    left: f32,
    right: f32,
) {
    let tr = language(locale);
    let mut link = |y: f32, prefix: &str, label: &str, suffix: &str, url: &str| {
        let x = left + c.width(prefix, 19);
        let width = c.width(label, 19);
        let hot = Rect::new(x, y - 16., width, 19.).contains(m);
        let color = if hot {
            WHITE
        } else {
            Color::from_hex(0x66baff)
        };
        c.outlined(prefix, left, y, 19, WHITE);
        c.outlined(label, x, y, 19, color);
        c.draw_rectangle(x, y + 2., width, 1., color);
        c.outlined(suffix, x + width, y, 19, WHITE);
        if hot && k.clicked() {
            p.error = files::open(url)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
    };
    link(
        80.,
        tr("DDNet is run by the ", "Проект поддерживает "),
        tr("DDNet staff", "команда DDNet"),
        ".",
        "https://ddnet.org/staff",
    );
    link(
        99.,
        "",
        tr("Great maps", "Отличные карты"),
        tr(
            " and many ideas from the community.",
            " и множество идей предложило сообщество.",
        ),
        "https://ddnet.org/releases/",
    );
    let names = include_str!("../../assets/credits.txt")
        .lines()
        .next()
        .unwrap();
    let mut y = 137.;
    let names = if locale.is_russian() {
        names
            .replacen("Help and code by ", "Код и помощь: ", 1)
            .replace(" & others", " и другие")
    } else {
        names.to_owned()
    };
    for line in chat::wrap(&names, right - left, |s| c.width(s, 19)) {
        c.outlined(line, left, y, 19, WHITE);
        y += 19.;
    }
    c.outlined(
        tr(
            "Based on DDRace by the DDRace developers,",
            "В основе игры лежит DDRace, созданный командой DDRace.",
        ),
        left,
        y + 19.,
        19,
        WHITE,
    );
    link(
        y + 38.,
        tr(
            "which is a mod of ",
            "DDRace представляет собой модификацию ",
        ),
        "Teeworlds",
        tr(" by the Teeworlds developers.", " от команды Teeworlds."),
        "https://teeworlds.com/",
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App {
        App::new(vec2(1024., 720.), Config::default(), None, false)
    }
    #[test]
    fn page_keys_scroll_only_the_hovered_list_within_bounds() {
        let mut a = app();
        let mut list = Scroll::default();
        a.keys.press(KeyCode::PageDown, false, None);
        list.advance(&a.keys, false, 120., 600.);
        assert_eq!(list.offset, 0.);
        list.advance(&a.keys, true, 120., 0.);
        assert_eq!(list.offset, 0.);
        list.advance(&a.keys, true, 120., 600.);
        assert_eq!(list.offset, 480.);
        list.advance(&a.keys, true, 120., 600.);
        assert_eq!(list.offset, 600.);
        a.keys.reset();
        a.keys.press(KeyCode::PageUp, false, None);
        list.advance(&a.keys, true, 120., 600.);
        assert_eq!(list.offset, 120.);
        a.keys.reset();
        a.keys.wheel = 2.;
        list.advance(&a.keys, true, 120., 600.);
        assert_eq!(list.offset, 0.);
    }
    #[test]
    fn random_skin_respects_selected_profile() -> Result<()> {
        let mut a = app();
        a.skin_names = vec!["x_ninja".into(), "bluekitty".into()];
        a.config.dummy_colors.enabled = true;
        a.edit_dummy = true;
        let old = a.config.clone();
        a.random_skin([255; 16])?;
        assert_eq!(a.config.dummy_skin, "bluekitty");
        assert_ne!(a.config.dummy_colors.body, old.dummy_colors.body);
        assert_eq!(a.config.skin, old.skin);
        assert_eq!(a.config.colors, old.colors);
        Ok(())
    }
    #[test]
    fn overlay_slider_binds_and_text_bounds() -> Result<()> {
        let mut a = app();
        a.command("cl_overlay_entities 45")?;
        assert_eq!(a.options.cl_overlay_entities, 45);
        a.command("toggle cl_overlay_entities 45 75")?;
        assert_eq!(a.options.cl_overlay_entities, 75);
        assert!(a.command("cl_overlay_entities 101").is_err());
        assert!(a.command("cl_text_entities_size 19").is_err());
        a.command("cl_text_entities_size 20")?;
        assert_eq!(prefs::Preferences::panel(&a)["cl_text_entities_size"], 20);
        Ok(())
    }
    #[test]
    fn exact_numbers_and_laser_buttons() {
        let mut a = app();
        a.settings.number = Some(("inp_mousesens", 1, input::MOUSE_SENS_MAX));
        a.settings.draft = "0".into();
        assert!(!a.finish_number());
        assert!(a.settings.number.is_some());
        a.settings.draft = "3".into();
        assert!(a.finish_number());
        assert_eq!(a.keys.sensitivity, 0.03);
        assert!(a.settings.error.is_empty());
        let items = rows(&mut a, 4, 5);
        a.set_row("cl_laser_rifle_inner_color", 0x456789);
        a.set_lasers(&items, true);
        assert_eq!(a.options.cl_laser_dragger_inner_color, 0x456789);
        assert_eq!(
            a.options.cl_laser_sg_outline_color,
            a.options.cl_laser_rifle_outline_color
        );
        a.set_lasers(&items, false);
        for row in items {
            assert_eq!(
                prefs::Preferences::panel(&a)[row.key],
                default_color(row.key)
            );
        }
        a.set_row("cl_hook_coll_tip_color", 0xfe11aa77u32 as i32);
        assert_eq!(a.hud.packed_colors[3], 0xfe11aa77);
    }
    #[test]
    fn settings_widgets_have_readers_and_writers() -> Result<()> {
        let mut a = app();
        let mut keys = std::collections::BTreeSet::new();
        for (tab, sub) in [
            (1, 0),
            (3, 0),
            (4, 0),
            (4, 1),
            (4, 2),
            (4, 3),
            (4, 4),
            (4, 5),
            (5, 0),
            (6, 0),
            (7, 0),
            (8, 0),
            (3, 1),
        ] {
            a.edit_dummy = tab == 3 && sub == 1;
            let fields = rows(&mut a, tab, sub);
            assert!(!fields.is_empty());
            for row in fields {
                let key = row.key;
                if !keys.insert(key) {
                    assert!(a.edit_dummy, "duplicate setting: {key}");
                    continue;
                }
                let read = |a: &App| {
                    let v = &prefs::Preferences::panel(a)[key];
                    v.as_i64()
                        .map(|n| n as i32)
                        .or_else(|| v.as_bool().map(i32::from))
                        .unwrap_or_else(|| panic!("missing {key}"))
                };
                let original = read(&a);
                assert!((row.min..=row.max).contains(&original), "{key} {original}");
                let after = if original == row.min {
                    row.max
                } else {
                    row.min
                };
                a.set_row(key, after);
                assert_eq!(a.settings.error, "", "{key}");
                assert_eq!(read(&a), after, "{key}");
                a.set_row(key, original);
                assert_eq!(read(&a), original, "{key}");
            }
        }
        println!(
            "{} distinct numeric and color settings exercised through panel",
            keys.len()
        );
        assert!(keys.len() > 125);
        Ok(())
    }
    #[test]
    fn sound_switches_and_frame_limits() -> Result<()> {
        let mut a = app();
        let world = |id| rivive::SoundEvent {
            id,
            position: Some([10, 20]),
        };
        a.command("snd_gun 0")?;
        assert!(!a.options.sound(&world(0), true) && a.options.sound(&world(12), true));
        a.command("snd_long_pain 0")?;
        assert!(!a.options.sound(&world(12), true) && a.options.sound(&world(3), true));
        for id in [0, 12] {
            assert!(a.options.sound(&world(id), false));
            assert!(a.options.sound(&rivive::SoundEvent::global(id), true));
        }
        a.command("snd_game 0")?;
        assert!(!a.options.sound(&world(0), false));
        assert!(!a.options.sound(&world(3), true) && a.options.sound(&world(33), true));
        a.command("cl_refresh_rate 180")?;
        a.command("cl_refresh_rate_inactive 25")?;
        assert_eq!(a.options.update_rate(false), 25);
        assert_eq!(a.options.update_rate(true), 180);
        a.options.cl_refresh_rate_inactive = 0;
        assert_eq!(a.options.update_rate(false), 180);
        let mut saved = Value::Null;
        a.options.save(&mut saved);
        let mut restored = Options::default();
        restored.load(&saved);
        assert_eq!(restored.snd_gun, 0);
        assert_eq!(restored.cl_refresh_rate, 180);
        assert!(a.command("ui_settings_page 11").is_err());
        assert!(a.command("cl_laser_sg_inner_color 16777216").is_err());
        a.command("cl_laser_sg_inner_color 0x0000ff")?;
        assert_eq!(a.options.laser(1, 0).1.0, WHITE.0);
        assert_eq!(a.options.laser(6, 2).0.0, a.options.laser(3, 0).0.0);
        Ok(())
    }
}
