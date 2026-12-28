use super::*;
use crate::desktop::ui::{self, MINT, button, center, dialog};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};
use std::thread::JoinHandle;

const SIZES: [(u32, u32); 5] = [
    (640, 360),
    (960, 540),
    (1280, 720),
    (1920, 1080),
    (3840, 2160),
];
const RATES: [u32; 9] = [24, 25, 30, 50, 60, 90, 120, 144, 240];
#[derive(Default)]
pub(super) struct Progress {
    paused: AtomicBool,
    cancelled: AtomicBool,
    percent: AtomicU32,
}
impl Progress {
    pub(super) fn update(&self, frames: u64, total: u64) -> Result<()> {
        while self.paused.load(Relaxed) && !self.cancelled.load(Relaxed) {
            std::thread::park();
        }
        ensure!(!self.cancelled.load(Relaxed), "cancelled");
        self.percent.store((frames * 100 / total) as u32, Relaxed);
        Ok(())
    }
}
pub(super) struct Live {
    progress: Arc<Progress>,
    settings: Settings,
    hud: hud::Settings,
    levels: audio::Levels,
    options: settings::Options,
    background: String,
    backend: crate::desktop::vulkan::Backend,
    gpu_name: String,
    zoom: f32,
    locale: crate::desktop::Locale,
}
impl Live {
    pub(super) fn apply(self, app: &mut App) -> Arc<Progress> {
        app.video = self.settings;
        app.hud = self.hud;
        app.levels = self.levels;
        app.zoom = self.zoom;
        app.options = self.options;
        let _ = app.entity_background.select(&self.background);
        app.display.gpu_name = self.gpu_name;
        app.display.backend = self.backend;
        app.locale = self.locale;
        self.progress
    }
}
pub(in crate::desktop) struct Dialog {
    source: PathBuf,
    name: String,
    editing: bool,
    select: bool,
    error: String,
    size: usize,
    options: Settings,
    selected: usize,
    speed: f64,
    hud: bool,
    chat: bool,
    alerts: bool,
    sound: bool,
    job: Option<JoinHandle<Result<PathBuf>>>,
    progress: Arc<Progress>,
    result: Option<Result<PathBuf>>,
}
fn video_filename(input: &str) -> Result<String> {
    let input = input.trim();
    let name = if input.to_ascii_lowercase().ends_with(".mp4") {
        input[..input.len() - 4].trim()
    } else {
        input
    };
    ensure!(
        !name.is_empty()
            && name.len() <= 180
            && !name.ends_with('.')
            && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
            && !name.chars().any(char::is_control),
        "Invalid video name"
    );
    Ok(format!("{name}.mp4"))
}
impl Drop for Dialog {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            self.progress.cancelled.store(true, Relaxed);
            job.thread().unpark();
            let _ = job.join();
        }
    }
}
impl Dialog {
    pub fn new(app: &App, source: PathBuf) -> Self {
        Self {
            name: format!(
                "rivive_{}",
                chrono::Utc::now().format("%Y-%m-%d_%H-%M-%S_%3f")
            ),
            editing: false,
            select: false,
            error: String::new(),
            source,
            size: 2,
            options: app.video,
            selected: 0,
            speed: 1.,
            hud: app.hud.cl_video_showhud != 0,
            chat: app.hud.cl_video_showchat != 0,
            alerts: app.hud.cl_video_show_important_alerts != 0,
            sound: app.hud.cl_video_sound_enable != 0,
            job: None,
            progress: Default::default(),
            result: None,
        }
    }
    fn start(&mut self, app: &App) -> Result<()> {
        let dir = demos::directory()?.with_file_name("videos");
        fs::create_dir_all(&dir)?;
        let tr = language(app.locale);
        let target = dir
            .join(video_filename(&self.name).map_err(|_| {
                anyhow::anyhow!(tr("Invalid video name", "Недопустимое имя видео"))
            })?);
        ensure!(
            !target.try_exists()?,
            "{}",
            tr(
                "Video already exists",
                "Видео с таким именем уже существует"
            )
        );
        let mut config = app.config.clone();
        config.password.clear();
        let muted = app.muted;
        let mut hud = app.hud.clone();
        hud.cl_video_showhud = self.hud.into();
        hud.cl_video_showchat = self.chat.into();
        hud.cl_video_show_important_alerts = self.alerts.into();
        hud.cl_video_sound_enable = self.sound.into();
        let options = Options {
            speed: Some(self.speed),
            size: Some(SIZES[self.size]),
            live: Some(Live {
                progress: self.progress.clone(),
                settings: self.options,
                hud,
                levels: app.levels,
                options: app.options.clone(),
                background: app.entity_background.name.clone(),
                backend: app.display.active_backend,
                gpu_name: app.display.gpu_name.clone(),
                zoom: app.zoom,
                locale: app.locale,
            }),
            ..Default::default()
        };
        let source = self.source.clone();
        self.job = Some(
            std::thread::Builder::new()
                .name("video export".into())
                .spawn(move || {
                    render_demo(config, &source, &target, muted, options)?;
                    Ok(target)
                })?,
        );
        Ok(())
    }
    fn adjust(&mut self, i: usize, up: bool) {
        let dir = if up { 1 } else { -1 };
        match i {
            0 => self.size = (self.size as isize + dir).rem_euclid(SIZES.len() as isize) as usize,
            1 => {
                self.options.fps = if up {
                    RATES
                        .into_iter()
                        .find(|&v| v > self.options.fps)
                        .unwrap_or(RATES[0])
                } else {
                    RATES
                        .into_iter()
                        .rev()
                        .find(|&v| v < self.options.fps)
                        .unwrap_or(240)
                }
            }
            2 => self.options.crf = self.options.crf.saturating_add_signed(dir as i32).min(51),
            3 => self.hud = !self.hud,
            4 => self.chat = !self.chat,
            5 => self.sound = !self.sound,
            6 => self.alerts = !self.alerts,
            7 => self.speed = demos::speed(self.speed, up),
            _ => unreachable!(),
        }
    }
    pub fn show(&mut self, c: &Canvas, app: &App, mouse: Vec2) -> bool {
        let k = &app.keys;
        let tr = language(app.locale);
        dialog::frame(
            c,
            tr("Render demo", "Создание видео"),
            BLACK.with_alpha(0.5),
        );
        let file = self
            .source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        dialog::line(c, &file, 269., 16, WHITE);
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            self.result = Some(
                self.job
                    .take()
                    .unwrap()
                    .join()
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("video worker stopped"))),
            );
        }
        let cancel = dialog::action(
            c,
            if self.job.is_some() || self.result.is_some() {
                dialog::SINGLE
            } else {
                dialog::LEFT
            },
            mouse,
            if self.result.is_none() {
                tr("Abort", "Отмена")
            } else {
                tr("Ok", "Ок")
            },
        ) && k.clicked()
            || k.pressed(KeyCode::Escape);
        if let Some(result) = &self.result {
            let cancelled = self.progress.cancelled.load(Relaxed);
            let (title, path) = match result {
                Ok(p) => (
                    tr("Video saved", "Видео сохранено"),
                    p.display().to_string(),
                ),
                Err(_) if cancelled => (tr("Export cancelled", "Экспорт отменён"), String::new()),
                Err(e) => (tr("Export failed", "Ошибка экспорта"), format!("{e:#}")),
            };
            center(
                c,
                title,
                512.,
                311.,
                22,
                if result.is_ok() { MINT } else { PINK },
            );
            for (i, line) in chat::wrap(&path, 634., |s| c.width(s, 17))
                .into_iter()
                .take(6)
                .enumerate()
            {
                center(c, line, 512., 339. + i as f32 * 23., 17, WHITE);
            }
            return !cancel && !k.enter();
        }
        if let Some(job) = &self.job {
            if cancel {
                self.progress.cancelled.store(true, Relaxed);
                job.thread().unpark();
            }
            let n = self.progress.percent.load(Relaxed);
            let paused = self.progress.paused.load(Relaxed);
            if n < 100 && !cancel && !self.progress.cancelled.load(Relaxed) {
                let caption = if paused {
                    tr("Resume", "Продолжить")
                } else {
                    tr("Pause", "Пауза")
                };
                if button(
                    k,
                    c,
                    Rect::new(415., 387., 194., 32.),
                    caption,
                    mouse,
                    false,
                ) || k.pressed(KeyCode::Space)
                    || k.enter()
                {
                    self.progress.paused.store(!paused, Relaxed);
                    job.thread().unpark();
                }
            }
            let label = if self.progress.cancelled.load(Relaxed) {
                tr("Cancelling…", "Останавливаем…")
            } else if paused {
                tr("Paused", "Пауза")
            } else if n == 100 {
                tr("Finalizing…", "Сохранение…")
            } else {
                tr("Rendering", "Отрисовка")
            };
            dialog::line(c, &format!("{label}    {n}%"), 326., 22, WHITE);
            c.draw_rectangle(202., 345., 620., 10., WHITE.with_alpha(0.1));
            c.draw_rectangle(202., 345., 6.2 * n as f32, 10., MINT);
            return true;
        }
        if cancel {
            return false;
        }
        let field = Rect::new(344., 282., 480., 26.);
        if k.clicked() || k.pressed(KeyCode::F2) {
            self.editing = field.contains(mouse) || k.pressed(KeyCode::F2);
            self.select = self.editing;
        }
        if self.editing && k.pressed(KeyCode::Tab) {
            self.editing = false;
            self.select = false;
        }
        c.outlined(tr("Video name", "Имя видео"), 200., 301., 17, WHITE);
        c.rounded(field, 4., WHITE.with_alpha(0.45));
        if self.editing {
            k.edit(&mut self.name, 184, &mut self.select);
            self.error.clear();
        }
        if !self.editing || !k.draw_ime_tail(c, &self.name, self.select, (349., 301., 424.), 16) {
            let (shown, x) = c.visible_input(&self.name, self.name.len(), 16, 424.);
            if self.editing {
                if self.select {
                    c.draw_rectangle(349., 285., x, 20., BLUE);
                } else if c.start.elapsed().as_millis() % 1000 < 600 {
                    c.draw_rectangle(349. + x, 285., 1., 20., WHITE);
                }
            }
            c.outlined(shown, 349., 301., 16, WHITE);
        }
        if !self.name.to_ascii_lowercase().ends_with(".mp4") {
            c.outlined(".mp4", 779., 301., 16, WHITE);
        }
        if !self.editing {
            let dy = isize::from(
                k.pressed(KeyCode::ArrowDown) || k.pressed(KeyCode::Tab) || k.wheel < 0.,
            ) - isize::from(k.pressed(KeyCode::ArrowUp) || k.wheel > 0.);
            self.selected = (self.selected as isize + dy).rem_euclid(8) as usize;
            if k.pressed(KeyCode::Space) && self.selected == 7 {
                self.progress.paused.fetch_xor(true, Relaxed);
            } else if k.pressed(KeyCode::ArrowLeft)
                || k.pressed(KeyCode::ArrowRight)
                || k.pressed(KeyCode::Space)
            {
                self.adjust(self.selected, !k.pressed(KeyCode::ArrowLeft));
            }
        }
        let (w, h) = SIZES[self.size];
        let yes = |v: bool| {
            if v {
                tr("On", "Вкл")
            } else {
                tr("Off", "Выкл")
            }
        };
        let items = [
            (tr("Resolution", "Разрешение"), format!("{w} × {h}")),
            (
                tr("Frame rate", "Частота кадров"),
                format!("{} fps", self.options.fps),
            ),
            ("CRF", self.options.crf.to_string()),
            (tr("Show HUD", "Показывать HUD"), yes(self.hud).into()),
            (
                tr("Show chat", "Показывать чат"),
                yes(self.chat && app.hud.cl_showchat != 0).into(),
            ),
            (
                tr("Audio track", "Звуковая дорожка"),
                if self.sound && (app.muted || app.levels.master == 0) {
                    tr("Muted", "Без звука")
                } else {
                    yes(self.sound)
                }
                .into(),
            ),
            (
                tr("Show important alerts", "Показывать предупреждения"),
                yes(self.alerts).into(),
            ),
        ];
        for (i, (label, value)) in items.iter().enumerate() {
            let x = if i < 3 { 200. } else { 524. };
            let y = 322. + if i < 3 { i } else { i - 3 } as f32 * 32.;
            let r = Rect::new(x, y, 300., 26.);
            if self.selected == i && !self.editing || r.contains(mouse) {
                c.rounded(r, 4., WHITE.with_alpha(0.18));
            }
            if k.clicked() && r.contains(mouse) {
                self.selected = i;
            }
            if i >= 3 {
                ui::checkbox(
                    c,
                    vec2(x + 12., y + 13.),
                    10.,
                    match i {
                        3 => self.hud,
                        4 => self.chat && app.hud.cl_showchat != 0,
                        5 => self.sound,
                        _ => self.alerts,
                    },
                );
                c.outlined(label, x + 30., y + 19., 16, WHITE);
                if i == 5 && self.sound && (app.muted || app.levels.master == 0) {
                    c.outlined(value, x + 204., y + 19., 14, WHITE);
                }
                if r.contains(mouse) && k.clicked() {
                    self.adjust(i, true);
                }
                continue;
            }
            c.outlined(label, x + 3., y + 19., 15, WHITE);
            c.outlined(
                value,
                x + 219. - c.width(value, 15) * 0.5,
                y + 19.,
                15,
                WHITE,
            );
            let minus = Rect::new(x + 142., y, 24., 26.);
            let plus = Rect::new(x + 274., y, 24., 26.);
            for (rect, name) in [(minus, "−"), (plus, "+")] {
                if button(k, c, rect, name, mouse, false) {
                    self.selected = i;
                    self.adjust(i, name == "+");
                }
            }
        }
        let paused = self.progress.paused.load(Relaxed);
        if self.selected == 7 && !self.editing {
            c.rounded(Rect::new(200., 418., 300., 26.), 4., WHITE.with_alpha(0.18));
        }
        for (i, icon) in [ui::Icon::Back, ui::Icon::Pause, ui::Icon::Forward]
            .into_iter()
            .enumerate()
        {
            let rect = Rect::new(200. + 30. * i as f32, 419., 24., 24.);
            let hot = rect.contains(mouse);
            c.rounded(
                rect,
                4.,
                WHITE.with_alpha(if hot || i == 1 && paused { 0.72 } else { 0.36 }),
            );
            icon.draw(c, vec2(rect.x + 12., rect.y + 12.), 15, WHITE);
            if hot && k.clicked() {
                self.selected = 7;
                if i == 1 {
                    self.progress.paused.fetch_xor(true, Relaxed);
                } else {
                    self.adjust(7, i == 2);
                }
            }
        }
        let label = format!(
            "{}: ×{}{}",
            tr("Speed", "Скорость"),
            self.speed,
            if paused {
                tr(" (paused)", " (пауза)")
            } else {
                ""
            }
        );
        c.outlined(&label, 292., 437., 15, WHITE);
        if !self.error.is_empty() {
            dialog::line(c, &self.error, 464., 15, PINK);
        }
        if (dialog::action(c, dialog::RIGHT, mouse, tr("Render MP4", "Создать MP4")) && k.clicked()
            || k.enter())
            && let Err(e) = self.start(app)
        {
            self.error = e.to_string();
            self.editing = false;
        }
        true
    }
}

#[test]
fn video_names_stay_in_the_videos_directory() {
    for bad in [
        "",
        "..",
        ".mp4",
        "../x",
        "a/b",
        "a\\b",
        "D:outside",
        "bad\nname",
    ] {
        assert!(video_filename(bad).is_err());
    }
    assert_eq!(video_filename(" Заезд.MP4 ").unwrap(), "Заезд.mp4");
    assert_eq!(video_filename("Run 1").unwrap(), "Run 1.mp4");
}
