mod navigation;
mod panel;
use super::{
    ui::{INK, Icon, MINT, MUTED, center, fit, text},
    *,
};
use anyhow::ensure;
pub(super) use navigation::{Navigation, SPEEDS, speed};
pub(super) use panel::Panel;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) fn reserved(key: KeyCode) -> bool {
    use KeyCode::*;
    matches!(
        key,
        ArrowLeft
            | ArrowRight
            | ArrowUp
            | ArrowDown
            | KeyJ
            | KeyK
            | KeyL
            | KeyC
            | Space
            | Enter
            | NumpadEnter
            | Home
            | End
            | Comma
            | Period
            | Digit0
            | Digit1
            | Digit2
            | Digit3
            | Digit4
            | Digit5
            | Digit6
            | Digit7
            | Digit8
            | Digit9
    )
}
pub(super) fn directory() -> Result<PathBuf> {
    Ok(rivive::storage::data_dir()
        .context("missing user data directory")?
        .join("demos"))
}
pub(super) fn init_directories() -> Result<()> {
    let root = directory()?;
    // Initialize a new library once. Respect folders renamed or removed later.
    if !root.try_exists()? {
        for path in ["auto/marked", "auto/race", "auto/server", "replays"] {
            std::fs::create_dir_all(root.join(path))?;
        }
    }
    Ok(())
}
fn demo_path(name: &str) -> Result<PathBuf> {
    let stem = name.strip_suffix(".demo").unwrap_or(name);
    ensure!(
        !stem.trim().is_empty() && stem.len() <= 128 && valid_component(stem),
        "invalid demo name"
    );
    Ok(directory()?.join(format!("{stem}.demo")))
}

// Console paths use forward slashes on every platform. Keep writes on the
// separate demo_path route; the second source is for browsing and play only.
fn valid_component(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && name.len() <= 255
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}

fn sources(folder: &str) -> Result<Vec<(&'static str, PathBuf)>> {
    let (only_ddnet, folder) = folder
        .strip_prefix("ddnet:")
        .map_or((false, folder), |s| (true, s));
    ensure!(
        folder.len() <= 1024 && (folder.is_empty() || folder.split('/').all(valid_component)),
        "invalid demo folder"
    );
    let mut paths = Vec::new();
    for (prefix, root) in [
        ("", (!only_ddnet).then(directory).transpose()?),
        ("ddnet:", ddnet::demos()),
    ] {
        let Some(mut path) = root.filter(|dir| ddnet::is_directory(dir)) else {
            continue;
        };
        if folder.split('/').filter(|s| !s.is_empty()).all(|part| {
            path.push(part);
            ddnet::is_directory(&path)
        }) {
            paths.push((prefix, path));
        }
    }
    Ok(paths)
}

fn playback_path(arg: &str) -> Result<PathBuf> {
    let (folder, name) = arg.rsplit_once('/').unwrap_or_else(|| {
        arg.strip_prefix("ddnet:")
            .map_or(("", arg), |name| ("ddnet:", name))
    });
    ensure!(
        !arg.strip_prefix("ddnet:").unwrap_or(arg).starts_with('/')
            && !name.trim().is_empty()
            && valid_component(name),
        "invalid demo name"
    );
    let file = if Path::new(name)
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("demo"))
    {
        name.to_owned()
    } else {
        format!("{name}.demo")
    };
    sources(folder)?
        .into_iter()
        .map(|(_, path)| path.join(&file))
        .find(|path| {
            path.symlink_metadata()
                .is_ok_and(|m| m.is_file() && ddnet::ordinary(&m))
        })
        .context("demo not found")
}

#[test]
fn console_paths_cannot_escape_or_redirect_a_recording() {
    for path in [
        "..",
        ".",
        "../run",
        "ddnet:../run",
        "ddnet:/run",
        "ddnet:dir/../run",
        "auto//run",
        "/run",
        "C:/run",
        "folder\\run",
        "auto/nested:run",
        "ddnet:",
    ] {
        assert!(playback_path(path).is_err(), "{path}");
        assert!(demo_path(path).is_err(), "{path}");
    }
    assert!(demo_path("ddnet:run").is_err());
}
fn live_button(area: Rect) -> Rect {
    part(area, 580., 5., 15., 15.)
}
fn part(area: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    let z = area.w / 600.;
    Rect::new(area.x + x * z, area.y + y * z, w * z, h * z)
}
fn control(area: Rect, x: f32) -> Rect {
    part(area, x, 25., 20., 20.)
}
fn seek_bar(area: Rect, live: bool) -> Rect {
    part(area, 5., 5., if live { 573. } else { 590. }, 15.)
}
fn button_icon(c: &Canvas, b: Rect, mouse: Vec2, icon: Icon, enabled: bool) {
    c.rounded(
        b,
        b.h * 0.25,
        WHITE.with_alpha(if b.contains(mouse) { 0.75 } else { 0.5 }),
    );
    icon.draw(
        c,
        vec2(b.x + b.w * 0.5, b.y + b.h * 0.5),
        (b.h * 0.6).round() as u16,
        WHITE.with_alpha(if enabled { 1. } else { 0.4 }),
    );
}
fn slice_buttons(area: Rect) -> [Rect; 2] {
    [435., 460.].map(|x| control(area, x))
}
fn timeline(size: Vec2, offset: Vec2) -> Rect {
    let z = (size.y / 600.).min(size.x / 600.).max(f32::EPSILON);
    let extent = vec2(600., 70.) * z;
    let origin = (vec2(50. * z, size.y - extent.y) + offset * z)
        .clamp(Vec2::ZERO, (size - extent).max(Vec2::ZERO));
    Rect::new(origin.x, origin.y, extent.x, extent.y)
}
impl App {
    pub(super) fn poll_replay(&mut self) {
        if self
            .replay_job
            .as_ref()
            .is_some_and(|job| job.is_finished())
        {
            let tr = language(self.locale);
            let line = match self.replay_job.take().unwrap().finish() {
                Ok(path) => format!(
                    "{}  {}",
                    tr("Replay saved", "Повтор сохранён"),
                    path.file_name().unwrap_or_default().to_string_lossy()
                ),
                Err(e) => format!("{}  {e:#}", tr("Replay failed", "Ошибка сохранения")),
            };
            self.console.print(&line);
            self.notice = Some((line, Instant::now()));
        }
    }
    pub(super) fn demo_command(&mut self, cmd: &str, arg: &str) -> Result<String> {
        let tr = language(self.locale);
        if matches!(
            cmd,
            "cl_auto_race_record" | "cl_demo_name" | "cl_race_record_server_control"
        ) {
            let cfg = &mut self.config;
            if !arg.is_empty() {
                ensure!(matches!(arg, "0" | "1"), "{cmd} 0 / 1");
                match cmd {
                    "cl_auto_race_record" => {
                        cfg.race_demo_dir = if arg == "1" {
                            Some(directory()?.join("auto/race"))
                        } else {
                            None
                        }
                    }
                    "cl_demo_name" => cfg.demo_name = arg == "1",
                    _ => cfg.race_server_control = arg == "1",
                }
                if let Some(c) = &mut self.client {
                    c.set_race_demo(
                        cfg.race_demo_dir.clone(),
                        cfg.race_server_control,
                        cfg.demo_name,
                    )?;
                }
            }
            let on = match cmd {
                "cl_auto_race_record" => cfg.race_demo_dir.is_some(),
                "cl_demo_name" => cfg.demo_name,
                _ => cfg.race_server_control,
            };
            return Ok(format!("{cmd}  {}", u8::from(on)));
        }
        if matches!(
            cmd,
            "cl_auto_demo_record" | "cl_auto_demo_max" | "cl_auto_demo_on_connect"
        ) {
            let cfg = &mut self.config;
            if !arg.is_empty() {
                match cmd {
                    "cl_auto_demo_max" => {
                        cfg.auto_demo_max = arg
                            .parse()
                            .ok()
                            .filter(|n| *n <= 1000)
                            .context("cl_auto_demo_max 0–1000")?
                    }
                    _ => {
                        ensure!(matches!(arg, "0" | "1"), "{cmd} 0 / 1");
                        if cmd == "cl_auto_demo_record" {
                            cfg.auto_demo_dir = if arg == "1" {
                                Some(directory()?.join("auto"))
                            } else {
                                None
                            };
                        } else {
                            cfg.auto_demo_on_connect = arg == "1";
                        }
                    }
                }
                if let Some(c) = &mut self.client {
                    c.set_auto_demo(
                        cfg.auto_demo_dir.clone(),
                        cfg.auto_demo_max,
                        cfg.auto_demo_on_connect,
                    )?;
                }
            }
            let value = match cmd {
                "cl_auto_demo_record" => u32::from(cfg.auto_demo_dir.is_some()),
                "cl_auto_demo_max" => cfg.auto_demo_max,
                _ => u32::from(cfg.auto_demo_on_connect),
            };
            return Ok(format!("{cmd}  {value}"));
        }
        if matches!(cmd, "cl_replays" | "cl_replay_length") {
            if !arg.is_empty() {
                if cmd == "cl_replays" {
                    self.config.replays = match arg {
                        "0" => false,
                        "1" => true,
                        _ => anyhow::bail!("cl_replays 0 / 1"),
                    };
                } else {
                    self.config.replay_length = arg
                        .parse()
                        .ok()
                        .filter(|n| (10..=600).contains(n))
                        .context("cl_replay_length 10–600")?;
                }
                if let Some(c) = &mut self.client {
                    c.set_replay(self.config.replays, self.config.replay_length);
                }
            }
            let value = if cmd == "cl_replays" {
                u32::from(self.config.replays)
            } else {
                self.config.replay_length
            };
            return Ok(format!("{cmd}  {value}"));
        }
        if cmd == "play" {
            ensure!(
                self.client.is_none() && self.editor.is_none(),
                "disconnect and close editor first"
            );
            let path = playback_path(arg)?;
            self.open_demo(&path)?;
            return Ok(format!("{}  {}", tr("Playing", "Просмотр"), path.display()));
        }
        if cmd == "demos" {
            let mut names = vec![];
            let relative = arg.strip_prefix("ddnet:").unwrap_or(arg);
            let folder = if relative.is_empty() {
                String::new()
            } else {
                format!("{relative}/")
            };
            let dirs = sources(arg)?;
            for (prefix, path) in &dirs {
                for file in fs::read_dir(path)?.flatten().take(10000) {
                    if file
                        .path()
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("demo"))
                        && file
                            .metadata()
                            .is_ok_and(|m| m.is_file() && ddnet::ordinary(&m))
                    {
                        names.push(format!(
                            "{prefix}{folder}{}",
                            file.file_name().to_string_lossy()
                        ));
                    }
                }
            }
            names.sort();
            for name in &names {
                self.console.print(name);
            }
            let paths = dirs
                .iter()
                .map(|(_, p)| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return Ok(format!("{paths}   ·   {}", names.len()));
        }
        let c = self.client.as_mut().context("not connected")?;
        match cmd {
            "save_replay" => {
                ensure!(
                    self.config.replays,
                    "{}",
                    tr("Enable cl_replays 1 first", "Сначала включите cl_replays 1")
                );
                ensure!(self.replay_job.is_none(), "replay already saving");
                let (seconds, name) = arg.split_once(char::is_whitespace).unwrap_or((arg, ""));
                let length = if seconds.is_empty() {
                    self.config.replay_length
                } else {
                    seconds.parse()?
                };
                let path = if name.is_empty() {
                    let utc = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now());
                    demo_path(&utc.format("replay_%Y-%m-%d_%H-%M-%S_%3f").to_string())?
                } else {
                    demo_path(binds::unquote(name.trim()))?
                };
                fs::create_dir_all(directory()?)?;
                self.replay_job = Some(c.save_replay(&path, length)?);
                Ok(tr("Saving replay…", "Сохранение повтора…").into())
            }
            "record" | "record6" => {
                let name = if arg.is_empty() {
                    chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
                        .format("%Y-%m-%d_%H-%M-%S")
                        .to_string()
                } else {
                    arg.to_owned()
                };
                let path = demo_path(&name)?;
                fs::create_dir_all(directory()?)?;
                if cmd == "record6" {
                    c.start_recording_legacy(&path)?;
                } else {
                    c.start_recording(&path)?;
                }
                Ok(format!(
                    "{}   {}",
                    tr("Recording", "Запись"),
                    path.display()
                ))
            }
            "stoprecord" => {
                c.stop_recording()?;
                Ok(tr("Demo saved", "Демо сохранено").into())
            }
            "add_demomarker" => {
                c.add_marker()?;
                Ok(tr("Marker added", "Метка добавлена").into())
            }
            "cl_demo_slice_begin" | "cl_demo_slice_end" => {
                let end = cmd == "cl_demo_slice_end";
                if !arg.is_empty() {
                    let tick = arg.parse::<i32>()?;
                    c.set_demo_slice_tick(end, (tick != -1).then_some(tick))?;
                }
                Ok(format!(
                    "{cmd}  {}",
                    c.demo_slice_ticks()[usize::from(end)].unwrap_or(-1)
                ))
            }
            "demo_slice_start" | "demo_slice_end" => {
                ensure!(arg.is_empty() || arg == "clear", "{cmd} [clear]");
                let end = cmd == "demo_slice_end";
                c.mark_demo_slice(end, !arg.is_empty())?;
                Ok(match c.demo_slice()[usize::from(end)] {
                    Some(t) => format!("{cmd}  {t:.2} s"),
                    None => format!("{cmd}  —"),
                })
            }
            "demo_clip" | "demo_clip6" => {
                let mut args: Vec<_> = arg.split_whitespace().collect();
                let chat = !(matches!(args.len(), 2 | 4) && args.last() == Some(&"nochat"));
                if !chat {
                    args.pop();
                }
                let (name, range) = match args.as_slice() {
                    [name] => (*name, None),
                    [from, to, name] => (*name, Some((from.parse()?, to.parse()?))),
                    _ => anyhow::bail!("{cmd} [start end] name [nochat]"),
                };
                let path = demo_path(name)?;
                fs::create_dir_all(directory()?)?;
                if cmd == "demo_clip6" {
                    let [a, b] = c.demo_slice();
                    let duration = c.playback().context("no demo")?.duration;
                    let marked = (a.is_some() || b.is_some())
                        .then(|| (a.unwrap_or(0.), b.unwrap_or(duration)));
                    c.export_demo6(&path, range.or(marked), chat)?;
                } else if let Some((start, end)) = range {
                    c.clip_demo(&path, start, end, chat)?;
                } else {
                    c.clip_marked_demo(&path, chat)?;
                }
                Ok(format!(
                    "{}   {}",
                    tr("Clip saved", "Фрагмент сохранён"),
                    path.display()
                ))
            }
            "demo_live" => {
                ensure!(arg.is_empty(), "demo_live takes no arguments");
                c.demo_live()?;
                Ok(tr("Live playback", "Прямой просмотр").into())
            }
            "demo_status" => {
                ensure!(arg.is_empty(), "demo_status takes no arguments");
                let info = c.playback().context("no demo")?;
                Ok(format!(
                    "demo {:.2}/{:.2} s  tick {}  {}x  skip {} s  {}{}",
                    info.seconds,
                    info.duration,
                    c.snapshot().context("no snapshot")?.tick,
                    info.speed,
                    self.navigation.interval_seconds(info.duration),
                    if info.paused { "paused" } else { "playing" },
                    if info.near_live {
                        "  live"
                    } else if info.live {
                        "  delayed"
                    } else {
                        ""
                    }
                ))
            }
            "demo_seek" => {
                c.seek_demo(arg.parse()?)?;
                Ok(format!("{} s", arg))
            }
            "demo_speed" => {
                c.demo_speed(arg.parse()?)?;
                Ok(format!("{arg}×"))
            }
            "demo_pause" | "demo_play" => {
                ensure!(arg.is_empty(), "{cmd} takes no arguments");
                c.pause_demo(!c.playback().context("no demo")?.paused)?;
                Ok(cmd.to_owned())
            }
            _ => anyhow::bail!("unknown demo command"),
        }
    }
    pub(super) fn open_demo(&mut self, path: &Path) -> Result<()> {
        let mut cfg = self.config.clone();
        cfg.password.clear();
        cfg.visuals = true;
        let c = if self.exporting {
            Client::open_demo(path, cfg)?
        } else {
            Client::watch_demo(path, cfg)?
        };
        self.disconnect();
        self.client = Some(c);
        self.demo_panel.hidden = true;
        self.demo_panel.name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.error.clear();
        self.notice = None;
        self.browsing = false;
        self.keys.reset();
        Ok(())
    }
    pub(super) fn update_demo(&mut self) -> Result<()> {
        let zoom = self.view_zoom();
        let c = self.client.as_mut().unwrap();
        let info = c.playback().context("missing playback")?;
        self.demo_panel.observe(info);
        self.navigation.hidden = self.demo_panel.hidden;
        self.navigation.shortcuts = self.options.cl_demo_keyboard_shortcuts != 0;
        let keys = &self.keys;
        let picker = self.controls.picker.take();
        self.controls.release();
        if keys.focused && !keys.overlay_open() && !self.demo_panel.editing() {
            self.controls.picker = picker;
            if self
                .controls
                .select_spectator(c, keys, None, self.demo_panel.hidden)?
            {
                self.controls.demo_drag = None;
                self.navigation.interrupt(c, info)?;
                return self
                    .recorder
                    .advance(c, self.options.cl_video_pausewithdemo != 0);
            }
            self.controls.stats = keys.held(Action::Statboard);
            self.controls.input.scoreboard = self.controls.stats || keys.held(Action::Scoreboard);
            if !self.controls.spec_lock
                && !self.controls.input.scoreboard
                && let Some(camera) = &mut self.controls.camera
            {
                // Demo navigation owns the arrows, space and the timeline.
                let scale = View::new(*camera, zoom, keys.size.max(Vec2::ONE)).scale;
                let axis =
                    |pos, neg| i32::from(keys.down(pos)) as f32 - i32::from(keys.down(neg)) as f32;
                let dir = vec2(
                    axis(KeyCode::KeyD, KeyCode::KeyA),
                    axis(KeyCode::KeyS, KeyCode::KeyW),
                );
                *camera += dir.normalize_or_zero() * 940. * keys.dt.clamp(0., 0.1) / scale;
                let right = winit::event::MouseButton::Right;
                let panel = timeline(keys.size, self.navigation.offset);
                if keys.button_pressed(right)
                    && (self.demo_panel.hidden || !panel.contains(keys.cursor))
                {
                    self.controls.demo_drag = Some(keys.cursor);
                }
                if !keys.button_down(right) {
                    self.controls.demo_drag = None;
                }
                if let Some(last) = &mut self.controls.demo_drag {
                    *camera += (*last - keys.cursor) / scale;
                    *last = keys.cursor;
                }
                if let Some(map) = &c.map {
                    *camera =
                        camera.clamp(Vec2::ZERO, vec2(map.width as f32, map.height as f32) * 32.);
                }
            } else {
                self.controls.demo_drag = None;
            }
            if self.controls.input.scoreboard {
                let count = c.snapshot().map_or(0, |s| s.objects(PLAYER_INFO).count());
                self.controls.page = (self.controls.page
                    + usize::from(keys.pressed(KeyCode::PageDown)))
                .saturating_sub(usize::from(keys.pressed(KeyCode::PageUp)))
                .min(count.saturating_sub(1) / 16);
            }
            self.navigation.update(c, keys, info)?;
        } else {
            self.controls.demo_drag = None;
            self.navigation.interrupt(c, info)?;
        }
        self.recorder
            .advance(c, self.options.cl_video_pausewithdemo != 0)
    }
}
pub(super) fn draw(canvas: &Canvas, client: &Client, app: &App, info: rivive::PlaybackInfo) {
    if app.demo_panel.hidden {
        app.demo_panel.draw_indicators(canvas, app, info);
        return;
    }
    let area = timeline(canvas.size, app.navigation.offset);
    let z = area.w / 600.;
    canvas.rounded(area, 10. * z, app.hud.menu_color(true));
    app.demo_panel.draw_header(canvas, app, area);
    let fraction = if info.duration > 0. {
        (info.seconds / info.duration) as f32
    } else {
        0.
    };
    let mouse = if app.keys.overlay_open() || !app.keys.focused {
        Vec2::splat(-1.)
    } else {
        app.keys.cursor
    };
    if info.live {
        let b = live_button(area);
        canvas.rounded(
            b,
            5. * z,
            WHITE.with_alpha(if b.contains(mouse) { 0.75 } else { 0.5 }),
        );
        canvas.draw_circle(
            b.x + b.w * 0.5,
            b.y + b.h * 0.5,
            4. * z,
            if info.near_live {
                Color::from_hex(0xff5656)
            } else {
                MUTED
            },
        );
    }
    let bar = seek_bar(area, info.live);
    let width = bar.w - 10. * z;
    let pos = |n: f32| bar.x + 10. * z + width * n;
    canvas.rounded(bar, 5. * z, BLACK.with_alpha(0.5));
    canvas.rounded(
        Rect::new(bar.x, bar.y, pos(fraction) - bar.x, bar.h),
        5. * z,
        WHITE.with_alpha(0.5),
    );
    let slice = client.demo_slice();
    let sx = |t: f64| pos((t / info.duration.max(0.02)).clamp(0., 1.) as f32);
    let gold = Color::from_hex(0xffcd70);
    if let [Some(a), Some(b)] = slice {
        canvas.draw_rectangle(sx(a), bar.y, sx(b) - sx(a), bar.h, gold.with_alpha(0.48));
    }
    for t in slice.into_iter().flatten() {
        canvas.draw_rectangle(sx(t), bar.y, 1., bar.h, gold);
    }
    for marker in client.demo_markers() {
        canvas.draw_rectangle(pos(marker), bar.y, 1., bar.h, WHITE);
    }
    let clock = |s: f64| {
        let t = s as u64;
        if t >= 3600 {
            format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
        } else {
            format!("{:02}:{:02}", t / 60, t % 60)
        }
    };
    let label = format!("{} / {}", clock(info.seconds), clock(info.duration));
    let size = (10.5 * z).round() as u16;
    canvas.outlined(
        &label,
        bar.x + (bar.w - canvas.width(&label, size)) * 0.5,
        bar.y + 11. * z,
        size,
        WHITE,
    );
    let speed = format!("×{}", info.speed);
    let size = (14. * z).round() as u16;
    canvas.outlined(
        &speed,
        area.x + 405. * z - canvas.width(&speed, size) * 0.5,
        area.y + 40. * z,
        size,
        WHITE,
    );
    for (i, b) in slice_buttons(area).into_iter().enumerate() {
        button_icon(
            canvas,
            b,
            mouse,
            if i == 0 {
                Icon::CutStart
            } else {
                Icon::Connect
            },
            true,
        );
    }
    app.navigation.draw(canvas, area, mouse, info, app.locale);
    app.demo_panel.draw_cut(canvas, app);
}
