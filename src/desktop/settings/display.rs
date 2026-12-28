//! Window sizes are physical pixels. Borderless fullscreen uses the selected
//! display's desktop mode, so changing a window preset never changes its Hz.
use super::*;
use crate::desktop::vulkan::Backend;
use winit::{
    dpi::PhysicalSize,
    monitor::{MonitorHandle, VideoModeHandle},
    window::{Fullscreen, Window},
};

// These entries launch the Windows binary, so never persist them as a native
// backend or use them in the Linux adapter fallback list.
#[cfg(target_os = "linux")]
const WINE_RENDERERS: &[&str] = &["DirectX 11 (Wine)", "DirectX 12 (Wine)"];
#[cfg(not(target_os = "linux"))]
const WINE_RENDERERS: &[&str] = &[];

#[cfg(target_os = "linux")]
#[derive(Default)]
struct Wine {
    selected: Option<usize>,
    process: Option<std::process::Child>,
    error: Option<&'static str>,
}

#[cfg(target_os = "linux")]
impl Wine {
    fn launch(&mut self, index: usize, ru: bool) {
        let tr = language(ru);
        let Ok(exe) = std::env::current_exe() else {
            self.error = Some(tr("Cannot locate Rivive", "Не найден каталог Rivive"));
            return;
        };
        let dir = exe.with_file_name("windows");
        if !dir.join("rivive.exe").is_file() {
            self.error = Some(tr(
                "Missing windows/rivive.exe",
                "Нет файла windows/rivive.exe",
            ));
            return;
        }
        if index == 0
            && !["libEGL.dll", "libGLESv2.dll"]
                .iter()
                .all(|dll| dir.join("angle").join(dll).is_file())
        {
            self.error = Some(tr(
                "Missing DLLs in windows/angle",
                "Нет DLL в windows/angle",
            ));
            return;
        }
        let mut wine = std::process::Command::new("wine");
        if index == 1 && dir.join("d3dcompiler_47.dll").is_file() {
            let mut overrides = std::env::var_os("WINEDLLOVERRIDES").unwrap_or_default();
            if !overrides.is_empty() {
                overrides.push(";");
            }
            overrides.push("d3dcompiler_47=n,b");
            wine.env("WINEDLLOVERRIDES", overrides);
        }
        match wine
            .current_dir(dir)
            .arg("./rivive.exe")
            .env("RIVIVE_BACKEND", ["dx11", "dx12"][index])
            .env("RIVIVE_REQUIRE_BACKEND", "1")
            .env("RIVIVE_WINE", "1")
            .spawn()
        {
            Ok(child) => {
                self.process = Some(child);
                self.error = None;
            }
            Err(e) => {
                eprintln!("Wine: {e}");
                self.error = Some(tr("Could not start Wine", "Не удалось запустить Wine"));
            }
        }
    }
}

#[derive(Default)]
pub(in crate::desktop) struct Display {
    monitors: Vec<MonitorHandle>,
    sizes: Vec<(u32, u32)>,
    pending: usize,
    pub(in crate::desktop) preferred: Option<(u32, u32)>,
    applied: Option<[i32; 7]>,
    modes: Vec<[u32; 3]>,
    desktop: Option<(MonitorHandle, PhysicalSize<u32>, u32)>,
    exclusive_hz: Option<u32>,
    pending_mode: usize,
    last_fullscreen: i32,
    pub(in crate::desktop) wayland: bool,
    pub(in crate::desktop) gpu_name: String,
    pub(in crate::desktop) backend: Backend,
    pub(in crate::desktop) active_backend: Backend,
    pub(in crate::desktop) startup_backend: Backend,
    pub(in crate::desktop) startup_samples: i32,
    pub(in crate::desktop) startup_gpu: String,
    pub(in crate::desktop) active_gpu: String,
    pub(in crate::desktop) adapters: Vec<String>,
    warning: String,
    resize: bool,
    scanned: Option<Instant>,
    #[cfg(target_os = "linux")]
    wine: Wine,
}

fn presets(max: (u32, u32), extra: impl Iterator<Item = (u32, u32)>) -> Vec<(u32, u32)> {
    let mut list = vec![
        (640, 480),
        (800, 600),
        (960, 540),
        (1024, 720),
        (1024, 768),
        (1152, 720),
        (1280, 720),
        (1280, 800),
        (1280, 960),
        (1366, 768),
        (1440, 900),
        (1600, 900),
        (1680, 1050),
        (1920, 1080),
        (1920, 1200),
        (2560, 1440),
        (3440, 1440),
        (3840, 2160),
    ];
    list.extend(extra);
    list.push(max);
    list.retain(|&(w, h)| (480..=max.0).contains(&w) && (320..=max.1).contains(&h));
    list.sort_unstable();
    list.dedup();
    list
}

// The extended list is a set of sizes, not a claim about monitor support.
// The menu fills the zero rate with the configured or desktop rate.
const ALL_SIZES: &[[u32; 3]] = &[
    [8192, 4320, 0],
    [7680, 4320, 0],
    [5120, 2880, 0],
    [4096, 2160, 0],
    [3840, 2160, 0],
    [2560, 1440, 0],
    [2048, 1536, 0],
    [1920, 2400, 0],
    [1920, 1440, 0],
    [1920, 1200, 0],
    [1920, 1080, 0],
    [1856, 1392, 0],
    [1800, 1440, 0],
    [1792, 1344, 0],
    [1680, 1050, 0],
    [1600, 1200, 0],
    [1600, 1000, 0],
    [1440, 1050, 0],
    [1440, 900, 0],
    [1400, 1050, 0],
    [1368, 768, 0],
    [1280, 1024, 0],
    [1280, 960, 0],
    [1280, 800, 0],
    [1280, 768, 0],
    [1152, 864, 0],
    [1024, 768, 0],
    [1024, 600, 0],
    [800, 600, 0],
    [768, 576, 0],
    [720, 400, 0],
    [640, 480, 0],
    [400, 300, 0],
    [320, 240, 0],
];

fn fits_window([w, h, _]: [u32; 3], desktop: PhysicalSize<u32>) -> bool {
    (480..=desktop.width).contains(&w) && (320..=desktop.height).contains(&h)
}

fn mode_key(mode: &VideoModeHandle) -> [u32; 3] {
    let size = mode.size();
    [
        size.width,
        size.height,
        (mode.refresh_rate_millihertz() + 500) / 1000,
    ]
}
fn mode_text([w, h, hz]: [u32; 3]) -> String {
    format!("{w} × {h}  ·  {hz} Hz")
}
fn resolution([w, h, hz]: [u32; 3]) -> String {
    let (mut a, mut b) = (w, h);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let gcd = a.max(1);
    format!("{w}x{h} @{hz}hz ({}:{})", w / gcd, h / gcd)
}
impl Display {
    pub(in crate::desktop) fn mode_list(&self) -> impl Iterator<Item = String> + '_ {
        self.modes.iter().copied().map(mode_text)
    }
}
impl App {
    pub(super) fn graphics_page(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        if self.keys.pressed(KeyCode::PageDown) && self.settings.sub == 0 {
            self.settings.sub = 1;
            self.settings.video_menu = None;
            self.keys.reset();
        } else if self.keys.pressed(KeyCode::PageUp) && self.settings.page == 0 {
            self.settings.sub = 0;
        }
        if self.settings.sub == 1 {
            self.option_page(r, m, 6);
            return;
        }
        let c = &r.canvas;
        let tr = language(self.ru);
        let width = (right - left) * 0.435;
        let items = rows(self, 6, 0);
        let menu = self.settings.video_menu;
        let pointer = if menu.is_some() {
            Vec2::splat(-1000.)
        } else {
            m
        };
        let click = self.keys.clicked();
        for (key, y, label) in [
            (
                "gfx_vsync",
                91.,
                tr(
                    "V-Sync (may cause delay)",
                    "Вертикальная синхронизация (задержка)",
                ),
            ),
            (
                "gfx_high_detail",
                139.,
                tr("High Detail", "Высокая детализация"),
            ),
            ("cl_showfps", 163., tr("Show FPS", "Показывать FPS")),
            (
                "gfx_refresh_rate",
                187.,
                tr("Refresh Rate", "Частота кадров"),
            ),
            ("ui_color", 214., tr("UI Color", "Цвет меню")),
        ] {
            let row = items.iter().find(|row| row.key == key).unwrap();
            self.appearance_row(c, pointer, row, Rect::new(left, y, width, 24.), label);
        }
        let fsaa = Rect::new(left, 115., width, 24.);
        let samples = self.options.gfx_fsaa_samples;
        appearance::check(
            c,
            fsaa,
            tr(
                "FSAA samples (may cause delay)",
                "Сглаживание FSAA (задержка)",
            ),
            false,
            fsaa.contains(pointer),
        );
        let count = samples.to_string();
        c.outlined(
            &count,
            left + 12. - c.width(&count, 14) / 2.,
            132.,
            14,
            WHITE,
        );
        if fsaa.contains(pointer) {
            let steps = [0, 2, 4, 8, 16, 32, 64];
            if click {
                self.set_row(
                    "gfx_fsaa_samples",
                    steps.into_iter().find(|&n| n > samples).unwrap_or(0),
                );
            } else if self.keys.button_pressed(winit::event::MouseButton::Right) {
                self.set_row(
                    "gfx_fsaa_samples",
                    steps.into_iter().rev().find(|&n| n < samples).unwrap_or(64),
                );
            }
        }
        let heading = tr("Renderer", "Рендерер");
        c.outlined(
            heading,
            left + (width - c.width(heading, 19)) / 2.,
            277.,
            19,
            WHITE,
        );
        let labels = [
            tr("Windowed", "Оконный"),
            tr("Windowed borderless", "Оконный без рамки"),
            tr("Windowed fullscreen", "Развёрнутое окно"),
            tr("Desktop fullscreen", "На весь рабочий стол"),
            tr("Fullscreen", "Полноэкранный"),
        ];
        let current = match self.options.gfx_fullscreen {
            1 => 4,
            2 => 3,
            3 => 2,
            _ => usize::from(self.options.gfx_borderless != 0),
        };
        let default_label = format!(
            "{} - {}",
            Backend::default().name,
            tr("default", "по умолчанию")
        );
        let backend_label = |backend: Backend| {
            if backend == Backend::default() {
                default_label.as_str()
            } else {
                backend.name
            }
        };
        let renderer = backend_label(self.display.backend);
        #[cfg(target_os = "linux")]
        let wine = self.display.wine.selected;
        #[cfg(not(target_os = "linux"))]
        let wine: Option<usize> = None;
        let renderer = wine.map_or(renderer, |index| WINE_RENDERERS[index]);
        // The adapter list starts with "auto" and belongs to the active API.
        let show_gpu = wine.is_none()
            && self.display.adapters.len() > 2
            && self.display.backend == self.display.active_backend;
        let selected_backend = Backend::ALL
            .iter()
            .position(|b| *b == self.display.backend)
            .unwrap_or_default();
        let selected_backend = wine.map_or(selected_backend, |index| Backend::ALL.len() + index);
        let selected_gpu = self
            .display
            .adapters
            .iter()
            .position(|name| name == &self.display.gpu_name)
            .unwrap_or_default();
        let gpu_label = if selected_gpu == 0 {
            tr("Automatic", "Автоматически")
        } else {
            self.display.gpu_name.as_str()
        };
        let gpu_label = fit(c, gpu_label, width - 52., 16);
        for (i, (y, label)) in [
            (64., labels[current]),
            (284., renderer),
            (362., gpu_label.as_str()),
        ]
        .into_iter()
        .enumerate()
        {
            if i == 2 && !show_gpu {
                continue;
            }
            let b = Rect::new(left, y, width, 24.);
            c.rounded(
                b,
                5.,
                WHITE.with_alpha(if b.contains(pointer) { 0.75 } else { 0.5 }),
            );
            c.outlined(
                label,
                left + (width - c.width(label, 16)) / 2. - 12.,
                y + 18.,
                16,
                WHITE,
            );
            ui::Icon::Dropdown.draw(c, vec2(left + width - 13., y + 12.), 12, WHITE);
            if click && b.contains(pointer) {
                self.settings.video_menu = Some((i, [current, selected_backend, selected_gpu][i]));
            }
        }
        #[cfg(target_os = "linux")]
        if let Some(index) = wine {
            let state = &mut self.display.wine;
            let running = state.process.is_some();
            let label = if running {
                tr("Windows client running", "Windows-клиент запущен")
            } else {
                tr("Launch in a separate window", "Запустить в отдельном окне")
            };
            if appearance::small_button(c, Rect::new(left, 320., width, 26.), label, pointer)
                && click
                && !running
            {
                state.launch(index, self.ru);
            }
            let hint = state.error.unwrap_or(tr(
                "Uses the Windows profile",
                "Используется профиль Windows",
            ));
            c.outlined(
                &fit(c, hint, width - 8., 14),
                left + 4.,
                367.,
                14,
                if state.error.is_some() { PINK } else { MUTED },
            );
        }
        if show_gpu {
            let heading = tr("Graphics card", "Видеокарта");
            c.outlined(
                heading,
                left + (width - c.width(heading, 19)) / 2.,
                355.,
                19,
                WHITE,
            );
        }
        let status = format!(
            "{}: {}  /  {}  /  {}x MSAA",
            tr("Active", "Сейчас"),
            self.display.active_backend.name,
            c.gpu.presentation(),
            c.gpu.samples
        );
        let status_y = if menu.is_some_and(|(i, _)| i == 1) && !WINE_RENDERERS.is_empty() {
            452.
        } else {
            414.
        };
        c.outlined(
            &fit(c, &status, width - 8., 14),
            left + 4.,
            status_y,
            14,
            MUTED,
        );
        if self.keys.camera.gfx_vsync == 0 && c.gpu.presentation() == "FIFO" {
            c.outlined(
                tr(
                    "Driver only offers synchronized output",
                    "Драйвер поддерживает только синхронный вывод",
                ),
                left + 4.,
                status_y + 20.,
                14,
                PINK,
            );
        } else if self.display.startup_backend != self.display.active_backend {
            c.outlined(
                if std::env::var_os("RIVIVE_BACKEND").is_some() {
                    tr(
                        "Renderer set via RIVIVE_BACKEND",
                        "Рендерер задан через RIVIVE_BACKEND",
                    )
                } else {
                    tr("Using fallback renderer", "Используется резервный рендерер")
                },
                left + 4.,
                status_y + 20.,
                14,
                PINK,
            );
        } else {
            c.outlined(
                &fit(c, &self.display.active_gpu, width - 8., 14),
                left + 4.,
                status_y + 20.,
                14,
                MUTED,
            );
        }
        let restart = self.display.backend != self.display.startup_backend
            || samples != self.display.startup_samples
            || self.display.gpu_name != self.display.startup_gpu;
        if restart {
            let b = Rect::new(right - 150., 660., 150., 24.);
            if self.options.cl_save_settings == 0 {
                c.outlined(
                    tr("Settings saving disabled", "Сохранение настроек отключено"),
                    left + 4.,
                    678.,
                    15,
                    PINK,
                );
            } else {
                let warning = tr(
                    "You must restart the game for all settings to take effect.",
                    "Чтобы все настройки вступили в силу, перезапустите игру.",
                );
                c.outlined(
                    &fit(c, warning, b.x - left - 12., 17),
                    left,
                    678.,
                    17,
                    WHITE,
                );
                if appearance::small_button(c, b, tr("Restart", "Перезапустить"), pointer) && click
                {
                    self.console.restart = true;
                    self.console.quit = true;
                }
            }
        }
        let x = left + width + 12.;
        let w = right - x;
        let hz = self
            .display
            .exclusive_hz
            .unwrap_or_else(|| self.display.desktop.as_ref().map_or(60, |d| d.2));
        let size = self.keys.size;
        let title = format!(
            "{}: {}",
            tr("Current", "Текущий"),
            resolution([size.x as u32, size.y as u32, hz])
        );
        c.outlined(&title, x + (w - c.width(&title, 15)) / 2., 84., 15, WHITE);
        let grid = Rect::new(x, 94., w, if restart { 554. } else { 590. });
        c.rounded(grid, 6., BLACK.with_alpha(0.15));
        let d = &mut self.display;
        let fallback;
        let modes = if self.options.gfx_display_all_video_modes != 0 {
            ALL_SIZES
        } else if d.modes.is_empty() {
            fallback = d
                .desktop
                .as_ref()
                .map(|(_, size, hz)| [size.width, size.height, *hz]);
            fallback.as_slice()
        } else {
            &d.modes
        };
        let visible = if restart { 20 } else { 22 };
        let rows = modes.len();
        let max = rows.saturating_sub(visible);
        let scroll = &mut self.settings.mode_scroll;
        if grid.contains(pointer) {
            *scroll = scroll.saturating_add_signed((-self.keys.wheel * 3.) as isize);
            if self.keys.pressed(KeyCode::Home) {
                *scroll = 0;
            } else if self.keys.pressed(KeyCode::End) {
                *scroll = max;
            }
        }
        *scroll = (*scroll).min(max);
        if !self.keys.left_down() || max == 0 || menu.is_some() {
            self.settings.mode_grab = None;
        }
        if max > 0 {
            let rail = Rect::new(x + w - 18., grid.y + 6., 12., grid.h - 12.);
            let height = (rail.h * visible as f32 / rows as f32).max(24.);
            let travel = rail.h - height;
            let y = rail.y + travel * *scroll as f32 / max as f32;
            if rail.contains(pointer) && click {
                self.settings.mode_grab = Some(if (y..=y + height).contains(&m.y) {
                    m.y - y
                } else {
                    height / 2.
                });
            }
            if let Some(grab) = self.settings.mode_grab {
                *scroll =
                    (((m.y - rail.y - grab) / travel).clamp(0., 1.) * max as f32).round() as usize;
            }
            c.rounded(rail, 6., WHITE.with_alpha(0.25));
            let y = rail.y + travel * *scroll as f32 / max as f32;
            c.rounded(
                Rect::new(rail.x, y, rail.w, height),
                6.,
                WHITE.with_alpha(0.7),
            );
        }
        let cell = w - if max > 0 { 24. } else { 0. };
        let preset_hz = match self.options.gfx_screen_refresh_rate {
            0 => hz,
            rate => rate as u32,
        };
        for (j, &[mw, mh, rate]) in modes.iter().skip(*scroll).take(visible).enumerate() {
            let rate = if rate == 0 { preset_hz } else { rate };
            let mode = [mw, mh, rate];
            let b = Rect::new(x, 95. + 26.4 * j as f32, cell, 26.4);
            let active = mode == [size.x as u32, size.y as u32, hz];
            let allowed = self.options.gfx_fullscreen != 0
                || d.desktop
                    .as_ref()
                    .is_some_and(|(_, size, _)| fits_window(mode, *size));
            if active || allowed && b.contains(pointer) {
                c.rounded(b, 5., WHITE.with_alpha(if active { 0.5 } else { 0.2 }));
            }
            c.outlined(
                &fit(c, &resolution(mode), cell - 10., 12),
                b.x + 6.,
                b.y + 17.,
                12,
                if allowed {
                    WHITE
                } else {
                    WHITE.with_alpha(0.8)
                },
            );
            if allowed && click && b.contains(pointer) {
                self.options.gfx_screen_width = mw as i32;
                self.options.gfx_screen_height = mh as i32;
                self.options.gfx_screen_refresh_rate = rate as i32;
                if self.options.gfx_fullscreen == 0 {
                    d.preferred = Some((mw, mh));
                    d.resize = true;
                    if let Some(index) = d.sizes.iter().position(|&s| s == (mw, mh)) {
                        d.pending = index;
                    }
                }
            }
        }
        if let Some((i, selected)) = menu {
            let count = [
                labels.len(),
                Backend::ALL.len() + WINE_RENDERERS.len(),
                d.adapters.len().max(1),
            ][i];
            let last = count - 1;
            let selected = selected.min(last);
            let selected = if self.keys.pressed(KeyCode::Home) {
                0
            } else if self.keys.pressed(KeyCode::End) {
                last
            } else if self.keys.pressed(KeyCode::ArrowDown) {
                (selected + 1).min(last)
            } else if self.keys.pressed(KeyCode::ArrowUp) {
                selected.saturating_sub(1)
            } else {
                selected
            };
            self.settings.video_menu = (!(click || self.keys.enter())).then_some((i, selected));
            let top = [88., 308., 386.][i];
            let shown = count.min(12);
            let start = selected.saturating_sub(shown - 1);
            c.rounded(
                Rect::new(left - 4., top - 2., width + 8., shown as f32 * 24. + 6.),
                6.,
                Color::from_hex(0x262626),
            );
            for j in start..start + shown {
                let label = match i {
                    0 => labels[j],
                    1 if j >= Backend::ALL.len() => WINE_RENDERERS[j - Backend::ALL.len()],
                    1 => backend_label(Backend::ALL[j]),
                    _ if j == 0 => tr("Automatic", "Автоматически"),
                    _ => &self.display.adapters[j],
                };
                let b = Rect::new(left, top + 24. * (j - start) as f32, width, 24.);
                let hot = b.contains(m);
                if hot || selected == j {
                    c.rounded(b, 4., WHITE.with_alpha(if hot { 0.35 } else { 0.2 }));
                }
                if j == [current, selected_backend, selected_gpu][i] {
                    c.outlined("\u{f00c}", b.x + 6., b.y + 17., 13, WHITE);
                }
                c.outlined(
                    &fit(c, label, width - 34., 16),
                    b.x + 28.,
                    b.y + 18.,
                    16,
                    WHITE,
                );
                if click && hot || !click && self.keys.enter() && selected == j {
                    if i == 0 {
                        self.set_row("gfx_borderless", i32::from(j == 1));
                        self.set_row("gfx_fullscreen", [0, 0, 3, 2, 1][j]);
                    } else if i == 1 {
                        #[cfg(target_os = "linux")]
                        {
                            self.display.wine.selected = j.checked_sub(Backend::ALL.len());
                            self.display.wine.error = None;
                        }
                        if let Some(&backend) = Backend::ALL.get(j) {
                            self.display.backend = backend;
                        }
                    } else if let Some(name) = self.display.adapters.get(j) {
                        self.display.gpu_name.clone_from(name);
                    }
                }
            }
        }
    }

    pub(in crate::desktop) fn toggle_fullscreen(&mut self) {
        self.options.gfx_fullscreen = if self.options.gfx_fullscreen == 0 {
            self.display.last_fullscreen.max(1)
        } else {
            0
        };
    }
    pub(in crate::desktop) fn sync_display(&mut self, win: &Window, now: Instant) {
        let d = &mut self.display;
        let o = &self.options;
        let tr = language(self.ru);
        #[cfg(target_os = "linux")]
        if let Some(child) = &mut d.wine.process
            && let Ok(Some(status)) = child.try_wait()
        {
            d.wine.process = None;
            d.wine.error = (!status.success()).then_some(tr(
                "Wine failed. See terminal.",
                "Ошибка Wine. См. терминал.",
            ));
        }
        let mode = o.gfx_fullscreen;
        if mode > 0 {
            d.last_fullscreen = mode;
        }
        if d.last_fullscreen == 0 {
            d.last_fullscreen = 2;
        }
        let state = [
            mode,
            o.gfx_borderless,
            o.gfx_screen,
            o.gfx_screen_width,
            o.gfx_screen_height,
            o.gfx_screen_refresh_rate,
            o.gfx_display_all_video_modes,
        ];
        let changed = d.applied != Some(state);
        if changed
            || ((self.start_settings || self.keys.game_menu)
                && o.ui_settings_page == 6
                && d.scanned
                    .is_none_or(|t| now.duration_since(t) > Duration::from_secs(2)))
        {
            d.scanned = Some(now);
            let monitors: Vec<_> = win.available_monitors().take(16).collect();
            let monitor = monitors
                .get(o.gfx_screen as usize)
                .cloned()
                .or_else(|| win.current_monitor());
            let previous = d.applied;
            let mut exclusive = None;
            if let Some(mon) = &monitor {
                // In exclusive mode the monitor reports the game's resolution.
                // Keep the desktop bounds so the normal list can still take
                // the user back to their original resolution and refresh rate.
                if previous.is_none_or(|p| p[0] != 1)
                    || d.desktop.as_ref().is_none_or(|(m, _, _)| m != mon)
                {
                    let hz = (mon.refresh_rate_millihertz().unwrap_or(60000) + 500) / 1000;
                    d.desktop = Some((mon.clone(), mon.size(), hz));
                }
                let (_, size, desktop_hz) = d.desktop.as_ref().unwrap();
                // Wine can return DEVMODE entries without DM_DISPLAYFREQUENCY.
                // winit asserts on those, so use the desktop mode under Wine.
                let wine = cfg!(windows) && std::env::var("RIVIVE_WINE").as_deref() == Ok("1");
                let mut modes: Vec<_> = (!wine)
                    .then(|| mon.video_modes())
                    .into_iter()
                    .flatten()
                    .filter(|v| {
                        let [w, h, hz] = mode_key(v);
                        w >= 480 && h >= 320 && hz > 0
                    })
                    .collect();
                modes.sort_by_key(|m| (mode_key(m), std::cmp::Reverse(m.bit_depth())));
                modes.dedup_by_key(|m| mode_key(m));
                let requested = [
                    if o.gfx_screen_width == 0 {
                        size.width
                    } else {
                        o.gfx_screen_width as u32
                    },
                    if o.gfx_screen_height == 0 {
                        size.height
                    } else {
                        o.gfx_screen_height as u32
                    },
                    if o.gfx_screen_refresh_rate == 0 {
                        *desktop_hz
                    } else {
                        o.gfx_screen_refresh_rate as u32
                    },
                ];
                exclusive = modes
                    .iter()
                    .filter(|m| mode_key(m)[..2] == requested[..2])
                    .min_by_key(|m| mode_key(m)[2].abs_diff(requested[2]))
                    .cloned();
                let mut choices: Vec<_> = modes.iter().map(mode_key).collect();
                if o.gfx_display_all_video_modes == 0 {
                    choices.retain(|&[w, h, _]| {
                        w <= size.width && h <= size.height || [w, h] == requested[..2]
                    });
                }
                choices.reverse();
                if choices != d.modes || changed {
                    if choices != d.modes || previous.is_none_or(|p| p[6] != state[6]) {
                        self.settings.mode_scroll = 0;
                        self.settings.mode_grab = None;
                    }
                    d.pending_mode = exclusive
                        .as_ref()
                        .and_then(|mode| choices.iter().position(|&x| x == mode_key(mode)))
                        .unwrap_or_default();
                    d.modes = choices;
                }
                let list = presets(
                    (size.width, size.height),
                    modes
                        .iter()
                        .map(|m| (m.size().width, m.size().height))
                        .chain(d.preferred),
                );
                if list != d.sizes || previous.is_none() || d.resize {
                    let chosen = d
                        .preferred
                        .unwrap_or((self.keys.size.x as u32, self.keys.size.y as u32));
                    d.pending = list
                        .iter()
                        .position(|&s| s == chosen)
                        .unwrap_or_else(|| list.len().saturating_sub(1));
                    d.sizes = list;
                }
                if previous.is_none() && d.preferred.is_some_and(|x| d.sizes.contains(&x)) {
                    d.resize = true;
                }
            } else {
                d.desktop = None;
                d.modes.clear();
                d.sizes.clear();
            }
            if previous.is_none_or(|p| p[..3] != state[..3] || mode == 1 && p[3..6] != state[3..6])
                || monitors != d.monitors
            {
                d.warning.clear();
                if previous.is_some_and(|p| p[0] == 3) {
                    win.set_maximized(false);
                }
                match mode {
                    1 if !d.wayland && exclusive.is_some() => {
                        let chosen = exclusive.unwrap();
                        if o.gfx_screen_refresh_rate != 0
                            && mode_key(&chosen)[2] != o.gfx_screen_refresh_rate as u32
                        {
                            d.warning = format!(
                                "{}  {}",
                                tr("Closest mode", "Ближайший режим"),
                                mode_text(mode_key(&chosen))
                            );
                        }
                        win.set_fullscreen(Some(Fullscreen::Exclusive(chosen)));
                    }
                    1 | 2 => {
                        if mode == 1 {
                            d.warning = tr(
                                "Exclusive unavailable. Using desktop mode",
                                "Эксклюзивный режим недоступен. Используется режим рабочего стола",
                            )
                            .into();
                        }
                        win.set_fullscreen(Some(Fullscreen::Borderless(monitor.clone())));
                    }
                    _ => {
                        if previous.is_some_and(|p| matches!(p[0], 1 | 2)) {
                            win.set_fullscreen(None);
                        }
                        win.set_decorations(mode == 0 && o.gfx_borderless == 0);
                        if mode == 3 {
                            if !d.wayland
                                && let Some(mon) = &monitor
                            {
                                win.set_outer_position(mon.position());
                            }
                            win.set_maximized(true);
                        } else if previous.is_some_and(|p| p[0] != 0) {
                            d.resize = true;
                        }
                    }
                }
                if !d.warning.is_empty() {
                    self.console.print(&d.warning);
                }
            }
            d.monitors = monitors;
            d.exclusive_hz = match win.fullscreen() {
                Some(Fullscreen::Exclusive(m)) => Some(mode_key(&m)[2]),
                _ => None,
            };
            d.applied = Some(state);
        }
        if mode == 0 && d.resize {
            d.resize = false;
            if let Some((w, h)) = d.preferred {
                let _ = win.request_inner_size(PhysicalSize::new(w, h));
            }
        }
    }

    pub(super) fn display_rows(&mut self, c: &Canvas, m: Vec2) {
        let tr = language(self.ru);
        let d = &mut self.display;
        let screen = self.options.gfx_screen as usize;
        let name = d
            .monitors
            .get(screen)
            .map(|mon| {
                let hz = mon
                    .refresh_rate_millihertz()
                    .map_or_else(String::new, |v| format!(" · {:.1} Hz", v as f32 / 1000.));
                format!("{} · {}{}", screen + 1, mon.name().unwrap_or_default(), hz)
            })
            .unwrap_or_else(|| tr("Current display", "Текущий экран").into());
        let k = &self.keys;
        text(c, tr("Display", "Монитор"), 68., 482., 17, WHITE);
        if button(
            k,
            c,
            Rect::new(286., 457., 490., 36.),
            &fit(c, &name, 460., 17),
            m,
            false,
        ) && !d.monitors.is_empty()
        {
            self.options.gfx_screen = ((screen + 1) % d.monitors.len()) as i32;
        }
        let mode = self.options.gfx_fullscreen;
        let exclusive = mode == 1;
        if !d.warning.is_empty() {
            text(c, &fit(c, &d.warning, 705., 15), 68., 597., 15, PINK);
        }
        if (exclusive && !d.wayland && !d.modes.is_empty()) || (mode == 0 && !d.sizes.is_empty()) {
            let (index, len) = if exclusive {
                (&mut d.pending_mode, d.modes.len())
            } else {
                (&mut d.pending, d.sizes.len())
            };
            text(
                c,
                if exclusive {
                    tr("Video mode", "Видеорежим")
                } else {
                    tr("Window size", "Размер окна")
                },
                68.,
                523.,
                17,
                WHITE,
            );
            if button(k, c, Rect::new(267., 498., 40., 35.), "‹", m, false) {
                *index = (*index + len - 1) % len;
            }
            if button(k, c, Rect::new(563., 498., 40., 35.), "›", m, false) {
                *index = (*index + 1) % len;
            }
            let label = if exclusive {
                mode_text(d.modes[*index])
            } else {
                let (w, h) = d.sizes[*index];
                format!("{w} × {h}")
            };
            center(c, &label, 434., 522., 17, MINT);
            if button(
                k,
                c,
                Rect::new(611., 498., 165., 35.),
                tr("Apply", "Применить"),
                m,
                false,
            ) {
                if exclusive {
                    let [w, h, hz] = d.modes[*index];
                    self.options.gfx_screen_width = w as i32;
                    self.options.gfx_screen_height = h as i32;
                    self.options.gfx_screen_refresh_rate = hz as i32;
                } else {
                    d.preferred = Some(d.sizes[*index]);
                    d.resize = true;
                }
            }
        }
        text(
            c,
            tr("GPU after restart", "GPU после перезапуска"),
            68.,
            562.,
            16,
            WHITE,
        );
        let label = if d.gpu_name == "auto" {
            format!("Auto · {}", d.active_gpu)
        } else {
            d.gpu_name.clone()
        };
        if button(
            k,
            c,
            Rect::new(294., 538., 482., 35.),
            &fit(c, &label, 450., 17),
            m,
            false,
        ) && !d.adapters.is_empty()
        {
            let pos = d
                .adapters
                .iter()
                .position(|n| n == &d.gpu_name)
                .unwrap_or_default();
            d.gpu_name
                .clone_from(&d.adapters[(pos + 1) % d.adapters.len()]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extended_sizes_keep_automatic_refresh_and_window_bounds() {
        assert_eq!(ALL_SIZES.len(), 34);
        assert!(ALL_SIZES.windows(2).all(|p| p[0] > p[1]));
        assert!(ALL_SIZES.iter().all(|m| m[2] == 0));
        let desktop = PhysicalSize::new(1440, 900);
        assert!(!fits_window(ALL_SIZES[0], desktop));
        assert!(!fits_window(ALL_SIZES[33], desktop));
        assert!(fits_window(ALL_SIZES[23], desktop));
        assert_eq!(resolution([1280, 800, 60]), "1280x800 @60hz (8:5)");
        assert_eq!(resolution([1920, 1080, 144]), "1920x1080 @144hz (16:9)");
    }
    #[test]
    fn bounded_window_sizes() {
        let sizes = presets(
            (1360, 768),
            [(1280, 800), (640, 480), (320, 240), (1272, 720)].into_iter(),
        );
        assert!(sizes.contains(&(1272, 720)));
        assert_eq!(sizes.last(), Some(&(1360, 768)));
        assert!(sizes.windows(2).all(|p| p[0] < p[1]));
        assert!(
            sizes
                .iter()
                .all(|&(w, h)| w >= 480 && (320..=768).contains(&h))
        );
    }
}
