mod communities;
pub(super) mod dialog;
mod friends;
mod navigation;
pub(super) mod news;
mod server_list;
use super::*;
pub(super) use navigation::{Icon, icon};

pub const MINT: Color = Color::from_hex(0xd5edd3);
pub const INK: Color = BLACK;
pub const MUTED: Color = Color::from_hex(0xbfbfbf);
const FIELD: Color = Color([0., 0., 0., 0.35]);

pub fn text(canvas: &Canvas, s: &str, x: f32, y: f32, size: u16, c: Color) {
    canvas.text(s, x, y, size, c);
}
pub fn center(canvas: &Canvas, s: &str, x: f32, y: f32, size: u16, c: Color) {
    text(canvas, s, x - canvas.width(s, size) / 2., y, size, c);
}
pub fn fit(canvas: &Canvas, s: &str, width: f32, size: u16) -> String {
    canvas.fit(s, width, size)
}
// Keys::edit appends at the end. Keep the insertion point visible while typing.
fn edit_tail<'a>(c: &Canvas, mut s: &'a str, width: f32, size: u16) -> &'a str {
    while !s.is_empty() && c.width(s, size) > width {
        s = &s[s.ceil_char_boundary(1)..];
    }
    s
}
pub(super) fn checkbox(c: &Canvas, center: Vec2, half: f32, checked: bool) {
    let Vec2 { x, y } = center;
    c.rounded(
        Rect::new(x - half, y - half, half * 2., half * 2.),
        half * 0.35,
        WHITE.with_alpha(if checked { 0.9 } else { 0.16 }),
    );
    if checked {
        let w = (half * 0.21).max(1.5);
        c.draw_line(x - half * 0.7, y, x - half * 0.2, y + half * 0.5, w, BLACK);
        c.draw_line(
            x - half * 0.25,
            y + half * 0.5,
            x + half * 0.7,
            y - half * 0.5,
            w,
            BLACK,
        );
    }
}

pub(super) struct StartArt {
    logo: Texture,
    buttons: Vec<[Texture; 2]>,
}

impl StartArt {
    pub(super) fn load(c: &Canvas) -> Result<Self> {
        let images: [&[u8]; 5] = [
            include_bytes!("../../assets/menuimages/play_game.png"),
            include_bytes!("../../assets/menuimages/demos.png"),
            include_bytes!("../../assets/menuimages/editor.png"),
            include_bytes!("../../assets/menuimages/local_server.png"),
            include_bytes!("../../assets/menuimages/settings.png"),
        ];
        let buttons = images
            .into_iter()
            .map(|bytes| -> Result<_> {
                let rgba = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?
                    .into_rgba8();
                let mono = image::imageops::grayscale_with_type_alpha::<image::Rgba<u8>, _>(&rgba);
                let upload = |pixels: &[u8]| {
                    c.gpu
                        .texture(rgba.width(), rgba.height(), Some(pixels), false)
                };
                Ok([upload(&mono), upload(&rgba)])
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            logo: c.png(include_bytes!("../../assets/gui_logo.png"))?,
            buttons,
        })
    }
}
pub(super) fn button(
    keys: &Keys,
    c: &Canvas,
    r: Rect,
    label: &str,
    mouse: Vec2,
    active: bool,
) -> bool {
    let hot = r.contains(mouse);
    let fill = match (hot, active) {
        (true, true) => Color([0.6, 0.6, 0.6, 0.75]),
        (_, true) => Color([0.6, 0.6, 0.6, 0.5]),
        (true, false) => WHITE.with_alpha(0.375),
        _ => WHITE.with_alpha(0.25),
    };
    c.rounded(r, 7., fill);
    let size = (14..=18)
        .rev()
        .find(|&n| c.width(label, n) <= r.w - 10.)
        .unwrap_or(14);
    let label = fit(c, label, r.w - 8., size);
    c.outlined(
        &label,
        r.x + (r.w - c.width(&label, size)) * 0.5,
        r.y + r.h * 0.5 + f32::from(size) * 0.34,
        size,
        WHITE,
    );
    hot && keys.clicked()
}
impl Renderer {
    pub(super) fn menu_hint(&self, app: &App) {
        let Some((i, at)) = app.menu_hover else {
            return;
        };
        if at.elapsed() < Duration::from_millis(500) {
            return;
        }
        let tr = language(app.locale);
        let name = match i {
            0 => tr("Main menu", "Главное меню"),
            1 => tr("Internet", "Интернет"),
            2 => tr("LAN", "Локальная сеть"),
            3 => tr("Favorites", "Избранное"),
            4 => tr("Demos", "Демо"),
            5 => tr("Editor", "Редактор"),
            6 => tr("Settings", "Настройки"),
            7 => tr("Quit", "Выход"),
            _ => {
                let Some(id) = app.browser.groups.favorites.get(i - 8) else {
                    return;
                };
                &app.browser.groups.name(id)
            }
        };
        let c = &self.canvas;
        let mouse = c.menu_layout(app.keys.cursor);
        let edge = (360. * c.size.x / c.size.y).max(512.) - 12.;
        let name = fit(c, name, 420., 16);
        let w = c.width(&name, 16) + 20.;
        let x = (mouse.x - w * 0.5).clamp(512. - edge, 512. + edge - w);
        c.rounded(Rect::new(x, 46., w, 30.), 6., BLACK.with_alpha(0.85));
        c.outlined(&name, x + 10., 67., 16, WHITE);
    }
    pub(super) fn menu_bar(&self, app: &mut App, mouse: Vec2) -> bool {
        let edge = (360. * self.canvas.size.x / self.canvas.size.y).max(512.) - 12.;
        let left = 512. - edge;
        let right = 512. + edge;
        let count = if app.browser.groups.ready() {
            app.browser.groups.favorites.len().min(5)
        } else {
            0
        };
        let communities = (0..count)
            .map(|i| (left + 322. + 90. * i as f32, 90., Icon::Star))
            .take_while(|(x, _, _)| x + 90. <= right - 194.);
        for (i, (x, width, glyph)) in [
            (
                left,
                40.,
                if app.options.ui_unread_news != 0 {
                    Icon::News
                } else {
                    Icon::Home
                },
            ),
            (left + 52., 90., Icon::Internet),
            (left + 142., 90., Icon::Lan),
            (left + 232., 90., Icon::Star),
            (right - 194., 40., Icon::Demos),
            (right - 143., 40., Icon::Editor),
            (right - 92., 40., Icon::Settings),
            (right - 40., 40., Icon::Power),
        ]
        .into_iter()
        .chain(communities)
        .enumerate()
        {
            let r = Rect::new(x, 12., width, 28.);
            let hot = r.contains(mouse);
            if hot {
                app.menu_hover = Some((i, Instant::now()));
            }
            let page = if i >= 8 { i + 1 } else { i + 5 };
            let active = if app.news_scroll.is_some() {
                false
            } else if app.library.is_some() {
                i == 4
            } else if app.start_settings {
                i == 6
            } else {
                ((1..=3).contains(&i) || i >= 8) && page == app.browser.page()
            };
            self.canvas.rounded_corners(
                r,
                12.,
                if i == 0 && app.options.ui_unread_news != 0 {
                    Color::from_hex(0x00ff00).with_alpha(if hot { 0.5 } else { 0.25 })
                } else {
                    BLACK.with_alpha(if active {
                        0.5
                    } else if hot {
                        0.38
                    } else {
                        0.25
                    })
                },
                [true, true, false, false],
            );
            let p = vec2(x + width * 0.5, 26.);
            if i >= 8 {
                let groups = &app.browser.groups;
                if !groups.icons.draw(
                    &self.canvas,
                    &groups.favorites[i - 8],
                    p,
                    hot || active,
                    44.,
                ) {
                    center(&self.canvas, "…", p.x, 30., 20, WHITE);
                }
            } else {
                icon(&self.canvas, glyph, p);
            }
            if hot && app.keys.clicked() {
                if active || !app.commit_profile() {
                    return true;
                }
                app.start_settings = false;
                app.news_scroll = None;
                app.library = None;
                app.browsing = false;
                app.field = None;
                app.keys.reset();
                match i {
                    1..=3 | 8.. => {
                        app.browsing = true;
                        app.browser.set_page(page, true);
                    }
                    4 => app.library = Some(super::library::Library::open()),
                    5 => {
                        if let Err(e) = app.editor_command("editor", "") {
                            app.error = e.to_string();
                        }
                    }
                    6 => app.open_settings(),
                    7 => app.console.quit = true,
                    _ => {}
                }
                return true;
            }
        }
        false
    }

    fn start_menu(&self, app: &mut App, m: Vec2) -> bool {
        let c = &self.canvas;
        let tr = language(app.locale);
        let art = |t: &Texture, p: Vec2, size: Vec2| {
            c.sprite(
                t,
                Rect::new(0., 0., t.size.x, t.size.y),
                p,
                size,
                0.,
                false,
                WHITE,
            )
        };
        if app.news_scroll.is_some() {
            if !self.menu_bar(app, m) {
                news::show(c, app);
            }
            return true;
        }
        let quick = !app.keys.console_open
            && (app.field.is_some()
                || app.keys.pressed(KeyCode::Tab)
                || app.keys.pressed(KeyCode::F7));
        art(&self.start_art.logo, vec2(512., 133.8), vec2(432., 123.6));
        if !quick && !app.keys.console_open && app.options.cl_show_welcome != 0 {
            let welcome = tr("Welcome to Rivive!", "Добро пожаловать в Rivive!");
            let x = 512. - (c.width(welcome, 16) + 340.) * 0.5;
            c.outlined(welcome, x, 223., 16, WHITE);
            for (i, label) in ["English", "Русский", tr("Language", "Язык")]
                .into_iter()
                .enumerate()
            {
                let rect = Rect::new(
                    x + c.width(welcome, 16) + 16. + i as f32 * 110.,
                    201.,
                    104.,
                    32.,
                );
                let active = match i {
                    0 => app.locale.is_english(),
                    1 => app.locale.is_russian(),
                    _ => false,
                };
                if button(&app.keys, c, rect, label, m, active) {
                    if i == 2 {
                        app.options.ui_settings_page = 0;
                        app.open_settings();
                    } else {
                        app.locale = Locale::legacy(i == 1);
                    }
                    app.options.cl_show_welcome = 0;
                    return true;
                }
            }
            if app.keys.clicked()
                || [KeyCode::KeyP, KeyCode::KeyS, KeyCode::KeyE, KeyCode::KeyD]
                    .into_iter()
                    .any(|key| app.keys.pressed(key))
            {
                app.options.cl_show_welcome = 0;
            }
        }
        let edge = (360. * c.size.x / c.size.y).max(512.);
        let version = tr(
            concat!("Rivive ", env!("CARGO_PKG_VERSION"), " (Alpha)"),
            concat!("Rivive ", env!("CARGO_PKG_VERSION"), " (альфа-тест)"),
        );
        if !quick {
            c.outlined(
                version,
                512. + edge - 60. - c.width(version, 16),
                702.,
                16,
                WHITE,
            );
            let terminal = Rect::new(512. + edge - 108., 654., 48., 24.);
            c.rounded(
                terminal,
                6.,
                BLACK.with_alpha(if terminal.contains(m) { 0.25 } else { 0.1 }),
            );
            center(c, ">_", terminal.x + 24., 671., 16, WHITE);
            if terminal.contains(m) && app.keys.clicked() {
                app.toggle_console(false, false);
                return true;
            }
            for (i, (label, url)) in [
                (tr("News", "Новости"), ""),
                (tr("Website", "Сайт"), "https://github.com/kineltim/Rivive"),
                (tr("Tutorial", "Обучение"), ""),
                (tr("Learn", "Вики"), "https://wiki.ddnet.org/"),
                ("Discord", "https://ddnet.org/discord"),
            ]
            .into_iter()
            .enumerate()
            {
                let r = Rect::new(512. - edge + 48., 564. + 30. * i as f32, 120., 24.);
                let hot = r.contains(m);
                let tint = if i == 0 && app.options.ui_unread_news != 0 {
                    Color::from_hex(0x00ff00)
                } else {
                    BLACK
                };
                c.rounded(r, 6., tint.with_alpha(if hot { 0.375 } else { 0.25 }));
                c.outlined(
                    label,
                    r.x + 60. - c.width(label, 16) * 0.5,
                    r.y + 17.,
                    16,
                    WHITE,
                );
                if !app.keys.console_open
                    && (hot && app.keys.clicked() || i == 0 && app.keys.pressed(KeyCode::KeyN))
                {
                    if i == 0 {
                        app.news_scroll = Some(0);
                    } else if i == 2 {
                        app.start_tutorial();
                    } else if let Err(e) = settings::open_link(url) {
                        app.error = e.to_string();
                    }
                    return true;
                }
            }
        }
        let mut clicked = None;
        for (i, label) in [
            tr("Play", "Играть"),
            tr("Demos", "Демо"),
            tr("Editor", "Редактор"),
            tr("Run server", "Запустить сервер"),
            tr("Settings", "Настройки"),
            tr("Quit", "Выход"),
        ]
        .into_iter()
        .enumerate()
        {
            if quick && i == 5 {
                continue;
            }
            let r = Rect::new(
                284.,
                if i == 5 { 630. } else { 246. + 54. * i as f32 },
                456.,
                48.,
            );
            let hot = r.contains(m);
            let split = i == 3 && app.menu_server.is_some();
            let half = if app.options.cl_show_start_menu_images == 0 {
                228.
            } else {
                132.
            };
            let join = split && hot && m.x < r.x + half;
            if split {
                for (x, w, color, hover) in [
                    (r.x, half, 0x00ff00, join),
                    (r.x + half, r.w - half, 0xff0000, hot && !join),
                ] {
                    let left = x == r.x;
                    c.rounded_corners(
                        Rect::new(x, r.y, w, r.h),
                        12.,
                        Color::from_hex(color).with_alpha(if hover { 0.375 } else { 0.25 }),
                        [left, !left, left, !left],
                    );
                }
                let text = tr("Join", "Войти");
                c.outlined(
                    text,
                    r.x + half * 0.5 - c.width(text, 18) * 0.5,
                    r.y + 30.,
                    18,
                    WHITE,
                );
            } else {
                c.rounded(r, 12., BLACK.with_alpha(if hot { 0.375 } else { 0.25 }));
            }
            if app.options.cl_show_start_menu_images != 0
                && let Some(pair) = self.start_art.buttons.get(i)
            {
                art(
                    &pair[usize::from(hot)],
                    vec2(r.x + r.w - 96., r.y + 24.),
                    vec2(192., 48.),
                );
            }
            let label = if split {
                tr("Stop server", "Остановить")
            } else {
                label
            };
            let mid = if split {
                r.x + half * 1.5
            } else if i == 5 || app.options.cl_show_start_menu_images == 0 {
                512.
            } else {
                r.x + 132.
            };
            let width = if split { half } else { (mid - r.x) * 2. } - 10.;
            let size = (13..=18)
                .rev()
                .find(|&n| c.width(label, n) <= width)
                .unwrap_or(13);
            let label = fit(c, label, width, size);
            c.outlined(
                &label,
                mid - c.width(&label, size) * 0.5,
                r.y + 30.,
                size,
                WHITE,
            );
            if hot && app.keys.clicked() {
                clicked = Some(if join { 6 } else { i });
            }
        }
        if app.keys.console_open {
            return true;
        }
        if app.keys.pressed(KeyCode::Escape) && app.field.take().is_some() {
            app.selected = false;
            return true;
        }
        if app.keys.clicked() && !Rect::new(46., 582., 932., 105.).contains(m) {
            app.field = None;
        }
        let shortcuts = app.field.is_none();
        if app.keys.pressed(KeyCode::Escape) {
            app.confirm_switch(confirmation::Request::Quit);
            return true;
        }
        if clicked == Some(5) || shortcuts && app.keys.pressed(KeyCode::KeyQ) {
            return false;
        }
        if clicked == Some(4) || shortcuts && app.keys.pressed(KeyCode::KeyS) {
            app.open_settings();
            return true;
        }
        if clicked == Some(0)
            || app.keys.pressed(KeyCode::F2)
            || shortcuts && (app.keys.pressed(KeyCode::KeyP) || app.keys.enter())
        {
            app.browsing = true;
            if app.browser.entries.is_empty() {
                app.browser.refresh();
            } else {
                app.browser.probe_favorites();
            }
            return true;
        }
        if clicked == Some(1)
            || app.keys.pressed(KeyCode::F3)
            || shortcuts && app.keys.pressed(KeyCode::KeyD)
        {
            app.library = Some(super::library::Library::open());
        }
        if (clicked == Some(2)
            || app.keys.pressed(KeyCode::F4)
            || shortcuts && app.keys.pressed(KeyCode::KeyE))
            && let Err(e) = app.editor_command("editor", "")
        {
            app.error = e.to_string();
        }
        if clicked == Some(3) || shortcuts && app.keys.pressed(KeyCode::KeyR) {
            if let Err(e) = app.toggle_menu_server() {
                app.error = e.to_string();
            }
        } else if (clicked == Some(6) || shortcuts && app.keys.pressed(KeyCode::KeyJ))
            && let Some(host) = &mut app.menu_server
        {
            host.joining = true;
        } else if app.keys.pressed(KeyCode::F5) {
            app.practice = Some(super::practice::Practice::new(app));
            app.error.clear();
        }
        if app.keys.pressed(KeyCode::F6) {
            app.skin_picker = Some(skin::Picker::default());
        }
        if !app.error.is_empty() {
            let msg = fit(c, &app.error, 915., 17);
            c.outlined(
                &msg,
                (1024. - c.width(&msg, 17)) * 0.5,
                564.,
                17,
                Color::from_hex(0xffb397),
            );
        }
        if quick {
            self.quick_connect(app, m);
        } else if app.error.is_empty() {
            let hint = tr(
                "Tab  Quick connect     F5  Local maps     F6  Skins     F9  Sound",
                "Tab  Подключение     F5  Своя игра     F6  Скины     F9  Звук",
            );
            c.outlined(hint, 512. - c.width(hint, 15) * 0.5, 563., 15, WHITE);
        }
        true
    }

    fn quick_connect(&self, app: &mut App, mouse: Vec2) {
        let canvas = &self.canvas;
        let tr = language(app.locale);
        canvas.rounded(
            Rect::new(46., 582., 932., 105.),
            13.,
            BLACK.with_alpha(0.45),
        );
        if button(
            &app.keys,
            canvas,
            Rect::new(63., 649., 146., 30.),
            if app.edit_dummy {
                tr("Main   F7", "Основной   F7")
            } else {
                "Dummy   F7"
            },
            mouse,
            false,
        ) || app.keys.pressed(KeyCode::F7)
        {
            app.edit_dummy = !app.edit_dummy;
            app.field = Some(1);
            app.selected = false;
        }
        if self.flags.button(
            canvas,
            app,
            app.edit_dummy,
            Rect::new(560., 588., 53., 30.),
            mouse,
        ) {
            app.selected = false;
            app.flag_picker = Some(country::Picker::new(app, &self.flags, app.edit_dummy));
        }
        let use_seven = app.use_skin7();
        let (skin, name, name_label) = if app.edit_dummy {
            (
                &mut app.config.dummy_skin,
                &mut app.config.dummy_name,
                tr("Dummy name", "Имя Dummy"),
            )
        } else {
            (
                &mut app.config.skin,
                &mut app.config.name,
                tr("Player name", "Имя игрока"),
            )
        };
        let native = if app.edit_dummy {
            &mut app.config.dummy_skin7
        } else {
            &mut app.config.skin7
        };
        let colors = if app.edit_dummy {
            app.config.dummy_colors
        } else {
            app.config.colors
        };
        let pos = vec2(136., 618.);
        let angle = (mouse - pos).to_angle();
        let eye = i32::from(app.config.join.eyes[usize::from(app.edit_dummy)]);
        if use_seven {
            let fallback;
            let style = if let Some(s) = native.as_ref() {
                s
            } else {
                fallback = rivive::Skin7::from_legacy(skin, colors);
                &fallback
            };
            self.preview7(style, pos, 1.2, angle, eye);
        } else {
            self.tee(
                (skin, colors.packed(), 1.),
                pos,
                1.2,
                angle,
                Default::default(),
                eye,
            );
        }
        let left = button(
            &app.keys,
            canvas,
            Rect::new(63., 599., 32., 36.),
            "‹",
            mouse,
            false,
        );
        let right = button(
            &app.keys,
            canvas,
            Rect::new(177., 599., 32., 36.),
            "›",
            mouse,
            false,
        );
        if left
            || right
            || app.field.is_none()
                && (app.keys.pressed(KeyCode::ArrowLeft) || app.keys.pressed(KeyCode::ArrowRight))
        {
            if use_seven {
                let presets = rivive::Skin7::presets();
                let i = native
                    .as_ref()
                    .and_then(|s| presets.iter().position(|(_, p)| s == p))
                    .unwrap_or_else(|| presets.iter().position(|(n, _)| *n == skin).unwrap_or(0));
                let n = presets.len();
                let delta = if left || app.keys.pressed(KeyCode::ArrowLeft) {
                    n - 1
                } else {
                    1
                };
                if let Some((_, preset)) = (1..=n)
                    .map(|step| &presets[(i + step * delta) % n])
                    .find(|(name, _)| !name.starts_with("x_"))
                {
                    *native = Some(preset.clone());
                }
            } else {
                let i = app
                    .skin_names
                    .iter()
                    .position(|name| name == skin)
                    .unwrap_or(0);
                let delta = if left || app.keys.pressed(KeyCode::ArrowLeft) {
                    app.skin_names.len().saturating_sub(1)
                } else {
                    1
                };
                let count = app.skin_names.len();
                if let Some(next) = (1..=count)
                    .map(|k| &app.skin_names[(i + k * delta) % count])
                    .find(|n| app.skin_settings.allows(n))
                {
                    skin.clone_from(next);
                }
            }
        }
        let skin_hit = Rect::new(96., 588., 80., 60.);
        if skin_hit.contains(mouse) && app.keys.clicked() {
            app.skin_picker = Some(skin::Picker::default());
        }
        if app.keys.pressed(KeyCode::Tab) {
            app.field = Some(if app.keys.shift_pressed(KeyCode::Tab) {
                (app.field.unwrap_or(0) + 2) % 3
            } else {
                (app.field.unwrap_or(2) + 1) % 3
            });
        }
        let old_address = app.address.clone();
        for (i, (label, s, max)) in [
            (tr("Server address", "Адрес сервера"), &mut app.address, 160),
            (name_label, name, 15),
            (tr("Password", "Пароль"), &mut app.config.password, 128),
        ]
        .into_iter()
        .enumerate()
        {
            let (x, w) = [(227., 199.), (436., 177.), (623., 152.)][i];
            let y = 622.;
            let r = Rect::new(x, y, w, 42.);
            if app.keys.clicked() && r.contains(mouse) {
                app.field = Some(i);
            }
            text(canvas, label, x + 2., y - 9., 16, WHITE);
            canvas.rounded(r, 6., BLACK.with_alpha(0.46));
            if app.field == Some(i) {
                app.keys.edit(s, max, &mut app.selected);
                canvas.draw_rectangle(r.x + 5., r.y + r.h - 2., r.w - 10., 2., WHITE);
            }
            let mut field = if i == 2 {
                "•".repeat(s.chars().count())
            } else {
                s.clone()
            };
            while canvas.width(&field, 17) > r.w - 30. {
                field.remove(0);
            }
            if app.field == Some(i) {
                if app.selected {
                    canvas.draw_rectangle(x + 9., y + 8., canvas.width(&field, 17), 25., BLUE);
                } else {
                    field.push('│');
                }
            }
            if i == 1 && app.edit_dummy && s.is_empty() {
                text(
                    canvas,
                    tr("Auto (+2)", "Авто (+2)"),
                    x + 17.,
                    y + 26.,
                    14,
                    MUTED,
                );
            }
            text(canvas, &field, x + 10., y + 27., 17, WHITE);
        }
        if app.address != old_address {
            app.config.password.clear();
        }

        if button(
            &app.keys,
            canvas,
            Rect::new(788., 620., 173., 46.),
            tr("Connect   ↵", "Подключиться   ↵"),
            mouse,
            true,
        ) || app.keys.enter()
        {
            app.start_settings = false;
            app.connect();
        }
    }
}
pub(super) fn menu_fade(canvas: &Canvas) -> Texture {
    const SIZE: u32 = 128;
    let pixels = image::RgbaImage::from_fn(SIZE, SIZE, |x, y| {
        let p = (vec2(x as f32, y as f32) + Vec2::splat(0.5)) / SIZE as f32 * 2. - Vec2::ONE;
        let alpha = p.length() * 0.51;
        image::Rgba([0, 0, 0, (255. * alpha).round() as u8])
    });
    canvas.gpu.texture(SIZE, SIZE, Some(&pixels), false)
}
impl Renderer {
    fn backdrop(&self, hud: &hud::Settings) {
        let t = self.canvas.start.elapsed().as_secs_f64();
        let zoom = 0.7;
        let v = View::new(self.menu_camera.center, zoom, self.canvas.size);
        if let Some(theme) = &self.theme {
            theme.draw(&self.canvas, v, zoom, (t * 1000.) as i64, false);
            theme.draw(&self.canvas, v, zoom, (t * 1000.) as i64, true);
        } else {
            let c = &self.canvas;
            c.screen_layout();
            c.clear_background(hud.backdrop_color());
            // DDNet's mapless menu uses a 300-unit screen and a two-tile cycle.
            let tile = c.size.y / 20.;
            let offset = (t * 0.15 % 2.) as f32;
            let columns = (c.size.x / tile).ceil() as i32;
            for y in -2..20 {
                for x in (0..columns + 4).step_by(2) {
                    c.draw_rectangle(
                        ((x + (y & 1)) as f32 - 2. * offset) * tile,
                        (y as f32 + offset) * tile,
                        tile,
                        tile,
                        BLACK.with_alpha(0.045),
                    );
                }
            }
            let fade = &self.menu_fade;
            c.sprite(
                fade,
                Rect::new(0., 0., fade.size.x, fade.size.y),
                c.size * 0.5,
                c.size + Vec2::splat(c.size.y * 2. / 3.),
                0.,
                false,
                WHITE,
            );
        }
    }
    pub(super) fn menu(&mut self, app: &mut App) -> bool {
        if let Err(e) = app.menu_theme.update(self) {
            app.console.error(e.to_string());
        }
        self.menu_camera.advance(app);
        self.backdrop(&app.hud);
        if app.keys.overlay_open() {
            if app.keys.console_open
                && !app.browsing
                && !app.start_settings
                && app.library.is_none()
                && app.news_scroll.is_none()
                && app.practice.is_none()
                && app.pending.is_none()
                && app.skin_picker.is_none()
            {
                self.canvas.menu_layout(app.keys.cursor);
                self.start_menu(app, Vec2::splat(-2000.));
            }
            return true;
        }
        let mouse = self.canvas.menu_layout(app.keys.cursor);
        let canvas = &self.canvas;
        let tr = language(app.locale);
        if (app.local.is_some() && app.practice.is_none())
            || app.menu_server.as_ref().is_some_and(|s| s.joining)
        {
            dialog::frame(
                canvas,
                tr("Starting local server", "Запуск локального сервера"),
                BLACK.with_alpha(0.5),
            );
            if dialog::action(canvas, dialog::SINGLE, mouse, tr("Abort", "Отмена"))
                && app.keys.clicked()
                || app.keys.pressed(KeyCode::Escape)
            {
                app.local = None;
                if let Some(host) = &mut app.menu_server {
                    host.joining = false;
                }
                app.keys.reset();
            }
            return true;
        }
        if app.tutorial.is_some() {
            app.tutorial_dialog(canvas, mouse);
            return true;
        }
        if let Some(prompt) = app.connection_prompt {
            app.connection_dialog(canvas, mouse, prompt);
            return true;
        }
        if let Some(p) = &app.pending {
            let seconds =
                p.at.saturating_duration_since(Instant::now())
                    .as_secs_f64()
                    .ceil() as u64;
            let reason = match p.reason {
                rivive::RetryReason::Full => tr("Server full", "Сервер заполнен"),
                rivive::RetryReason::Timeout => {
                    tr("Connection timed out", "Связь с сервером потеряна")
                }
            };
            dialog::frame(canvas, reason, BLACK.with_alpha(0.5));
            if app.options.cl_streamer_mode == 0 {
                dialog::line(canvas, &app.address, 355., 19, WHITE);
            }
            dialog::line(
                canvas,
                &format!(
                    "{}  {} {}",
                    tr("Trying again in", "Повторный вход через"),
                    seconds,
                    tr("s", "с")
                ),
                293.,
                24,
                WHITE,
            );
            let retry = dialog::action(
                canvas,
                dialog::RIGHT,
                mouse,
                tr("Retry now", "Войти сейчас"),
            ) && app.keys.clicked();
            let cancel = dialog::action(canvas, dialog::LEFT, mouse, tr("Abort", "Отмена"))
                && app.keys.clicked();
            if cancel || app.keys.pressed(KeyCode::Escape) {
                app.disconnect();
                app.error.clear();
            } else if (retry || app.keys.enter() || seconds == 0)
                && let Err(e) = app.retry_now()
            {
                app.error = e.to_string();
            }
            return true;
        }
        let mut open = true;
        if app.keys.clicked() || app.keys.pressed(KeyCode::Tab) || app.keys.pressed(KeyCode::F2) {
            app.selected = false;
        }
        if let Some(mut picker) = app.flag_picker.take() {
            if picker.show(app, self, mouse) {
                app.flag_picker = Some(picker);
            } else {
                app.selected = false;
                app.keys.reset();
            }
        } else if let Some(mut picker) = app.skin_picker.take() {
            if picker.show(self, app, mouse) {
                app.skin_picker = Some(picker);
            }
        } else if app.start_settings {
            app.settings_menu(self, mouse);
        } else if let Some(mut practice) = app.practice.take() {
            if practice.show(canvas, app, mouse) {
                app.practice = Some(practice);
            }
        } else if app.library.as_ref().is_some_and(|l| !l.modal()) && self.menu_bar(app, mouse) {
            return true;
        } else if let Some(mut library) = app.library.take() {
            if library.show(canvas, app, mouse) {
                app.library = Some(library);
            }
        } else if app.browsing {
            browser(self, app, mouse);
        } else {
            open = self.start_menu(app, mouse);
        }

        open
    }
    pub(super) fn loading(
        &self,
        c: &Client,
        locale: crate::desktop::Locale,
        keys: &Keys,
        address: Option<&str>,
        hud: &hud::Settings,
    ) {
        let tr = language(locale);
        self.backdrop(hud);
        let mouse = self.canvas.menu_layout(keys.cursor);
        let canvas = &self.canvas;
        dialog::frame(
            canvas,
            match c.state() {
                State::Connecting => tr("Connecting", "Подключение"),
                State::Negotiating => tr("Negotiating", "Согласование протокола"),
                State::WaitingForMap => tr("Waiting for map", "Ожидание карты"),
                State::Downloading => tr("Downloading map", "Загрузка карты"),
                State::Ready => tr("Map loaded", "Карта загружена"),
                State::Entering | State::AwaitingSnapshot | State::Online => {
                    tr("Entering game", "Вход в игру")
                }
            },
            BLACK.with_alpha(0.5),
        );
        let detail = if c.map_name.is_empty() {
            address.unwrap_or_default()
        } else {
            &c.map_name
        };
        dialog::line(canvas, detail, 293., 24, WHITE);
        if let Some((n, len)) = c.progress() {
            let width = 576. * n.min(len) as f32 / len.max(1) as f32;
            canvas.rounded(Rect::new(224., 374., 576., 24.), 6., BLACK.with_alpha(0.25));
            if width > 0. {
                canvas.rounded(
                    Rect::new(224., 374., width, 24.),
                    6f32.min(width / 2.),
                    WHITE.with_alpha(0.75),
                );
            }
            dialog::line(
                canvas,
                &format!(
                    "{}    {} / {} KiB",
                    if c.map_download_https() {
                        "HTTPS"
                    } else {
                        "UDP"
                    },
                    n / 1024,
                    len.div_ceil(1024)
                ),
                354.,
                19,
                WHITE,
            );
        }
        dialog::action(canvas, dialog::SINGLE, mouse, tr("Abort", "Отмена"));
    }
}

pub(super) fn browser(renderer: &Renderer, app: &mut App, mouse: Vec2) {
    if app.client.is_none()
        && app.browser.filter_field.is_none()
        && app.browser.details.is_none()
        && !app.browser.groups.open
        && !app.browser.pages.contacts.open
        && renderer.menu_bar(app, mouse)
    {
        return;
    }
    let canvas = &renderer.canvas;
    let tr = language(app.locale);
    let b = &mut app.browser;
    b.poll();
    b.update_ranks(app.config.player_name());
    b.groups.icons.upload(canvas);
    if b.groups.open {
        communities::panel(renderer, app, mouse);
        return;
    }
    if app.keys.ctrl_pressed(KeyCode::Tab) {
        let step = if app.keys.shift_pressed(KeyCode::Tab) {
            2
        } else {
            1
        };
        b.pages.toolbox = (b.pages.toolbox + step) % 3;
        b.pages.side_scroll = 0;
        b.input = 0;
        b.close_tools();
        app.selected = false;
        return;
    }
    if b.pages.contacts.open {
        friends::panel(renderer, app, mouse);
        return;
    }
    if b.filter_field.is_none() && app.keys.ctrl_pressed(KeyCode::KeyC) {
        b.copy_selected(app.keys.shift_pressed(KeyCode::KeyC));
    }
    if let Some(field) = b.filter_field {
        server_filters(renderer, app, mouse, field);
        return;
    }
    if b.details.is_some() {
        server_details(renderer, b, &app.keys, mouse, app.locale);
        return;
    }
    use super::browser::SERVER_ROWS as ROWS;
    if b.input == 0 && b.filter.is_empty()
        || app.keys.alt_pressed(KeyCode::ArrowLeft)
        || app.keys.alt_pressed(KeyCode::ArrowRight)
    {
        let step = isize::from(app.keys.pressed(KeyCode::ArrowRight))
            - isize::from(app.keys.pressed(KeyCode::ArrowLeft));
        if step != 0 {
            b.cycle_page(step);
        }
    }
    let edge = (360. * canvas.size.x / canvas.size.y).max(512.) - 12.;
    canvas.rounded(
        Rect::new(512. - edge, 40., edge * 2., 668.),
        12.,
        BLACK.with_alpha(0.5),
    );
    let left = 512. - edge + 12.;
    let right = 512. + edge - 264.;
    let width = right - left;
    canvas.rounded(
        Rect::new(left, 52., width, 565.),
        5.,
        BLACK.with_alpha(0.15),
    );
    if app.keys.pressed(KeyCode::F3) {
        b.set_page(if b.favorites_only { 6 } else { 8 }, true);
    }
    if app.keys.pressed(KeyCode::F4) {
        b.category = b.category.next();
        b.search();
    }
    if app.keys.pressed(KeyCode::F5) {
        b.refresh();
    }
    if app.keys.pressed(KeyCode::Escape) || app.keys.pressed(KeyCode::F2) {
        b.cancel_probes();
        app.selected = false;
        app.browsing = false;
        return;
    }
    if app.keys.pressed(KeyCode::F10) {
        b.set_page(if b.lan { 6 } else { 7 }, true);
    }
    if app.keys.pressed(KeyCode::F7) {
        b.measure();
    }
    if app.keys.pressed(KeyCode::Tab) && b.pages.toolbox == 2 && b.input >= 5 {
        b.input = if b.input == 5 { 6 } else { 5 };
        app.selected = true;
    } else if app.keys.pressed(KeyCode::Tab) {
        b.tool(0);
        return;
    }
    if !b.lan && app.keys.ctrl_pressed(KeyCode::KeyG) {
        app.selected = false;
        b.groups.open = true;
        return;
    }
    if server_list::controls(renderer, app, mouse, left, right) {
        return;
    }
    let b = &mut app.browser;
    use super::browser::Sort;
    use server_list::{Columns, midpoint};
    let cols = Columns::new(left, right);
    canvas.rounded(Rect::new(left, 53., width, 20.), 4., WHITE.with_alpha(0.25));
    for (rect, label, sort) in [
        (cols.star, "★", Sort::Favorites),
        (cols.country, "", Sort::Country),
        (cols.name, tr("Name", "Название"), Sort::Name),
        (cols.mode, tr("Type", "Тип"), Sort::Mode),
        (cols.map, tr("Map", "Карта"), Sort::Map),
        (cols.friends, "♥", Sort::Friends),
        (cols.players, tr("Players", "Игроки"), Sort::Players),
        (cols.ping, tr("Ping", "Пинг"), Sort::Latency),
    ] {
        let hover = rect.contains(mouse);
        if hover && app.keys.clicked() {
            b.sort_by_header(sort);
        }
        let mixed = b.order == 2 && b.sort.combined() && sort.combined();
        if mixed || b.sort == sort {
            canvas.rounded(rect, 4., Color([1., 1., 0.5, 0.55]));
        } else if hover {
            canvas.rounded(rect, 4., WHITE.with_alpha(0.2));
        }
        let size = (11..=15)
            .rev()
            .find(|&n| canvas.width(label, n) <= rect.w - 6.)
            .unwrap_or(11);
        let label = fit(canvas, label, rect.w - 6., size);
        let x = match sort {
            Sort::Name | Sort::Mode | Sort::Map => rect.x + 3.,
            _ => midpoint(rect) - canvas.width(&label, size) * 0.5,
        };
        canvas.outlined(&label, x, 69., size, WHITE);
    }
    let wheel = app.keys.wheel;
    let mut delta = 0;
    for (key, n) in [
        (KeyCode::ArrowUp, -1),
        (KeyCode::ArrowDown, 1),
        (KeyCode::PageUp, -(ROWS as isize)),
        (KeyCode::PageDown, ROWS as isize),
    ] {
        if app.keys.pressed(key) {
            delta = n;
        }
    }
    if wheel != 0. && mouse.x < right {
        delta = -3 * wheel.signum() as isize;
    }
    b.select(delta, ROWS);
    if app.keys.pressed(KeyCode::Home) {
        b.select(isize::MIN, ROWS);
    }
    if app.keys.pressed(KeyCode::End) {
        b.select(isize::MAX, ROWS);
    }
    let track = Rect::new(right - 21., 74., 17., 540.);
    if b.filtered.len() > ROWS {
        let knob = (track.h * ROWS as f32 / b.filtered.len() as f32).max(26.);
        let travel = track.h - knob;
        let over = track.contains(mouse);
        b.scrolling = app.keys.left_down() && (b.scrolling || (over && app.keys.clicked()));
        if b.scrolling || (over && app.keys.clicked()) {
            b.scroll_to((mouse.y - track.y - knob * 0.5) / travel, ROWS);
        }
        let y = track.y + travel * b.first as f32 / (b.filtered.len() - ROWS) as f32;
        canvas.rounded(track, 7., BLACK.with_alpha(0.4));
        canvas.rounded(
            Rect::new(track.x + 3., y, track.w - 6., knob),
            5.,
            WHITE.with_alpha(if over || b.scrolling { 0.85 } else { 0.46 }),
        );
    } else {
        b.scrolling = false;
    }

    if b.filtered.is_empty() {
        let no_favorites = b.favorites_only && !b.entries.iter().any(|s| s.starred(&b.favorites));
        center(
            canvas,
            if b.entries.is_empty() && b.loading_servers() {
                if b.lan {
                    tr("Searching the local network…", "Поиск в локальной сети…")
                } else {
                    tr(
                        "Getting server list from master server",
                        "Загрузка списка серверов",
                    )
                }
            } else if no_favorites {
                tr("No favorite servers found", "Избранные серверы не найдены")
            } else if !b.entries.is_empty() {
                tr("No matching servers", "Нет подходящих серверов")
            } else {
                tr("No servers found", "Серверы не найдены")
            },
            left + width * 0.5,
            353.,
            19,
            WHITE,
        );
        if !no_favorites
            && !b.entries.is_empty()
            && button(
                &app.keys,
                canvas,
                Rect::new(left + width * 0.5 - 113., 380., 226., 32.),
                tr("Reset all filters", "Сбросить все фильтры"),
                mouse,
                true,
            )
        {
            b.reset_filters();
            return;
        }
    }
    let mut choose = app.keys.enter() && b.input == 0;
    let mut favorite = None;
    if app.keys.ctrl_pressed(KeyCode::KeyD) {
        favorite = b.filtered.get(b.selected).copied();
    }
    let ms = if b.scrolling
        || delta == 0 && (app.keys.pressed(KeyCode::Home) || app.keys.pressed(KeyCode::End))
    {
        0
    } else {
        app.options.ui_smooth_scroll_time
    };
    let top = b.motion.advance(b.first, ms, app.keys.dt);
    let first = top.floor() as usize;
    let list = Rect::new(left, 74., width - 23., 540.);
    canvas.menu_clip(Some(list));
    for (i, &id) in b.filtered.iter().skip(first).take(ROWS + 1).enumerate() {
        let s = &b.entries[id];
        let index = first + i;
        let y = list.y + (index as f32 - top) * list.h / ROWS as f32;
        let row = Rect::new(left, y, list.w, 21.);
        let hover = list.contains(mouse) && row.contains(mouse);
        let star_hover = hover && (cols.star.x..cols.country.x).contains(&mouse.x);
        if star_hover && app.keys.clicked() {
            favorite = Some(id);
        } else if hover && app.keys.clicked() {
            let endpoint = s.endpoint();
            choose = index == b.selected
                && b.last_click.as_ref().is_some_and(|(prev, t)| {
                    *prev == endpoint && t.elapsed() < std::time::Duration::from_millis(450)
                });
            b.last_click = (!choose).then(|| (endpoint, std::time::Instant::now()));
            b.pages.side_scroll = 0;
            b.selected = index;
            b.input = 0;
        }
        let active = index == b.selected;
        if active || hover {
            canvas.rounded(row, 4., WHITE.with_alpha(if active { 0.5 } else { 0.25 }));
        }
        let starred = s.starred(&b.favorites);
        if starred || hover {
            center(
                canvas,
                if starred { "★" } else { "☆" },
                midpoint(cols.star),
                y + 16.,
                16,
                if starred || star_hover {
                    Color::from_hex(0xffcd46)
                } else {
                    MUTED
                },
            );
        }
        if s.locked || s.login {
            center(
                canvas,
                if s.locked { "●" } else { "@" },
                left + 12.,
                y + 16.,
                15,
                WHITE,
            );
        }
        if !b.groups.icons.draw(
            canvas,
            &s.group.id,
            vec2(midpoint(cols.country), y + 10.),
            true,
            32.,
        ) && let Some(code) = renderer.flags.code(&s.country)
        {
            renderer
                .flags
                .draw(canvas, code, vec2(midpoint(cols.country), y + 10.), 28.);
        }
        let friends = s
            .clients
            .iter()
            .filter(|p| b.friends.contains(&p.name, &p.clan))
            .count();
        canvas.outlined(
            &fit(canvas, &s.name, cols.name.w - 5., 15),
            cols.name.x + 3.,
            y + 16.,
            15,
            WHITE,
        );
        if friends > 0 {
            center(
                canvas,
                "♥",
                midpoint(cols.friends),
                y + 16.,
                16,
                Color::from_hex(0xff7777),
            );
        }
        let finished = !b.lan && b.ranks.finished(&s.group.id, &s.map);
        if finished {
            canvas.draw_rectangle(cols.map.x + 3., y + 3., 1.5, 15., WHITE);
            for row in 0..3 {
                for col in 0..4 {
                    canvas.draw_rectangle(
                        cols.map.x + 4. + col as f32 * 3.,
                        y + 3. + row as f32 * 3.,
                        3.,
                        3.,
                        if (row + col) % 2 == 0 { WHITE } else { BLACK },
                    );
                }
            }
        }
        let map_left = cols.map.x + if finished { 21. } else { 3. };
        text(
            canvas,
            &fit(canvas, &s.map, cols.friends.x - 2. - map_left, 15),
            map_left,
            y + 16.,
            15,
            WHITE,
        );
        text(
            canvas,
            &fit(canvas, &s.mode, cols.mode.w - 5., 15),
            cols.mode.x + 3.,
            y + 16.,
            15,
            if app.options.ui_colorize_gametype != 0 {
                s.mode_color
            } else {
                WHITE
            },
        );
        let latency = s.ping_label();
        let tint = app.hud.browser_ping(s.ping);
        center(canvas, &latency, midpoint(cols.ping), y + 16., 15, tint);
        center(
            canvas,
            &format!("{}/{}", b.filters.count(s), b.filters.slots(s).1),
            midpoint(cols.players),
            y + 16.,
            15,
            WHITE,
        );
    }
    canvas.menu_clip(None);
    if let Some(id) = favorite {
        b.favorite(id);
    }
    if app.keys.ctrl_pressed(KeyCode::KeyF) {
        b.tool(2);
        return;
    }
    if app.keys.pressed(KeyCode::F6) && b.filtered.get(b.selected).is_some() {
        b.tool(1);
        return;
    }
    let dual = b
        .filtered
        .get(b.selected)
        .is_some_and(|&id| b.entries[id].dual());
    if dual {
        let seven = b.entries[b.filtered[b.selected]].sixup;
        if button(
            &app.keys,
            canvas,
            Rect::new(left + 421., 672., 56., 24.),
            if seven { "0.7" } else { "0.6" },
            mouse,
            seven,
        ) || app.keys.ctrl_pressed(KeyCode::KeyP)
        {
            b.switch_protocol();
        }
    }
    let status_width = width - 425.;
    if let Some((_, map, ok)) = b
        .pages
        .copied
        .filter(|(t, _, _)| t.elapsed() < Duration::from_secs(2))
    {
        let message = if !ok {
            tr("Clipboard unavailable", "Буфер обмена недоступен")
        } else if map {
            tr("Map name copied", "Название карты скопировано")
        } else {
            tr("Server address copied", "Адрес сервера скопирован")
        };
        text(
            canvas,
            &fit(canvas, message, status_width, 17),
            left + 425.,
            640.,
            17,
            MINT,
        );
    } else if !b.status.is_empty() {
        let status = if b.status == "Loading servers…" {
            tr("Loading servers…", "Загрузка списка…")
        } else {
            &b.status
        };
        text(
            canvas,
            &fit(canvas, status, status_width, 16),
            left + 425.,
            640.,
            16,
            MUTED,
        );
    } else {
        let players: usize = b
            .filtered
            .iter()
            .map(|&id| b.filters.count(&b.entries[id]))
            .sum();
        let counts = [
            if app.locale.is_russian() {
                format!("Игроки: {players}")
            } else {
                format!("{players} players")
            },
            format!(
                "{} {} {} {}",
                b.filtered.len(),
                tr("of", "из"),
                b.entries.len(),
                tr("servers", "серверов")
            ),
        ];
        for (i, s) in counts.iter().enumerate() {
            canvas.outlined(
                s,
                right - 2. - canvas.width(s, 15),
                640. + i as f32 * 21.,
                15,
                WHITE,
            );
        }
    }
    if choose && let Some(&id) = b.filtered.get(b.selected) {
        select_server(app, id);
    }
}

fn select_server(app: &mut App, id: usize) {
    let b = &mut app.browser;
    let Some(s) = b.entries.get(id) else {
        return;
    };
    let (address, locked) = (s.endpoint(), s.locked);
    app.join_from_browser(address, locked);
}

fn server_details(
    renderer: &Renderer,
    b: &mut super::browser::Browser,
    keys: &Keys,
    mouse: Vec2,
    locale: crate::desktop::Locale,
) {
    let tr = language(locale);
    let canvas = &renderer.canvas;
    let Some(&id) = b.filtered.get(b.selected) else {
        b.details = None;
        return;
    };
    let server = &b.entries[id];
    let capacity = server.capacity;
    let count = server.clients.len();
    let skill = match server.meta.as_ref().and_then(|m| m.skill) {
        Some(0) => tr("Casual", "Лёгкий"),
        Some(1) => tr("Normal", "Обычный"),
        Some(2) => tr("Competitive", "Соревновательный"),
        _ => "",
    };
    let mut first = b.details.unwrap_or(0);
    const ROWS: usize = 13;
    let delta = if keys.pressed(KeyCode::PageUp) {
        -(ROWS as isize)
    } else if keys.pressed(KeyCode::PageDown) {
        ROWS as isize
    } else {
        isize::from(keys.pressed(KeyCode::ArrowDown))
            - isize::from(keys.pressed(KeyCode::ArrowUp))
            - 3 * (isize::from(keys.wheel > 0.) - isize::from(keys.wheel < 0.))
    };
    first = first
        .saturating_add_signed(delta)
        .min(count.saturating_sub(ROWS));
    b.details = Some(first);
    canvas.rounded(
        Rect::new(118., 34., 788., 652.),
        14.,
        BLACK.with_alpha(0.73),
    );
    text(
        canvas,
        &fit(canvas, &server.name, 580., 25),
        145.,
        83.,
        25,
        WHITE,
    );
    text(
        canvas,
        &fit(
            canvas,
            &format!(
                "{}   ·   {}   ·   {}   ·   {}/{capacity}   {}   {}",
                server.endpoint(),
                server.map,
                server.mode,
                server.players,
                skill,
                server.version
            ),
            730.,
            17,
        ),
        145.,
        114.,
        17,
        MINT,
    );
    if button(
        keys,
        canvas,
        Rect::new(738., 55., 140., 40.),
        tr("Back   Esc", "Назад   Esc"),
        mouse,
        false,
    ) || keys.pressed(KeyCode::Escape)
        || keys.pressed(KeyCode::F6)
    {
        b.details = None;
        b.search_preserving_selection();
        return;
    }
    let name_x = if server.clients.iter().any(|p| p.skin.is_some()) {
        215.
    } else {
        183.
    };
    for (x, title) in [
        (name_x, tr("Player", "Игрок")),
        (500., tr("Clan", "Клан")),
        (
            715.,
            if server.timed() {
                tr("Time", "Время")
            } else {
                tr("Score", "Счёт")
            },
        ),
    ] {
        text(canvas, title, x, 163., 17, MUTED);
    }
    let mut toggle = None;
    for (i, p) in server.clients.iter().skip(first).take(ROWS).enumerate() {
        let y = 176. + i as f32 * 32.;
        let hover = Rect::new(143., y, 736., 31.).contains(mouse);
        if hover && keys.clicked() {
            toggle = Some((p.name.clone(), p.clan.clone()));
        }
        if hover || i % 2 == 0 {
            canvas.draw_rectangle(
                143.,
                y,
                736.,
                31.,
                WHITE.with_alpha(if hover { 0.17 } else { 0.06 }),
            );
        }
        renderer
            .flags
            .draw(canvas, p.country, vec2(848., y + 15.5), 46.);
        let friend = b.friends.contains(&p.name, &p.clan);
        let color = if friend { MINT } else { WHITE };
        center(
            canvas,
            if friend { "★" } else { "☆" },
            161.,
            y + 22.,
            19,
            color,
        );
        server_list::player_preview(renderer, p, vec2(195., y + 15.5), 0.5);
        text(
            canvas,
            &fit(canvas, &p.name, 483. - name_x, 17),
            name_x,
            y + 21.,
            17,
            color,
        );
        text(
            canvas,
            &fit(canvas, &p.clan, 200., 16),
            500.,
            y + 21.,
            16,
            MUTED,
        );
        let value = if !p.playing {
            tr("Spectator", "Зритель").into()
        } else {
            server.score_label(p.score)
        };
        text(
            canvas,
            &fit(canvas, &value, 103., 16),
            715.,
            y + 21.,
            16,
            color,
        );
    }
    if let Some((name, clan)) = toggle {
        b.toggle_friend(&name, &clan);
    }
    let hint = if count == 0 {
        tr("No players", "Нет игроков")
    } else {
        tr(
            "Click a name to add or remove a friend",
            "Нажмите на имя, чтобы добавить в друзья или убрать из списка",
        )
    };
    text(canvas, hint, 145., 638., 16, MUTED);
    if count > ROWS {
        text(
            canvas,
            &format!("{}–{} / {count}", first + 1, first + ROWS),
            752.,
            638.,
            16,
            MINT,
        );
    }
}

fn server_filters(renderer: &Renderer, app: &mut App, mouse: Vec2, mut field: usize) {
    let c = &renderer.canvas;
    let tr = language(app.locale);
    let b = &mut app.browser;
    let k = &app.keys;
    c.rounded(Rect::new(34., 34., 956., 652.), 14., BLACK.with_alpha(0.75));
    text(
        c,
        tr("Server filters", "Фильтры серверов"),
        62.,
        88.,
        32,
        WHITE,
    );
    if button(
        k,
        c,
        Rect::new(782., 54., 178., 42.),
        tr("Back   Esc", "Назад   Esc"),
        mouse,
        false,
    ) || k.pressed(KeyCode::Escape)
        || k.enter()
    {
        b.filter_field = None;
        app.selected = false;
        return;
    }
    if k.pressed(KeyCode::Tab) {
        field = (field + 1) % 4;
    }
    let mut changed = false;
    let f = &mut b.filters;
    for (i, (label, hint, value)) in [
        (
            tr(
                "Server, map, player or clan",
                "Сервер, карта, игрок или клан",
            ),
            "Novice; \"Tutorial\"",
            &mut f.br_filter_string,
        ),
        (
            tr(
                "Exclude server, map or mode",
                "Исключить сервер, карту или режим",
            ),
            "Block; DM",
            &mut f.br_exclude_string,
        ),
        (
            tr("Game type", "Режим игры"),
            "DDRace",
            &mut f.br_filter_gametype,
        ),
        (
            tr("Server address", "Адрес сервера"),
            "127.0.0.1",
            &mut f.br_filter_serveraddress,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 148. + i as f32 * 95.;
        text(c, label, 64., y - 10., 17, WHITE);
        let r = Rect::new(62., y, 431., 44.);
        let hot = r.contains(mouse);
        if hot && k.clicked() {
            field = i;
        }
        let active = field == i;
        c.rounded(
            r,
            6.,
            WHITE.with_alpha(if active {
                0.24
            } else if hot {
                0.17
            } else {
                0.1
            }),
        );
        if active {
            let old = value.clone();
            k.edit(value, 127, &mut app.selected);
            changed |= *value != old;
            c.draw_rectangle(r.x + 5., r.y + r.h - 2., r.w - 10., 2., MINT);
        }
        let line = edit_tail(c, value, 392., 18);
        let width = c.width(line, 18);
        if active && app.selected {
            c.draw_rectangle(76., y + 10., width, 24., BLUE);
        }
        if value.is_empty() {
            text(c, hint, 79., y + 29., 18, MUTED.with_alpha(0.7));
        } else {
            text(c, line, 76., y + 29., 18, WHITE);
        }
        if active {
            c.draw_rectangle(76. + width, y + 11., 1.5, 23., WHITE);
        }
    }
    b.filter_field = Some(field);
    text(
        c,
        tr(
            "Separate alternatives with ; and quote exact matches.",
            "Варианты через «;», точное совпадение в кавычках.",
        ),
        63.,
        498.,
        15,
        MUTED,
    );
    let ranks = b.ranks.enabled;
    let mut toggle_ranks = false;
    if !b.lan {
        let caption = tr(
            "Finishes · send name to info.ddnet.org",
            "Финиши · отправить ник на info.ddnet.org",
        );
        let r = Rect::new(62., 510., 431., 34.);
        toggle_ranks = r.contains(mouse) && k.clicked();
        c.rounded(
            r,
            5.,
            WHITE.with_alpha(if r.contains(mouse) { 0.2 } else { 0.08 }),
        );
        checkbox(c, vec2(81., 527.), 8., ranks);
        text(c, caption, 98., 533., 16, WHITE);
        if ranks {
            let sub = Rect::new(62., 549., 249., 31.);
            if sub.contains(mouse) && k.clicked() {
                f.br_filter_unfinished_map ^= true;
                changed = true;
            }
            c.rounded(
                sub,
                5.,
                WHITE.with_alpha(if sub.contains(mouse) { 0.2 } else { 0.08 }),
            );
            checkbox(c, vec2(81., 564.), 8., f.br_filter_unfinished_map);
            text(
                c,
                tr("Unfinished maps only", "Только непройденные"),
                98.,
                570.,
                15,
                WHITE,
            );
            let value = if b.ranks.loading() {
                tr("Loading…", "Загрузка…").into()
            } else if b.ranks.failed {
                tr("Unavailable", "Нет данных").into()
            } else if let Some(n) = b.ranks.points() {
                format!("{n} {}", tr("points", "очк."))
            } else {
                String::new()
            };
            text(c, &value, 329., 570., 16, MINT);
        }
    }
    let code = f.br_filter_country_index;
    for (i, (label, value)) in [
        (
            tr("Hide empty servers", "Скрыть пустые серверы"),
            &mut f.br_filter_empty,
        ),
        (
            tr("Hide full servers", "Скрыть заполненные серверы"),
            &mut f.br_filter_full,
        ),
        (tr("No password", "Без пароля"), &mut f.br_filter_pw),
        (
            tr("No login required", "Без входа в аккаунт"),
            &mut f.br_filter_login,
        ),
        (
            tr("Friends only", "Только с друзьями"),
            &mut f.br_filter_friends,
        ),
        (
            tr("Exclude spectators from counts", "Не считать зрителей"),
            &mut f.br_filter_spectators,
        ),
        (
            tr("Ignore connecting players", "Не считать подключающихся"),
            &mut f.br_filter_connecting_players,
        ),
        (
            tr("Exact game type", "Точное название режима"),
            &mut f.br_filter_gametype_strict,
        ),
        (
            tr("Player country", "Страна игрока"),
            &mut f.br_filter_country,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 117. + i as f32 * 50.;
        let r = Rect::new(530., y, if i == 8 { 270. } else { 430. }, 43.);
        let hot = r.contains(mouse);
        if hot && k.clicked() {
            *value = !*value;
            changed = true;
        }
        c.rounded(r, 6., WHITE.with_alpha(if hot { 0.18 } else { 0.058 }));
        checkbox(c, vec2(554., y + 21.5), 10., *value);
        text(c, label, 579., y + 28., 17, WHITE);
    }
    let flag = Rect::new(808., 517., 152., 43.);
    let hot = flag.contains(mouse);
    c.rounded(flag, 6., WHITE.with_alpha(if hot { 0.31 } else { 0.15 }));
    renderer.flags.draw(c, code, vec2(849., 538.5), 68.);
    center(c, &code.to_string(), 921., 545., 17, WHITE);
    if hot && k.clicked() {
        app.flag_picker = Some(country::Picker::browser(&renderer.flags, code));
    }
    if toggle_ranks {
        b.indicate_finished(!ranks);
    } else if changed {
        b.search();
    }
    c.draw_rectangle(62., 588., 898., 1., WHITE.with_alpha(0.19));
    text(
        c,
        &format!(
            "{}   {} / {}",
            tr("Servers", "Серверы"),
            b.filtered.len(),
            b.entries.len()
        ),
        63.,
        639.,
        20,
        MINT,
    );
    if button(
        k,
        c,
        Rect::new(530., 609., 205., 45.),
        tr("Reset all filters", "Сбросить всё"),
        mouse,
        false,
    ) {
        b.reset_filters();
    }
    if button(
        k,
        c,
        Rect::new(745., 609., 215., 45.),
        tr("Show   Enter", "Показать   Enter"),
        mouse,
        true,
    ) {
        b.filter_field = None;
        app.selected = false;
    }
}
