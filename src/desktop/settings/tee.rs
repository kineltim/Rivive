use super::*;
use appearance::{check, small_button};
use rivive::Skin7;

const DICE: [&str; 6] = [
    "\u{f525}", "\u{f528}", "\u{f527}", "\u{f524}", "\u{f523}", "\u{f526}",
];
const TEE_SCALE: f32 = 60. / 64.;

fn tee_button(c: &Canvas, b: Rect, label: &str, size: u16, m: Vec2) -> bool {
    let hot = b.contains(m);
    c.rounded(b, 6., WHITE.with_alpha(if hot { 0.75 } else { 0.5 }));
    c.outlined(
        label,
        b.x + (b.w - c.width(label, size)) / 2.,
        b.y + b.h / 2. + size as f32 * 0.35,
        size,
        WHITE,
    );
    hot
}

#[derive(Default)]
pub(super) struct SkinList {
    die: usize,
    seven: Option<bool>,
    personal: Option<Vec<(String, Skin7)>>,
    query: String,
    cursor: usize,
    scroll: f32,
    grab: Option<f32>,
    editing: Option<usize>,
    draft: String,
}

impl App {
    fn apply_skin_field(&mut self, field: usize, value: &str) {
        let key = if field == 1 {
            "cl_skin_prefix"
        } else if self.edit_dummy {
            "dummy_skin"
        } else {
            "player_skin"
        };
        self.settings.error = self
            .command(&format!("{key} \"{value}\""))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
    }

    pub(super) fn tee_page(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        let c = &r.canvas;
        if self.keys.pressed(KeyCode::PageDown) && self.settings.sub == 0 {
            self.settings.sub = 1;
            self.keys.reset();
        } else if self.keys.pressed(KeyCode::PageUp) && self.settings.page == 0 {
            self.settings.sub = 0;
        }
        if self.settings.sub == 1 {
            self.option_page(r, m, 3);
            return;
        }
        let seven = self
            .settings
            .skins
            .seven
            .unwrap_or_else(|| self.use_skin7());
        if self.player_tabs(c, m, left, right) {
            self.settings.skins.seven = Some(seven);
            return;
        }
        let switch = Rect::new(right - 156., 64., 156., 24.);
        if small_button(
            c,
            switch,
            if seven {
                "0.7  ⇄  0.6   F4"
            } else {
                "0.6  ⇄  0.7   F4"
            },
            m,
        ) && self.keys.clicked()
            || self.keys.pressed(KeyCode::F4)
        {
            self.settings.skins = SkinList {
                seven: Some(!seven),
                ..Default::default()
            };
            self.selected = false;
            return;
        }
        if self.keys.pressed(KeyCode::F6) {
            self.settings.skins.personal = None;
            self.skin_picker = Some(skin::Picker::for_version(seven));
            return;
        }
        if seven {
            self.tee7_page(r, m, left, right);
            return;
        }
        let tr = language(self.locale);
        let click = self.keys.clicked();
        // DDNet moves the eyes below the other controls at 750 UI units.
        let width = right - left;
        let narrow = width < 900.;
        let (checks, prefix, eyes, columns) = if narrow {
            (
                left + width * 0.45,
                left + width * 0.8,
                vec2(right - 318., 214.),
                6,
            )
        } else {
            let main = width - 156.;
            (
                left + main * 0.4,
                left + main * 0.75,
                vec2(right - 156., 100.),
                3,
            )
        };
        let end = checks - 24.;
        let items = rows(self, 3, 0);
        let (skin, colors) = if self.edit_dummy {
            (self.config.dummy_skin.clone(), self.config.dummy_colors)
        } else {
            (self.config.skin.clone(), self.config.colors)
        };
        let eye = i32::from(self.config.join.eyes[usize::from(self.edit_dummy)]);
        c.outlined(tr("Your skin:", "Ваш скин:"), left + 3., 119., 16, WHITE);
        let p = vec2(left + 39., 157.);
        let mut direction = m - p;
        let touched = direction.length() < 24.;
        if touched {
            direction.y = direction.y.max(0.6);
        }
        r.tee(
            (&skin, colors.packed(), 1.),
            p,
            TEE_SCALE,
            direction.to_angle(),
            Default::default(),
            if touched { 2 } else { eye },
        );
        let shuffle = Rect::new(end - 36., 184., 36., 24.);
        if tee_button(c, shuffle, DICE[self.settings.skins.die], 17, m) && click {
            let seed = *uuid::Uuid::new_v4().as_bytes();
            self.settings.skins.die = usize::from(seed[0]) % DICE.len();
            self.settings.error = self
                .random_skin(seed)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        let custom = Rect::new(left, 184., end - left - 40., 24.);
        check(
            c,
            custom,
            items[0].label,
            colors.enabled,
            custom.contains(m),
        );
        if custom.contains(m) && click {
            self.set_row(items[0].key, i32::from(!colors.enabled));
        }
        for (i, (key, label)) in [
            ("cl_download_skins", tr("Download skins", "Загружать скины")),
            (
                "cl_download_community_skins",
                tr("Download community skins", "Скины сообщества"),
            ),
            (
                "cl_vanilla_skins_only",
                tr("Vanilla skins only", "Стандартные скины"),
            ),
            (
                "cl_fat_skins",
                tr("Fat skins (DDFat)", "Широкие скины (DDFat)"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let row = items.iter().find(|row| row.key == key).unwrap();
            self.appearance_row(
                c,
                m,
                row,
                Rect::new(checks, 100. + 24. * i as f32, prefix - checks - 5., 24.),
                label,
            );
        }
        let pw = if narrow { right } else { eyes.x - 24. } - prefix;
        c.outlined(
            tr("Skin prefix", "Префикс скина"),
            prefix + 2.,
            119.,
            16,
            WHITE,
        );
        for (i, name) in ["kitty", "santa"].into_iter().enumerate() {
            if tee_button(
                c,
                Rect::new(prefix, 154. + 24. * i as f32, pw, 19.),
                name,
                13,
                m,
            ) && click
            {
                self.apply_skin_field(1, name);
            }
        }
        for i in 0..6 {
            let b = Rect::new(
                eyes.x + 54. * (i % columns) as f32,
                eyes.y + 54. * (i / columns) as f32,
                48.,
                48.,
            );
            c.rounded(
                b,
                6.,
                WHITE.with_alpha(if b.contains(m) || eye == i { 0.5 } else { 0.25 }),
            );
            if b.contains(m) && click {
                self.set_row(items[3].key, i);
            }
            r.tee(
                (&skin, colors.packed(), 1.),
                vec2(b.x + 24., b.y + 26.),
                48. / 64.,
                0.,
                Default::default(),
                i,
            );
        }
        let mut top = if narrow { 274. } else { 220. };
        if colors.enabled {
            let w = (right - left - 24.) / 2.;
            for (i, value) in [colors.body, colors.feet].into_iter().enumerate() {
                let area = Rect::new(left + i as f32 * (w + 24.), top - 6., w, 114.);
                self.tee_color(c, m, area, &items[i + 1], value);
            }
            top += 114.;
        }
        if tee_button(
            c,
            Rect::new(left + 276., 660., 180., 24.),
            tr("Skin Database", "База скинов"),
            15,
            m,
        ) && click
        {
            self.settings.error = files::open("https://ddnet.org/skins/")
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        if tee_button(
            c,
            Rect::new(right - 210., 660., 168., 24.),
            tr("Skins directory", "Папка скинов"),
            15,
            m,
        ) && click
        {
            self.settings.error = self
                .open_file(3)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        if tee_button(c, Rect::new(right - 30., 660., 30., 24.), "\u{f01e}", 13, m) && click
            || self.keys.pressed(KeyCode::F5)
            || self.keys.ctrl_pressed(KeyCode::KeyR)
        {
            self.reload_skins = true;
        }
        c.outlined("\u{f002}", left, 677., 13, WHITE);
        let fields = [
            Rect::new(left + 84., 142., end - left - 84., 24.),
            Rect::new(prefix, 124., pw, 24.),
            Rect::new(left + 22., 660., 242., 24.),
        ];
        let target = fields.iter().position(|b| b.contains(m));
        let focus = if self.keys.ctrl_pressed(KeyCode::KeyF) {
            Some(2)
        } else if click {
            target
        } else {
            self.settings.skins.editing
        };
        if focus != self.settings.skins.editing || self.keys.enter() {
            if let Some(i @ 0..=1) = self.settings.skins.editing {
                let value = self.settings.skins.draft.clone();
                self.apply_skin_field(i, &value);
            }
            self.settings.skins.editing = if self.keys.enter() { None } else { focus };
            self.selected = focus.is_some();
            self.settings.skins.draft = match focus {
                Some(0) => skin.clone(),
                Some(1) => self.skin_settings.prefix.clone(),
                _ => self.skin_filter.clone(),
            };
            self.settings.skins.cursor = self.settings.skins.draft.len();
        }
        for (i, b) in fields.into_iter().enumerate() {
            let clear = Rect::new(b.x + b.w - 24., b.y, 24., 24.);
            let active = self.settings.skins.editing == Some(i);
            if active {
                if click && clear.contains(m) {
                    self.settings.skins.draft.clear();
                    self.settings.skins.cursor = 0;
                    self.selected = false;
                }
                self.keys.edit_at(
                    &mut self.settings.skins.draft,
                    &mut self.settings.skins.cursor,
                    [23, 11, 24][i],
                    &mut self.selected,
                );
                if i == 2 && self.skin_filter != self.settings.skins.draft {
                    self.skin_filter.clone_from(&self.settings.skins.draft);
                    self.settings.skins.scroll = 0.;
                }
            }
            let line = if active {
                &self.settings.skins.draft
            } else {
                match i {
                    0 => &skin,
                    1 => &self.skin_settings.prefix,
                    _ => &self.skin_filter,
                }
            };
            skin_input(
                c,
                b,
                m,
                line,
                active.then_some(self.settings.skins.cursor),
                self.selected,
            );
            if i == 2 && !active && line.is_empty() {
                c.outlined(
                    tr("Search", "Поиск"),
                    b.x + 4.,
                    b.y + 18.,
                    16,
                    WHITE.with_alpha(0.7),
                );
            }
        }
        self.skin_grid(
            r,
            m,
            Rect::new(left, top, right - left, 654. - top),
            &skin,
            colors.packed(),
            eye,
        );
    }

    fn tee_color(&mut self, c: &Canvas, m: Vec2, area: Rect, row: &Row, value: i32) {
        c.outlined(row.label, area.x, area.y + 18., 16, WHITE);
        let tr = language(self.locale);
        for (j, label) in [tr("Hue", "Тон"), tr("Sat.", "Насыщ."), tr("Lht.", "Ярк.")]
            .into_iter()
            .enumerate()
        {
            let shift = 16 - 8 * j;
            let n = (value >> shift) & 255;
            let y = area.y + 30. + j as f32 * 30.;
            let bar = Rect::new(area.x + 108., y, area.w - 108., 20.);
            c.outlined(&format!("{label}: {n}"), area.x, y + 16., 15, WHITE);
            let pack = |v| value & !(255 << shift) | v << shift;
            for step in 0..64 {
                c.draw_rectangle(
                    bar.x + step as f32 * bar.w / 64.,
                    y,
                    bar.w / 64. + 0.5,
                    20.,
                    skin::tint(pack(step * 255 / 63)),
                );
            }
            let x = bar.x + n as f32 * bar.w / 255.;
            c.draw_rectangle(x - 2., y, 4., 20., BLACK);
            c.draw_rectangle(x - 1., y, 2., 20., WHITE);
            if bar.contains(m) && self.keys.clicked() {
                self.settings.drag = Some((row.key, j));
            }
            if self.settings.drag == Some((row.key, j)) {
                let next = (((m.x - bar.x) / bar.w).clamp(0., 1.) * 255.).round() as i32;
                if next != n {
                    self.set_row(row.key, pack(next));
                }
            }
        }
    }

    fn tee7_page(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        let c = &r.canvas;
        let tr = language(self.locale);
        let click = self.keys.clicked();
        let dummy = self.edit_dummy;
        let cfg = &self.config;
        let (native, legacy, colors) = if dummy {
            (&cfg.dummy_skin7, &cfg.dummy_skin, cfg.dummy_colors)
        } else {
            (&cfg.skin7, &cfg.skin, cfg.colors)
        };
        let automatic = native.is_none();
        let style = native
            .clone()
            .unwrap_or_else(|| Skin7::from_legacy(legacy, colors));
        let eye = i32::from(cfg.join.eyes[usize::from(dummy)]);
        let pos = vec2(left + 46., 156.);
        r.preview7(&style, pos, 1.5, (m - pos).to_angle(), eye);
        let x = left + 102.;
        let preset = style.preset_name();
        let label = preset
            .or_else(|| {
                self.settings
                    .skins
                    .personal
                    .get_or_insert_with(crate::wardrobe::list)
                    .iter()
                    .find(|(_, s)| s == &style)
                    .map(|(n, _)| n.as_str())
            })
            .unwrap_or(tr("Custom", "Свой набор"));
        c.outlined(&fit(c, label, right - x - 180., 21), x, 128., 21, WHITE);
        let link = Rect::new(x, 141., right - x - 180., 24.);
        check(
            c,
            link,
            tr("Use 0.6 skin", "Использовать скин 0.6"),
            automatic,
            link.contains(m),
        );
        if link.contains(m) && click {
            self.settings.error = self
                .apply_skin7(dummy, automatic.then_some(style.clone()))
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        if small_button(
            c,
            Rect::new(x, 179., 206., 26.),
            tr("Edit parts   F6", "Редактор частей   F6"),
            m,
        ) && click
        {
            self.settings.skins.personal = None;
            self.skin_picker = Some(skin::Picker::for_version(true));
            return;
        }
        for i in 0..6 {
            let b = Rect::new(
                right - 156. + 54. * (i % 3) as f32,
                100. + 54. * (i / 3) as f32,
                48.,
                48.,
            );
            c.rounded(
                b,
                6.,
                WHITE.with_alpha(if b.contains(m) || eye == i { 0.5 } else { 0.25 }),
            );
            if b.contains(m) && click {
                self.set_row(
                    if dummy {
                        "dummy_default_eyes"
                    } else {
                        "player_default_eyes"
                    },
                    i,
                );
            }
            r.preview7(&style, vec2(b.x + 24., b.y + 27.), 0.82, 0., i);
        }
        if small_button(
            c,
            Rect::new(right - 210., 660., 168., 24.),
            tr("Skins directory", "Папка скинов"),
            m,
        ) && click
        {
            self.settings.error = crate::wardrobe::directory()
                .and_then(files::directory)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        let list = &mut self.settings.skins;
        if self.keys.pressed(KeyCode::F5)
            || small_button(c, Rect::new(right - 30., 660., 30., 24.), "\u{f01e}", m) && click
        {
            list.personal = None;
            self.reload_skins = true;
        }
        let search = Rect::new(left + 22., 660., 242., 24.);
        let clear = Rect::new(search.x + search.w - 24., search.y, 24., 24.);
        if click || self.keys.ctrl_pressed(KeyCode::KeyF) {
            list.editing = (search.contains(m) || !click).then_some(0);
            self.selected = list.editing.is_some();
            list.cursor = list.query.len();
        }
        if list.editing.is_some() {
            let old = list.query.clone();
            if click && clear.contains(m) {
                list.query.clear();
                list.cursor = 0;
                self.selected = false;
            }
            self.keys
                .edit_at(&mut list.query, &mut list.cursor, 32, &mut self.selected);
            if old != list.query {
                list.scroll = 0.;
            }
            if self.keys.enter() {
                list.editing = None;
            }
        }
        c.outlined("\u{f002}", left, 677., 13, WHITE);
        let hint = list.query.is_empty() && list.editing.is_none();
        skin_input(
            c,
            search,
            m,
            if hint {
                tr("Search", "Поиск")
            } else {
                &list.query
            },
            list.editing.map(|_| list.cursor),
            self.selected,
        );
        let query = list.query.to_lowercase();
        let local = list.personal.get_or_insert_with(crate::wardrobe::list);
        let mut presets: Vec<_> = Skin7::presets()
            .iter()
            .filter(|(n, _)| !n.starts_with("x_"))
            .map(|(n, s)| (*n, s))
            .chain(local.iter().map(|(n, s)| (n.as_str(), s)))
            .filter(|(n, _)| n.to_lowercase().contains(&query))
            .collect();
        presets.sort_unstable_by_key(|(name, _)| *name);
        let mut area = Rect::new(left, 220., right - left, 434.);
        let offset = grid_scroll(
            c,
            &self.keys,
            m,
            &mut area,
            presets.len(),
            &mut list.scroll,
            &mut list.grab,
        );
        let w = area.w / 4.;
        let mut pick = None;
        if presets.is_empty() {
            center(
                c,
                tr("No matching skins", "Ничего не найдено"),
                left + area.w / 2.,
                420.,
                18,
                MUTED,
            );
        }
        c.menu_clip(Some(area));
        for (i, (name, skin)) in presets.into_iter().enumerate() {
            let y = area.y + (i / 4) as f32 * 60. - offset;
            if y + 60. <= area.y || y >= area.y + area.h {
                continue;
            }
            let x = area.x + (i % 4) as f32 * w;
            let b = Rect::new(x, y, w, 60.);
            let hot = area.contains(m) && b.contains(m);
            let active = preset.map_or(*skin == style, |n| n == name);
            if hot || active {
                c.rounded(b, 6., WHITE.with_alpha(if active { 0.5 } else { 0.2 }));
            }
            let p = vec2(x + 36., y + 31.);
            r.preview7(
                skin,
                p,
                0.99,
                if hot { (m - p).to_angle() } else { 0. },
                eye,
            );
            c.outlined(&fit(c, name, w - 76., 14), x + 72., y + 35., 14, WHITE);
            if hot && click {
                pick = Some(skin.clone());
            }
        }
        c.menu_clip(None);
        if let Some(skin) = pick {
            self.settings.error = self
                .apply_skin7(dummy, Some(skin))
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
    }
    fn skin_grid(
        &mut self,
        r: &Renderer,
        m: Vec2,
        mut area: Rect,
        skin: &str,
        colors: Option<[i32; 2]>,
        eye: i32,
    ) {
        let c = &r.canvas;
        let query = self.skin_filter.to_lowercase();
        c.rounded(area, 6., BLACK.with_alpha(0.15));
        let mut names: Vec<_> = self
            .skin_names
            .iter()
            .filter(|s| self.skin_settings.allows(s) && s.to_lowercase().contains(&query))
            .collect();
        names.sort_unstable_by_key(|s| (!self.favorite_skins.contains(*s), *s));
        let list = &mut self.settings.skins;
        grid_scroll(
            c,
            &self.keys,
            m,
            &mut area,
            names.len(),
            &mut list.scroll,
            &mut list.grab,
        );
        if names.is_empty() {
            let tr = language(self.locale);
            let x = area.x + area.w / 2.;
            let y = area.y + area.h / 2.;
            center(
                c,
                tr(
                    "No skins match your filter criteria",
                    "Нет скинов, подходящих под фильтр",
                ),
                x,
                y - 9.,
                19,
                WHITE,
            );
            if !query.is_empty()
                && small_button(
                    c,
                    Rect::new(x - 120., y + 4., 240., 22.),
                    tr("Reset filter", "Сбросить фильтр"),
                    m,
                )
                && self.keys.clicked()
            {
                self.skin_filter.clear();
            }
            return;
        }
        let w = area.w / 4.;
        let mut pick = None;
        c.menu_clip(Some(area));
        for (i, name) in names.into_iter().enumerate() {
            let y = area.y + (i / 4) as f32 * 60. - list.scroll;
            if y + 60. <= area.y || y >= area.y + area.h {
                continue;
            }
            let x = area.x + (i % 4) as f32 * w;
            let b = Rect::new(x, y, w, 60.);
            let hot = area.contains(m) && b.contains(m);
            if hot || name == skin {
                c.rounded(
                    b,
                    6.,
                    WHITE.with_alpha(if name == skin { 0.5 } else { 0.2 }),
                );
            }
            r.catalog_tee(name, colors, vec2(x + 36., y + 33.), TEE_SCALE, 0., eye);
            c.outlined(&fit(c, name, w - 78., 14), x + 74., y + 36., 14, WHITE);
            let favorite = self.favorite_skins.contains(name);
            if hot || favorite {
                let star = Rect::new(x + w - 24., y, 24., 24.);
                ui::Icon::Star.draw(
                    c,
                    vec2(star.x + 12., y + 12.),
                    14,
                    if favorite {
                        Color::from_hex(0xffcc44)
                    } else {
                        WHITE
                    },
                );
                if hot && self.keys.clicked() {
                    if star.contains(m) {
                        if favorite {
                            self.favorite_skins.remove(name);
                        } else {
                            self.favorite_skins.insert(name.clone());
                        }
                    } else {
                        pick = Some(name.clone());
                    }
                }
            }
        }
        c.menu_clip(None);
        if let Some(name) = pick {
            self.apply_skin_field(0, &name);
        }
    }
}

fn skin_input(c: &Canvas, b: Rect, m: Vec2, line: &str, cursor: Option<usize>, selected: bool) {
    let clear = Rect::new(b.x + b.w - 24., b.y, 24., 24.);
    c.rounded(
        b,
        4.,
        WHITE.with_alpha(if cursor.is_some() {
            0.65
        } else if b.contains(m) {
            0.58
        } else {
            0.5
        }),
    );
    let x = b.x + 4.;
    if let Some(cursor) = cursor {
        let (shown, offset) = c.visible_input(line, cursor, 16, b.w - 32.);
        if selected && !line.is_empty() {
            c.draw_rectangle(x, b.y + 2., c.width(shown, 16), 20., BLUE);
        } else {
            c.draw_rectangle(x + offset, b.y + 3., 1., 18., WHITE);
        }
        c.outlined(shown, x, b.y + 17., 16, WHITE);
    } else {
        c.outlined(&fit(c, line, b.w - 32., 16), x, b.y + 17., 16, WHITE);
    }
    c.rounded(
        clear,
        4.,
        BLACK.with_alpha(if clear.contains(m) { 0.38 } else { 0.25 }),
    );
    c.outlined("×", clear.x + 5., clear.y + 17., 16, WHITE);
}

fn grid_scroll(
    c: &Canvas,
    k: &Keys,
    m: Vec2,
    area: &mut Rect,
    count: usize,
    scroll: &mut f32,
    grab: &mut Option<f32>,
) -> f32 {
    let total = count.div_ceil(4) as f32 * 60.;
    let max = (total - area.h).max(0.);
    *scroll = (*scroll - k.wheel * 120.).clamp(0., max);
    if !k.left_down() || max == 0. {
        *grab = None;
    }
    if max > 0. {
        let rail = Rect::new(area.x + area.w - 18., area.y + 6., 12., area.h - 12.);
        area.w -= 24.;
        let h = (rail.h * area.h / total).max(18.);
        let y = rail.y + (rail.h - h) * *scroll / max;
        if k.clicked() && rail.contains(m) {
            *grab = Some(if (y..=y + h).contains(&m.y) {
                m.y - y
            } else {
                h / 2.
            });
        }
        if let Some(d) = *grab {
            *scroll = max * ((m.y - rail.y - d) / (rail.h - h)).clamp(0., 1.);
        }
        let y = rail.y + (rail.h - h) * *scroll / max;
        c.rounded(rail, 6., WHITE.with_alpha(0.25));
        c.rounded(Rect::new(rail.x, y, rail.w, h), 6., WHITE.with_alpha(0.7));
    }
    *scroll
}
