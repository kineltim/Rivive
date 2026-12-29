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
            logo: c.png(include_bytes!("../../assets/rivive-banner.png"))?,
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
        let alpha = ((at.elapsed().as_secs_f32() - 0.75) / 0.25).clamp(0., 1.);
        if alpha == 0. {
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
        let edge = (360. * c.size.x / c.size.y).max(512.) - 6.;
        let name = fit(c, name, edge * 2. - 12., 17);
        let w = (c.width(&name, 17) + 12.).min(edge * 2.);
        let x = 512. + (mouse.x - 512. - w * 0.5).clamp(-edge, edge - w);
        c.rounded(
            Rect::new(x, 46.8, w, 28.8),
            6.,
            Color([0.2, 0.2, 0.2, 0.8 * alpha]),
        );
        c.outlined(&name, x + 6., 69.6, 17, WHITE.with_alpha(alpha));
    }
    pub(super) fn menu_bar(&self, app: &mut App, mouse: Vec2) -> bool {
        let online = app.client.is_some();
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
            let browser_tab = (1..=3).contains(&i) || i >= 8;
            let r = if online {
                if !browser_tab {
                    continue;
                }
                Rect::new(x - 52., 40., width, browser::PAUSE_TABS)
            } else {
                Rect::new(x, 12., width, 28.)
            };
            let hot = r.contains(mouse);
            if hot && !online {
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
                browser_tab && page == app.browser.page()
            };
            self.canvas.rounded_corners(
                r,
                12.,
                if i == 0 && app.options.ui_unread_news != 0 {
                    Color::from_hex(0x00ff00).with_alpha(if hot { 0.5 } else { 0.25 })
                } else if online {
                    if hot && !active {
                        WHITE.with_alpha(0.75)
                    } else {
                        app.hud.menu_color(active)
                    }
                } else {
                    BLACK.with_alpha(if active {
                        0.5
                    } else if hot {
                        0.38
                    } else {
                        0.25
                    })
                },
                [!online, !online, false, false],
            );
            let p = vec2(r.x + width * 0.5, r.y + r.h * 0.5);
            if i >= 8 {
                let groups = &app.browser.groups;
                if !groups.icons.draw(
                    &self.canvas,
                    &groups.favorites[i - 8],
                    p,
                    hot || active,
                    44.,
                ) {
                    center(&self.canvas, "…", p.x, p.y + 4., 20, WHITE);
                }
            } else {
                icon(&self.canvas, glyph, p);
            }
            if hot && app.keys.clicked() {
                if online {
                    if !active {
                        app.browser.clear_focus();
                        app.browser.set_page(page, true);
                    }
                    return false;
                }
                if active || !app.commit_profile() {
                    return true;
                }
                app.start_settings = false;
                app.news_scroll = None;
                app.library = None;
                app.browsing = false;
                app.browser.clear_focus();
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
        // The banner GIF has 30 frames at 20 ms. Only the gear changes;
        // the last atlas row holds the static lettering.
        let frame = (c.start.elapsed().as_millis() / 20 % 30) as u32;
        let gear = Rect::new(
            (frame % 6 * 208) as f32,
            (frame / 6 * 208) as f32,
            208.,
            208.,
        );
        let letters = Rect::new(0., 1040., 512., 208.);
        for (dy, tint) in [(2., BLACK.with_alpha(0.55)), (0., WHITE)] {
            for (src, x) in [(gear, -256.), (letters, 104.)] {
                c.sprite(
                    &self.start_art.logo,
                    src,
                    vec2(512. + x * 0.6, 133.8 + dy),
                    vec2(src.w, src.h) * 0.6,
                    0.,
                    false,
                    tint,
                );
            }
        }
        let shortcut = |key| {
            app.keys.pressed(key)
                && !app.keys.ctrl_pressed(key)
                && !app.keys.shift_pressed(key)
                && !app.keys.alt_pressed(key)
        };
        let edge = (360. * c.size.x / c.size.y).max(512.);
        let version = tr(
            concat!("Rivive ", env!("CARGO_PKG_VERSION"), " (Alpha)"),
            concat!("Rivive ", env!("CARGO_PKG_VERSION"), " (альфа-тест)"),
        );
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
                && (hot && app.keys.clicked() || i == 0 && shortcut(KeyCode::KeyN))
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
        let mut clicked = None;
        for (i, label) in [
            app.locale.in_context("Start menu")("Play", "Играть"),
            tr("Demos", "Демо"),
            tr("Editor", "Редактор"),
            tr("Run server", "Запустить сервер"),
            tr("Settings", "Настройки"),
            tr("Quit", "Выход"),
        ]
        .into_iter()
        .enumerate()
        {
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
        if app.keys.pressed(KeyCode::Escape) {
            app.confirm_switch(confirmation::Request::Quit);
            return true;
        }
        if clicked == Some(5) || shortcut(KeyCode::KeyQ) {
            return false;
        }
        if clicked == Some(4) || shortcut(KeyCode::KeyS) {
            app.open_settings();
            return true;
        }
        if clicked == Some(0) || shortcut(KeyCode::KeyP) || app.keys.enter() {
            app.browsing = true;
            if app.browser.entries.is_empty() {
                app.browser.refresh();
            } else {
                app.browser.probe_favorites();
            }
            return true;
        }
        if clicked == Some(1) || shortcut(KeyCode::KeyD) {
            app.library = Some(super::library::Library::open());
        }
        if clicked == Some(2) || shortcut(KeyCode::KeyE) {
            if let Err(e) = app.editor_command("editor", "") {
                app.error = e.to_string();
            }
            return true;
        }
        if clicked == Some(3) || shortcut(KeyCode::KeyR) {
            if let Err(e) = app.toggle_menu_server() {
                app.error = e.to_string();
            }
        } else if (clicked == Some(6) || shortcut(KeyCode::KeyJ)) && app.menu_server.is_some() {
            app.join_menu_server();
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
        true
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
        if app.keys.confirmation.is_some() || app.keys.console_open || app.keys.game_menu {
            if app.keys.console_open
                && !app.browsing
                && !app.start_settings
                && app.library.is_none()
                && app.news_scroll.is_none()
                && app.pending.is_none()
            {
                self.canvas.menu_layout(app.keys.cursor);
                self.start_menu(app, Vec2::splat(-2000.));
            }
            return true;
        }
        let mouse = self.canvas.menu_layout(app.keys.cursor);
        let canvas = &self.canvas;
        let tr = language(app.locale);
        if app.local.is_some() {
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
        if app.keys.clicked() || app.keys.pressed(KeyCode::Tab) {
            app.selected = false;
        }
        if app.start_settings {
            app.settings_menu(self, mouse);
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
    app.keys.scroll_ms = app.options.ui_smooth_scroll_time;
    if app.browser.pages.contacts.confirm.is_some() {
        friends::confirm_remove(renderer, app, mouse);
        return;
    }
    if app.flag_picker.is_some() {
        browser_page(renderer, app, Vec2::splat(-10000.));
        if let Some(mut picker) = app.flag_picker.take() {
            if picker.show(app, renderer, mouse) {
                app.flag_picker = Some(picker);
            } else {
                app.keys.reset();
            }
        }
    } else {
        browser_page(renderer, app, mouse);
    }
}

fn browser_page(renderer: &Renderer, app: &mut App, mouse: Vec2) {
    let active = app.flag_picker.is_none();
    let tabs = if app.client.is_some() {
        browser::PAUSE_TABS
    } else {
        0.
    };
    app.browser.tab_height = tabs;
    if renderer.menu_bar(app, mouse) {
        return;
    }
    let canvas = &renderer.canvas;
    let tr = language(app.locale);
    let b = &mut app.browser;
    b.poll();
    b.update_ranks(app.config.player_name());
    b.groups.icons.upload(canvas);
    use super::browser::SERVER_LINE;
    if active {
        server_list::keyboard(b, &app.keys, &mut app.selected);
        if app.keys.ctrl_pressed(KeyCode::KeyC) && !app.selected {
            b.copy_selected(app.keys.shift_pressed(KeyCode::KeyC));
        }
        if b.input.is_none()
            || app.keys.alt_pressed(KeyCode::ArrowLeft)
            || app.keys.alt_pressed(KeyCode::ArrowRight)
        {
            let step = isize::from(app.keys.pressed(KeyCode::ArrowRight))
                - isize::from(app.keys.pressed(KeyCode::ArrowLeft));
            if step != 0 {
                b.cycle_page(step);
            }
        }
        if app.keys.pressed(KeyCode::F3) {
            b.set_page(if b.favorites_only { 6 } else { 8 }, true);
        }
        if app.keys.pressed(KeyCode::F5) || app.keys.ctrl_pressed(KeyCode::KeyR) {
            b.refresh();
        }
        if app.keys.pressed(KeyCode::Escape) {
            b.cancel_probes();
            b.clear_focus();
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
    }
    let edge = (360. * canvas.size.x / canvas.size.y).max(512.) - 12.;
    canvas.rounded_corners(
        Rect::new(512. - edge, 40. + tabs, edge * 2., 668. - tabs),
        12.,
        if app.client.is_some() {
            app.hud.menu_color(true)
        } else {
            BLACK.with_alpha(0.5)
        },
        [false, false, true, true],
    );
    let left = 512. - edge + 12.;
    let right = 512. + edge - 264.;
    let width = right - left;
    canvas.rounded(
        Rect::new(left, 52. + tabs, width, 565. - tabs),
        5.,
        BLACK.with_alpha(0.15),
    );
    if server_list::controls(renderer, app, mouse, left, right) {
        return;
    }
    let b = &mut app.browser;
    use super::browser::Sort;
    use server_list::{Columns, midpoint};
    let cols = Columns::new(left, right, tabs);
    canvas.rounded(
        Rect::new(left, cols.name.y, width, 20.),
        4.,
        WHITE.with_alpha(0.25),
    );
    for (rect, label, sort) in [
        (cols.star, "\u{f005}", Sort::Favorites),
        (cols.country, "", Sort::Country),
        (cols.name, tr("Name", "Имя"), Sort::Name),
        (cols.mode, tr("Type", "Тип"), Sort::Mode),
        (cols.map, tr("Map", "Карта"), Sort::Map),
        (cols.friends, "\u{f004}", Sort::Friends),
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
        canvas.outlined(&label, x, rect.y + 16., size, WHITE);
    }
    let delta = isize::from(app.keys.pressed(KeyCode::ArrowDown))
        - isize::from(app.keys.pressed(KeyCode::ArrowUp))
        + (scroll::page_step(&app.keys) * 3.) as isize;
    let before = b.selected;
    if active && delta != 0 {
        b.select(delta);
    } else if active && b.input.is_none() && app.keys.pressed(KeyCode::Home) {
        b.select(isize::MIN);
    } else if active && b.input.is_none() && app.keys.pressed(KeyCode::End) {
        b.select(isize::MAX);
    }
    if b.selected != before && b.pages.toolbox == 1 {
        b.pages.side_scroll = Default::default();
    }

    let mut list = Rect::new(left, 73.2 + tabs, width, b.list_height());
    if b.filtered.is_empty() && server_list::empty_list(app, canvas, list, mouse) {
        return;
    }
    let b = &mut app.browser;
    let mut choose = false;
    let mut favorite = None;
    if active && app.keys.ctrl_pressed(KeyCode::KeyD) {
        favorite = b.selected_id();
    }
    let offset = b.servers.list(
        canvas,
        &app.keys,
        mouse,
        &mut list,
        b.filtered.len() as f32 * SERVER_LINE,
        3. * SERVER_LINE,
    );
    let first = (offset / SERVER_LINE).floor() as usize;
    canvas.menu_clip(Some(list));
    let rows = (list.h / SERVER_LINE).ceil() as usize;
    for (i, &id) in b.filtered.iter().skip(first).take(rows + 1).enumerate() {
        let s = &b.entries[id];
        let index = first + i;
        let y = list.y + index as f32 * SERVER_LINE - offset;
        let row = Rect::new(left, y, list.w, SERVER_LINE);
        let hover = list.contains(mouse) && row.contains(mouse);
        let star_hover = hover && (cols.star.x..cols.country.x).contains(&mouse.x);
        if star_hover && app.keys.clicked() {
            favorite = Some(id);
        } else if hover && app.keys.clicked() {
            let endpoint = s.endpoint();
            choose = Some(index) == b.selected
                && b.last_click.as_ref().is_some_and(|(prev, t)| {
                    *prev == endpoint && t.elapsed() < std::time::Duration::from_millis(450)
                });
            b.last_click = (!choose).then(|| (endpoint, std::time::Instant::now()));
            if b.pages.toolbox == 1 && Some(index) != b.selected {
                b.pages.side_scroll = Default::default();
            }
            b.selected = Some(index);
            b.input = None;
            b.host = s.endpoint();
        }
        let active = Some(index) == b.selected;
        if active || hover {
            canvas.rounded(row, 4., WHITE.with_alpha(if active { 0.5 } else { 0.25 }));
        }
        let starred = s.starred(&b.favorites);
        if starred || star_hover {
            Icon::Star.draw(
                canvas,
                vec2(midpoint(cols.star), y + 10.),
                16,
                if starred {
                    Color::from_hex(0xffd94d)
                } else {
                    MUTED
                },
            );
        }
        if s.locked || s.login {
            let icon = if s.locked { Icon::Lock } else { Icon::Key };
            icon.draw(canvas, vec2(left + 13.2, y + 10.), 16, MUTED);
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
        server_list::marked_text(
            canvas,
            &s.name,
            s.hits.name.clone(),
            vec2(cols.name.x, y + 15.),
            cols.name.w - 3.,
            15,
            WHITE,
        );
        if friends > 0 {
            Icon::Friends.draw(
                canvas,
                vec2(midpoint(cols.friends), y + 10.),
                16,
                Color::from_hex(0xef6666),
            );
            if friends > 1 {
                center(
                    canvas,
                    &friends.to_string(),
                    midpoint(cols.friends),
                    y + 14.,
                    11,
                    Color::from_hex(0xefcccc),
                );
            }
        }
        let finished = !b.lan && b.ranks.finished(&s.group.id, &s.map);
        if finished {
            Icon::Finish.draw(canvas, vec2(cols.map.x + 15., y + 10.), 15, WHITE);
        }
        let map_left = cols.map.x + SERVER_LINE + 4.8;
        server_list::marked_text(
            canvas,
            &s.map,
            s.hits.map.clone(),
            vec2(map_left, y + 15.),
            cols.friends.x - 2. - map_left,
            15,
            WHITE,
        );
        text(
            canvas,
            &fit(canvas, &s.mode, cols.mode.w - 5., 15),
            cols.mode.x + 3.,
            y + 15.,
            15,
            if app.options.ui_colorize_gametype != 0 {
                s.mode_color
            } else {
                WHITE
            },
        );
        let latency = s.ping_label();
        let tint = app.hud.browser_ping(s.ping);
        let players = format!("{}/{}", b.filters.count(s), b.filters.slots(s).1);
        let color = if s.hits.player {
            server_list::HIGHLIGHT
        } else {
            WHITE
        };
        canvas.outlined(
            &latency,
            cols.ping.x + cols.ping.w - 5. - canvas.width(&latency, 15),
            y + 15.,
            15,
            tint,
        );
        canvas.outlined(
            &players,
            cols.players.x + cols.players.w - canvas.width(&players, 15),
            y + 15.,
            15,
            color,
        );
    }
    canvas.menu_clip(None);
    if let Some(id) = favorite {
        b.favorite(id);
    }
    if let Some(id) = b.selected_id().filter(|&id| b.entries[id].dual()) {
        let seven = b.entries[id].sixup;
        if button(
            &app.keys,
            canvas,
            Rect::new(left + 421., 672., 56., 24.),
            if seven { "0.7" } else { "0.6" },
            mouse,
            seven,
        ) || active && app.keys.ctrl_pressed(KeyCode::KeyP)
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
    } else if !b.status.is_empty() && !(b.lan && b.status == "Loading servers…") {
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
        let count = if players == 1 {
            tr("%d player", "%d игрок")
        } else {
            tr("%d players", "%d игроков")
        };
        let total = if b.unfiltered_count == 1 {
            tr("%d of %d server", "%d из %d сервера")
        } else {
            tr("%d of %d servers", "%d из %d серверов")
        };
        let counts = [
            count.replace("%d", &players.to_string()),
            total
                .replacen("%d", &b.filtered.len().to_string(), 1)
                .replace("%d", &b.unfiltered_count.to_string()),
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
    if choose && let Some(id) = b.selected_id() {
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
