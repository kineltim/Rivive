//! The 0.7 Tee tab edits the selected profile directly. Only the name dialog
//! holds a copy, so a later profile change cannot affect a pending file action.
use super::*;
use crate::wardrobe;
use skin::seven::{choices, current};
use ui::dialog;

#[derive(Default)]
pub(super) struct Editor {
    custom: bool,
    part: usize,
    personal: Option<Vec<(String, Skin7)>>,
    chosen: Option<String>,
    dialog: Option<FileDialog>,
    selected_at: Option<Instant>,
}

struct FileDialog {
    skin: Skin7,
    name: String,
    delete: bool,
    selected: bool,
    error: String,
}

impl Editor {
    pub(super) fn mode(&self) -> (bool, usize) {
        (self.custom, self.part)
    }

    pub(super) fn set_mode(&mut self, mode: (bool, usize)) {
        (self.custom, self.part) = mode;
    }

    pub(super) fn reset_list(&mut self) {
        self.personal = None;
    }

    fn local_name(&mut self, skin: &Skin7) -> Option<&str> {
        let local = self.personal.get_or_insert_with(wardrobe::list);
        let selected = self.chosen.as_deref();
        local
            .iter()
            .find(|(name, s)| Some(name.as_str()) == selected && s == skin)
            .or_else(|| local.iter().find(|(_, s)| s == skin))
            .map(|(name, _)| name.as_str())
    }
}

fn random_parts(app: &App, seed: [u8; 16]) -> Skin7 {
    let mut skin = current(&app.config, app.edit_dummy);
    for i in 0..6 {
        let count = choices(app, i).count();
        if count > 0 {
            skin.parts[i] = choices(app, i)
                .nth(seed[i] as usize % count)
                .unwrap()
                .to_owned();
        }
        skin.custom[i] = true;
        skin.colors[i] = i32::from_be_bytes([
            if i == 1 { seed[15] } else { 0 },
            seed[i + 6],
            seed[i + 7],
            seed[i + 8],
        ]);
    }
    skin
}

fn packed_tint(value: i32, alpha: bool) -> Color {
    let byte = |shift: usize| ((value >> shift) & 255) as f32 / 255.;
    skin::hsl(byte(16), byte(8), (61. + 194. * byte(0)) / 255.).with_alpha(if alpha {
        byte(24)
    } else {
        1.
    })
}

impl App {
    pub(in crate::desktop::settings) fn skin_dialog(&mut self, c: &Canvas, m: Vec2) -> bool {
        let list = &mut self.settings.skins;
        let Some(file) = &mut list.native.dialog else {
            return false;
        };
        let tr = language(self.locale);
        let k = &self.keys;
        let title = if file.delete {
            tr("Delete skin", "Удалить скин")
        } else {
            tr("Save skin", "Сохранить скин")
        };
        dialog::frame(c, title, BLACK.with_alpha(0.65));
        if file.delete {
            let question = tr(
                "Are you sure that you want to delete '%s'?",
                "Удалить скин '%s'?",
            )
            .replace("%s", &file.name);
            dialog::line(c, &question, 354., 19, WHITE);
        } else {
            let field = Rect::new(319., 335., 386., 30.);
            if k.clicked() && field.contains(m) {
                file.selected = true;
            }
            k.edit(&mut file.name, 48, &mut file.selected);
            c.rounded(field, 4., WHITE.with_alpha(0.45));
            if !k.draw_ime_tail(
                c,
                &file.name,
                file.selected,
                (field.x + 8., field.y + 22., field.w - 20.),
                19,
            ) {
                let (shown, _) = c.visible_input(&file.name, file.name.len(), 19, field.w - 20.);
                let x = field.x + 8.;
                let width = c.width(shown, 19);
                if file.selected {
                    c.draw_rectangle(x, field.y + 2., width, 26., BLUE);
                } else {
                    c.draw_rectangle(x + width, field.y + 3., 1., 24., WHITE);
                }
                c.outlined(shown, x, field.y + 22., 19, WHITE);
            }
        }
        dialog::line(c, &file.error, 407., 16, PINK);
        let cancel = dialog::action(
            c,
            dialog::LEFT,
            m,
            if file.delete {
                tr("No", "Нет")
            } else {
                tr("Cancel", "Отмена")
            },
        );
        let accept = dialog::action(
            c,
            dialog::RIGHT,
            m,
            if file.delete {
                tr("Yes", "Да")
            } else {
                tr("Save", "Сохранить")
            },
        );
        if k.pressed(KeyCode::Escape)
            || cancel && k.clicked()
            || file.delete && k.pressed(KeyCode::KeyN)
        {
            list.native.dialog = None;
        } else if k.enter() || accept && k.clicked() || file.delete && k.pressed(KeyCode::KeyY) {
            let action = if file.delete {
                wardrobe::remove
            } else {
                wardrobe::save
            };
            if let Err(err) = action(&file.name, &file.skin) {
                file.error = match err.to_string().as_str() {
                    "Invalid skin name" => tr("Invalid name", "Недопустимое имя"),
                    "Reserved skin name" => tr("Reserved name", "Это имя зарезервировано"),
                    _ if file.delete => tr("Unable to delete skin", "Не удалось удалить скин"),
                    _ => tr("Unable to save skin", "Не удалось сохранить скин"),
                }
                .into();
                file.selected = !file.delete;
            } else {
                list.native.chosen = (!file.delete).then(|| file.name.clone());
                list.native.personal = None;
                list.native.dialog = None;
                list.native.custom = false;
                list.scroll = Scroll::default();
                list.editing = None;
                self.skin_filter.clear();
            }
        }
        true
    }

    pub(super) fn tee7_page(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        let c = &r.canvas;
        let tr = language(self.locale);
        let dummy = self.edit_dummy;
        let automatic = if dummy {
            self.config.dummy_skin7.is_none()
        } else {
            self.config.skin7.is_none()
        };
        let mut style = current(&self.config, dummy);
        let original = style.clone();
        let k = &self.keys;
        let click = k.clicked();
        let list = &mut self.settings.skins;
        let half = (right - left - 24.) / 2.;
        let panel = Rect::new(right - half, 64., half, 60.);
        c.rounded(panel, 6., BLACK.with_alpha(0.25));
        let label = tr("Your skin:", "Ваш скин:");
        c.outlined(
            &fit(c, label, half - 235., 16),
            panel.x + 12.,
            100.,
            16,
            WHITE,
        );
        let pos = vec2(right - 186., 96.);
        let mut direction = m - pos;
        let happy = direction.length() < 24.;
        if happy {
            direction.y = direction.y.max(0.6);
        }
        r.preview7(
            &style,
            pos,
            TEE_SCALE,
            direction.to_angle(),
            if happy { 2 } else { 0 },
        );
        for team in 0..2 {
            r.team_preview7(
                &style,
                vec2(right - 114. + team as f32 * 72., 96.),
                TEE_SCALE,
                team,
            );
        }
        for (i, label) in [tr("Basic", "Основной"), tr("Custom", "Свой")]
            .into_iter()
            .enumerate()
        {
            let tab = Rect::new(left + half * 0.5 * i as f32, 100., half * 0.5, 24.);
            let hot = tab.contains(m);
            let active = list.native.custom == (i == 1);
            c.rounded_corners(
                tab,
                5.,
                if hot {
                    WHITE.with_alpha(0.2)
                } else {
                    BLACK.with_alpha(if active { 0.5 } else { 0.25 })
                },
                [i == 0, i == 1, i == 0, i == 1],
            );
            center(c, label, tab.x + tab.w / 2., tab.y + 18., 16, WHITE);
            if click && hot && !active {
                list.native.custom = i == 1;
                list.scroll = Scroll::default();
                list.editing = None;
            }
        }
        let search = Rect::new(left + 22., 660., 242., 24.);
        if click || k.ctrl_pressed(KeyCode::KeyF) {
            list.editing = (search.contains(m) || !click).then_some(0);
            self.selected = list.editing.is_some();
            list.cursor = self.skin_filter.len();
        }
        if list.editing.is_some() {
            let old = self.skin_filter.clone();
            if click && m.x >= search.x + search.w - 24. {
                self.skin_filter.clear();
                list.cursor = 0;
                self.selected = false;
            }
            k.edit_at(
                &mut self.skin_filter,
                &mut list.cursor,
                24,
                &mut self.selected,
            );
            if self.skin_filter != old {
                list.scroll = Scroll::default();
            }
            if k.enter() {
                list.editing = None;
            }
        }
        c.outlined("\u{f002}", left, 677., 13, WHITE);
        let hint = self.skin_filter.is_empty() && list.editing.is_none();
        skin_input(
            c,
            k,
            search,
            m,
            if hint {
                tr("Search", "Поиск")
            } else {
                &self.skin_filter
            },
            list.editing.map(|_| list.cursor),
            self.selected,
        );

        if k.pressed(KeyCode::F5)
            || k.ctrl_pressed(KeyCode::KeyR)
            || small_button(c, Rect::new(right - 30., 660., 30., 24.), "\u{f01e}", m) && click
        {
            list.native.reset_list();
            self.reload_skins = true;
        }
        if small_button(
            c,
            Rect::new(right - 210., 660., 168., 24.),
            tr("Skins directory", "Папка скинов"),
            m,
        ) && click
        {
            self.settings.error = wardrobe::directory()
                .and_then(files::directory)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        let action = Rect::new(left + 276., 660., 144., 24.);
        let local_name = list.native.local_name(&style).map(str::to_owned);
        let custom = list.native.custom;
        let save = custom
            && (small_button(c, action, tr("Save", "Сохранить"), m) && click
                || k.ctrl_pressed(KeyCode::KeyS));
        let delete = !custom
            && local_name.is_some()
            && (small_button(c, action, tr("Delete", "Удалить"), m) && click
                || list.editing.is_none() && k.pressed(KeyCode::Delete));
        if save || delete {
            let name = local_name.unwrap_or_else(|| {
                style
                    .preset_name()
                    .map_or_else(String::new, |s| format!("copy_{s}"))
            });
            list.native.dialog = Some(FileDialog {
                name,
                skin: style,
                delete,
                selected: !delete,
                error: String::new(),
            });
            return;
        }
        let link = Rect::new(left + 432., 660., (right - left - 724.).min(170.), 24.);
        check(
            c,
            link,
            tr("Use 0.6 skin", "Скин 0.6"),
            automatic,
            link.contains(m),
        );
        let toggle = click && link.contains(m);
        let area = Rect::new(left, 136., right - left, 518.);
        let picked = if custom {
            self.tee7_parts(r, m, area, &mut style);
            false
        } else {
            self.tee7_presets(r, m, area, &mut style)
        };
        if toggle || picked || style != original {
            let next = (!toggle || automatic).then_some(style);
            self.settings.error = self
                .apply_skin7(dummy, next)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
    }

    fn tee7_presets(&mut self, r: &Renderer, m: Vec2, mut area: Rect, style: &mut Skin7) -> bool {
        let c = &r.canvas;
        let list = &mut self.settings.skins;
        let query = self.skin_filter.to_lowercase();
        let selected = list
            .native
            .local_name(style)
            .map(str::to_owned)
            .or_else(|| style.preset_name().map(str::to_owned));
        let local = list.native.personal.get_or_insert_with(wardrobe::list);
        let mut presets: Vec<_> = Skin7::presets()
            .iter()
            .filter(|(n, _)| !n.starts_with("x_"))
            .map(|(n, s)| (*n, s))
            .chain(local.iter().map(|(n, s)| (n.as_str(), s)))
            .filter(|(n, _)| n.to_lowercase().contains(&query))
            .collect();
        presets.sort_unstable_by_key(|(name, _)| *name);
        c.rounded(area, 6., BLACK.with_alpha(0.15));
        let offset = list.scroll.update(
            c,
            &self.keys,
            m,
            &mut area,
            presets.len().div_ceil(4) as f32 * 60.,
            120.,
        );
        let w = area.w / 4.;
        let mut picked = false;
        c.menu_clip(Some(area));
        for (i, (name, skin)) in presets.into_iter().enumerate() {
            let y = area.y + (i / 4) as f32 * 60. - offset;
            if y + 60. <= area.y || y >= area.y + area.h {
                continue;
            }
            let x = area.x + (i % 4) as f32 * w;
            let rect = Rect::new(x, y, w, 60.);
            let hot = area.contains(m) && rect.contains(m);
            let active = selected.as_deref() == Some(name);
            if hot || active {
                c.rounded(rect, 6., WHITE.with_alpha(if active { 0.5 } else { 0.2 }));
            }
            let happy = active
                && list
                    .native
                    .selected_at
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(750));
            r.preview7(
                skin,
                vec2(x + 36., y + 31.),
                TEE_SCALE,
                0.,
                if happy { 2 } else { 0 },
            );
            c.outlined(&fit(c, name, w - 76., 14), x + 72., y + 35., 14, WHITE);
            if hot && self.keys.clicked() {
                style.clone_from(skin);
                list.native.chosen = Some(name.to_owned());
                list.native.selected_at = Some(Instant::now());
                picked = true;
            }
        }
        c.menu_clip(None);
        picked
    }

    fn tee7_parts(&mut self, r: &Renderer, m: Vec2, area: Rect, style: &mut Skin7) {
        let c = &r.canvas;
        let tr = language(self.locale);
        let part_label = self.locale.in_context("skins");
        let k = &self.keys;
        let w = area.w / 6.;
        for (i, label) in [
            part_label("Body", "Тело"),
            part_label("Marking", "Рисунок"),
            part_label("Decoration", "Украшение"),
            part_label("Hands", "Руки"),
            part_label("Feet", "Ноги"),
            part_label("Eyes", "Глаза"),
        ]
        .into_iter()
        .enumerate()
        {
            let tab = Rect::new(area.x + w * i as f32, area.y, w, 24.);
            let hot = tab.contains(m);
            let list = &mut self.settings.skins;
            if hot && k.clicked() {
                list.native.part = i;
                list.scroll = Scroll::default();
            }
            c.rounded_corners(
                tab,
                5.,
                BLACK.with_alpha(if i == list.native.part {
                    0.5
                } else if hot {
                    0.4
                } else {
                    0.25
                }),
                [i == 0, i == 5, false, false],
            );
            center(
                c,
                &fit(c, label, w - 6., 15),
                tab.x + w / 2.,
                tab.y + 17.,
                15,
                WHITE,
            );
        }
        let part = self.settings.skins.native.part;
        let mut grid = Rect::new(area.x, area.y + 24., (area.w - 12.) / 2., area.h - 24.);
        c.rounded_corners(
            Rect::new(grid.x, grid.y, area.w, grid.h),
            6.,
            BLACK.with_alpha(0.25),
            [false, false, true, true],
        );
        let x = grid.x + grid.w + 18.;
        let y = grid.y + 6.;
        let custom = Rect::new(x, y, grid.w - 72., 24.);
        check(
            c,
            custom,
            tr("Custom colors", "Свои цвета"),
            style.custom[part],
            custom.contains(m),
        );
        if custom.contains(m) && k.clicked() {
            style.custom[part] ^= true;
        }
        if tee_button(
            c,
            Rect::new(area.x + area.w - 42., y, 36., 24.),
            DICE[self.settings.skins.die],
            17,
            m,
        ) && k.clicked()
        {
            let seed = *uuid::Uuid::new_v4().as_bytes();
            self.settings.skins.die = usize::from(seed[0]) % DICE.len();
            *style = random_parts(self, seed);
        }
        if style.custom[part] {
            let bounds = Rect::new(x, y + 30., grid.w - 12., 114.);
            self.tee7_color(c, m, bounds, &mut style.colors[part], part == 1);
        }
        let query = self.skin_filter.to_lowercase();
        let mut parts: Vec<_> = choices(self, part)
            .filter(|name| name.to_lowercase().contains(&query))
            .map(str::to_owned)
            .collect();
        parts.sort_unstable();
        parts.dedup();
        let offset = self.settings.skins.scroll.update(
            c,
            &self.keys,
            m,
            &mut grid,
            parts.len().div_ceil(4) as f32 * 86.4,
            86.4,
        );
        let width = grid.w / 4.;
        let mut preview = style.clone();
        c.menu_clip(Some(grid));
        for (i, name) in parts.iter().enumerate() {
            let y = grid.y + (i / 4) as f32 * 86.4 - offset;
            if y + 86.4 <= grid.y || y >= grid.y + grid.h {
                continue;
            }
            let x = grid.x + (i % 4) as f32 * width;
            let rect = Rect::new(x, y, width, 86.4);
            let hot = grid.contains(m) && rect.contains(m);
            let active = name == &style.parts[part];
            if hot || active {
                c.rounded(rect, 5., WHITE.with_alpha(if active { 0.5 } else { 0.2 }));
            }
            preview.parts[part].clone_from(name);
            r.preview7(&preview, vec2(x + width / 2., y + 36.), TEE_SCALE, 0., 0);
            center(
                c,
                &fit(c, name, width - 8., 13),
                x + width / 2.,
                y + 77.,
                13,
                WHITE,
            );
            if hot && self.keys.clicked() {
                style.parts[part].clone_from(name);
            }
        }
        c.menu_clip(None);
    }

    fn tee7_color(&mut self, c: &Canvas, mouse: Vec2, area: Rect, color: &mut i32, alpha: bool) {
        let tr = language(self.locale);
        let labels = [
            tr("Hue", "Тон"),
            tr("Sat.", "Насыщ."),
            tr("Lht.", "Ярк."),
            tr("Alpha", "Альфа"),
        ];
        for (row, shift) in [16, 8, 0, 24]
            .into_iter()
            .enumerate()
            .take(if alpha { 4 } else { 3 })
        {
            let y = area.y + row as f32 * 30.;
            let bar = Rect::new(area.x + 108., y, area.w - 108., 21.);
            let drag = Some(("skin7", row));
            if bar.contains(mouse) && self.keys.clicked() {
                self.settings.drag = drag;
            }
            if self.settings.drag == drag {
                let n = (((mouse.x - bar.x) / bar.w).clamp(0., 1.) * 255.).round() as i32;
                *color = *color & !(255 << shift) | n << shift;
            }
            let n = (*color >> shift) & 255;
            let label = format!("{}: {n}", labels[row]);
            c.outlined(&fit(c, &label, 104., 15), area.x, y + 16., 15, WHITE);
            for step in 0..64 {
                let sample = *color & !(255 << shift) | (step * 255 / 63) << shift;
                c.draw_rectangle(
                    bar.x + step as f32 * bar.w / 64.,
                    y,
                    bar.w / 64. + 0.5,
                    bar.h,
                    packed_tint(sample, row == 3),
                );
            }
            let x = bar.x + n as f32 * bar.w / 255.;
            c.draw_rectangle(x - 2., y, 4., bar.h, BLACK);
            c.draw_rectangle(x - 1., y, 2., bar.h, WHITE);
        }
    }
}
