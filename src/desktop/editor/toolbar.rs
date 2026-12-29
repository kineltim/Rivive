use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Command {
    Dialog(files::Mode),
    Open,
    Ingame,
    Save,
    Backup,
    Test,
    Close,
    Exit,
    Undo,
    Redo,
    Grid,
    Center,
    ZoomIn,
    ZoomOut,
    ResetZoom,
    Labels,
    Items,
    Align,
    Keys,
    AutoReload,
}

use Command::*;
type Item = (Command, &'static str, &'static str, &'static str);
// DDNet's File popup uses 12-unit rows, 2-unit gaps and 10-unit group breaks.
const FILE: &[(Command, &str, &str, f32)] = &[
    (Dialog(files::Mode::New), "New", "Создать", 0.),
    (Open, "Load", "Загрузить", 22.),
    (Ingame, "Load ingame map", "Загрузить карту из игры", 36.),
    (Backup, "Backup", "Резервная копия", 58.),
    (Save, "Save", "Сохранить", 80.),
    (Dialog(files::Mode::SaveAs), "Save as", "Сохранить как", 94.),
    (
        Dialog(files::Mode::Copy),
        "Save copy",
        "Сохранить копию",
        108.,
    ),
    (
        Dialog(files::Mode::Details),
        "Map details",
        "Сведения о карте",
        130.,
    ),
    (Test, "Test map locally", "Проверить локально", 144.),
    (Close, "Close map", "Закрыть карту", 166.),
    (Exit, "Exit", "Выйти", 188.),
];
const TOOLS: &[Item] = &[
    (Undo, "Undo", "Отменить", "Ctrl+Z"),
    (Redo, "Redo", "Повторить", "Ctrl+Y"),
    (Center, "Refocus", "В центр", ""),
    (ZoomIn, "Zoom in", "Приблизить", "+"),
    (ZoomOut, "Zoom out", "Отдалить", "-"),
    (ResetZoom, "Reset zoom", "Сброс масштаба", "*"),
];
const SETTINGS: &[Item] = &[
    (Grid, "Grid", "Сетка", ""),
    (Labels, "Entity labels", "Подписи объектов", ""),
    (Items, "Ingame entities", "Игровые объекты", ""),
    (Align, "Align quads", "Привязка квадов", ""),
    (Keys, "Show keys", "Показывать клавиши", ""),
    (
        AutoReload,
        "Reload local map on save (RCON)",
        "Перезагрузка при записи (RCON)",
        "",
    ),
];

pub(super) struct Toolbar {
    pub menu: Option<usize>,
    pub grid: bool,
    capture_left: bool,
    checker: Option<Texture>,
}

impl Default for Toolbar {
    fn default() -> Self {
        Self {
            menu: None,
            grid: true,
            capture_left: false,
            checker: None,
        }
    }
}

impl Toolbar {
    // Painting follows a held button, even after a popup disappears.
    pub fn captures_pointer(&mut self, clicked: bool, held: bool, y: f32) -> bool {
        if clicked {
            self.capture_left = y < TOP || self.menu.is_some();
        } else if !held {
            self.capture_left = false;
        }
        self.capture_left || self.menu.is_some()
    }

    pub fn background(&mut self, c: &Canvas, width: f32) {
        // A single repeating quad even on ultrawide displays.
        let tex = self.checker.get_or_insert_with(|| {
            let mut data = Vec::with_capacity(32 * 32 * 4);
            for y in 0..32 {
                for x in 0..32 {
                    let v = if (x < 16) == (y < 16) { 153 } else { 179 };
                    data.extend_from_slice(&[v, v, v, 255]);
                }
            }
            c.gpu.texture(32, 32, Some(&data), true)
        });
        c.sprite(
            tex,
            Rect::new(0., 0., width * 0.84, 720. * 0.84),
            vec2(width / 2., 360.),
            vec2(width, 720.),
            0.,
            false,
            WHITE,
        );
    }
}

impl Editor {
    pub(super) fn toolbar(
        &mut self,
        c: &Canvas,
        k: &super::Keys,
        m: Vec2,
        locale: crate::desktop::Locale,
        can_load_ingame: bool,
        opts: &mut settings::Options,
    ) -> Option<Command> {
        let tr = language(locale);
        let dimensions = (self.doc.map().width, self.doc.map().height);
        let red = Color::from_hex(0x800000);
        let mut picked = None;
        let mut hit = false;
        c.draw_rectangle(0., 0., self.width, 23., BLACK);
        let mut menu_x = 0.;
        let mut origins = [0.; 3];
        for (i, (en, ru)) in [
            ("File", "Файл"),
            ("Tools", "Инструменты"),
            ("Settings", "Настройки"),
        ]
        .into_iter()
        .enumerate()
        {
            let label = tr(en, ru);
            let w = (c.width(label, 14) + 22.).max(74.);
            let b = Rect::new(menu_x + 3., 2., w, 19.);
            origins[i] = b.x;
            let hot = b.contains(m);
            let active = self.toolbar.menu == Some(i);
            c.rounded(
                b,
                3.,
                if active {
                    red
                } else {
                    WHITE.with_alpha(if hot { 0.7 } else { 0.48 })
                },
            );
            c.outlined(label, b.x + 6., 17., 14, WHITE);
            if hot && k.clicked() {
                hit = true;
                self.toolbar.menu = (!active).then_some(i);
            }
            menu_x += w + 5.;
        }
        let tab = Rect::new(5., 29., LEFT - 10., 28.);
        c.rounded(tab, 4., red);
        let info = format!("{} × {}   ·   Ctrl+Tab", dimensions.0, dimensions.1);
        c.outlined(&fit(c, &info, tab.w - 12., 14), tab.x + 6., 48., 14, WHITE);
        let mut x = LEFT + 4.;
        for (cmd, label, w) in [
            (Open, tr("Open", "Открыть"), 83.),
            (Save, tr("Save", "Сохранить"), 95.),
            (Center, tr("Refocus", "В центр"), 85.),
            (Grid, tr("Grid", "Сетка"), 65.),
            (ZoomOut, "−", 29.),
            (ResetZoom, "100%", 58.),
            (ZoomIn, "+", 29.),
            (Undo, tr("Undo", "Отмена"), 71.),
            (Redo, tr("Redo", "Повтор"), 71.),
            (Test, tr("Playtest  F5", "Проверка  F5"), 123.),
            (Exit, "×", 24.),
        ] {
            let b = if cmd == Exit {
                Rect::new(self.width - 26., 2., 24., 19.)
            } else {
                Rect::new(x, 29., w, 28.)
            };
            let hot = b.contains(m) && self.toolbar.menu.is_none();
            let disabled = cmd == Undo && self.undo_kind.is_empty()
                || cmd == Redo && self.redo_kind.is_empty();
            c.rounded(
                b,
                4.,
                if cmd == Grid && self.toolbar.grid {
                    red
                } else {
                    WHITE.with_alpha(if disabled {
                        0.1
                    } else if hot {
                        0.7
                    } else {
                        0.42
                    })
                },
            );
            c.outlined(
                label,
                b.x + (w - c.width(label, 14)) / 2.,
                b.y + b.h / 2. + 5.,
                14,
                if disabled { MUTED } else { WHITE },
            );
            if !disabled && hot && k.clicked() {
                picked = Some(cmd);
            }
            x += w + 5.;
        }
        if self.toolbar.menu == Some(0) {
            let x = origins[0];
            let width = FILE
                .iter()
                .map(|&(_, en, ru, _)| c.width(tr(en, ru), 12) + 24.)
                .fold(144., f32::max);
            c.rounded(
                Rect::new(x, 22., width, 200. * 1.2 + 6.),
                4.,
                Color::from_hex(0x181818).with_alpha(0.95),
            );
            for &(cmd, en, ru, offset) in FILE {
                let b = Rect::new(x + 3., 25. + offset * 1.2, width - 6., 14.4);
                let disabled = cmd == Ingame && !can_load_ingame || cmd == Test && can_load_ingame;
                if !disabled && b.contains(m) {
                    c.rounded(b, 3., WHITE.with_alpha(0.3));
                    if k.clicked() {
                        picked = Some(cmd);
                    }
                }
                c.outlined(
                    tr(en, ru),
                    b.x + 10.,
                    b.y + 11.5,
                    12,
                    if disabled { MUTED } else { WHITE },
                );
            }
        } else if let Some(i) = self.toolbar.menu {
            let items = [TOOLS, SETTINGS][i - 1];
            let x = origins[i];
            c.rounded(
                Rect::new(x, 22., 290., items.len() as f32 * 26. + 6.),
                4.,
                Color::from_hex(0x181818),
            );
            for (j, &(cmd, en, ru, key)) in items.iter().enumerate() {
                let b = Rect::new(x + 3., 25. + j as f32 * 26., 284., 26.);
                let hot = b.contains(m);
                let active = match cmd {
                    Grid => self.toolbar.grid,
                    Labels => opts.cl_text_entities_editor != 0,
                    Items => opts.ed_show_ingame_entities != 0,
                    Align => opts.ed_align_quads != 0,
                    Keys => opts.ed_showkeys != 0,
                    AutoReload => opts.ed_auto_map_reload != 0,
                    _ => false,
                };
                if hot || active {
                    c.rounded(b, 3., if hot { WHITE.with_alpha(0.3) } else { red });
                }
                c.outlined(tr(en, ru), b.x + 8., b.y + 18., 15, WHITE);
                c.outlined(key, b.x + b.w - c.width(key, 13) - 8., b.y + 18., 13, MUTED);
                if hot && k.clicked() {
                    picked = Some(cmd);
                }
            }
        }
        if !hit && k.clicked() || k.pressed(KeyCode::Escape) || !k.focused || k.overlay_open() {
            self.toolbar.menu = None;
        }
        match picked? {
            Grid => self.toolbar.grid ^= true,
            Labels => opts.cl_text_entities_editor ^= 1,
            Items => opts.ed_show_ingame_entities ^= 1,
            Align => opts.ed_align_quads ^= 1,
            Keys => opts.ed_showkeys ^= 1,
            AutoReload => opts.ed_auto_map_reload ^= 1,
            Center => {
                self.center = vec2(dimensions.0 as f32, dimensions.1 as f32) * 16.;
                self.zoom_anchor = None;
            }
            cmd @ (ZoomIn | ZoomOut | ResetZoom) => {
                self.zoom_anchor = None;
                self.zoom_goal = match cmd {
                    ZoomIn => self.zoom_goal / 1.2,
                    ZoomOut => self.zoom_goal * 1.2,
                    _ => 1.,
                };
            }
            cmd => return Some(cmd),
        }
        None
    }
}
