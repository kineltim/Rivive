use super::input::Capture;
use super::*;
use std::sync::Arc;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, DeviceId, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

// Shorter than the default 10 ms prediction margin. The prediction clock
// still sends at most one input per tick, independent of this poll interval.
const NETWORK_INTERVAL: Duration = Duration::from_millis(4);

mod pacing;
use pacing::Pacing;

struct Session {
    presenter: Option<vulkan::Presenter>,
    window: Arc<Window>,
    renderer: Renderer,
    controller: controller::Driver,
    audio: audio::Output,
    app: App,
    prefs: Option<prefs::Preferences>,
    last_frame: Instant,
    pacing: Pacing,
    last_input: Instant,
    last_tick: Instant,
    next_network: Instant,
    fps_start: Instant,
    frames: u32,
    hidden: bool,
    restart: bool,
    notifications: notifications::Desktop,
    discord: discord::Presence,

    zero_size: bool,
}
impl App {
    fn confirm_exit(&mut self) -> bool {
        if self.confirm_documents() {
            return true;
        }
        self.keys.confirmation = None;
        self.keys.binding = None;
        self.keys.console_open = false;
        self.keys.reset();
        false
    }
}
impl Session {
    fn new(
        event_loop: &ActiveEventLoop,
        config: Config,
        server: Option<String>,
        muted: bool,
        demo: Option<std::path::PathBuf>,
    ) -> Result<Self> {
        let pixels =
            image::load_from_memory(include_bytes!("../../assets/rivive.png"))?.into_rgba8();
        let (w, h) = pixels.dimensions();
        let icon = winit::window::Icon::from_rgba(pixels.into_raw(), w, h)?;
        let attrs = Window::default_attributes()
            .with_title("Rivive - DDNet Rust - Alpha")
            .with_inner_size(LogicalSize::new(1280, 800))
            .with_min_inner_size(winit::dpi::PhysicalSize::new(320, 240));
        #[cfg(target_os = "windows")]
        let attrs = winit::platform::windows::WindowAttributesExtWindows::with_taskbar_icon(
            attrs,
            Some(icon.clone()),
        );
        // winit shares the application name between Wayland app_id and X11 WM_CLASS.
        #[cfg(target_os = "linux")]
        let attrs = winit::platform::wayland::WindowAttributesExtWayland::with_name(
            attrs, "rivive", "rivive",
        );
        let window = Arc::new(event_loop.create_window(attrs.with_window_icon(Some(icon)))?);
        let size = window.inner_size();
        let size = vec2(size.width as f32, size.height as f32).max(Vec2::ONE);
        let mut app = App::new(size, config, server.as_deref(), muted);
        let prefs = prefs::Preferences::startup(&mut app, server.is_none() && demo.is_none());
        prefs.apply(&mut app);
        let gpu = vulkan::Gpu::with_adapter(
            Some(window.clone()),
            prefs.backend(),
            prefs.gpu_name(),
            &mut app.options,
            &mut app.display.analysis,
        )?;
        window.set_title(&format!(
            "Rivive - DDNet Rust ({}) - Alpha",
            gpu.backend.name
        ));
        let mut renderer = Renderer::new(Canvas::new(gpu, app.keys.size)?)?;
        if let Err(e) = demos::init_directories() {
            eprintln!("Demo directories: {e}");
        }
        app.keys.focused = window.has_focus();
        renderer.load_custom(&mut app);
        app.console.start_logging(app.options.logappend != 0);
        app.display.active_backend = renderer.canvas.gpu.backend;
        app.display.startup_backend = app.display.backend;
        app.display.startup_gpu.clone_from(&app.display.gpu_name);
        app.display.startup_samples = app.options.gfx_fsaa_samples;
        app.console.debug(format!(
            "{}: {}",
            app.display.active_backend.name, renderer.canvas.gpu.adapter_name
        ));
        app.display
            .adapters
            .clone_from(&renderer.canvas.gpu.adapters);
        app.display
            .active_gpu
            .clone_from(&renderer.canvas.gpu.adapter_name);
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::ActiveEventLoopExtWayland;
            app.display.wayland = event_loop.is_wayland();
        }
        if let Err(e) = app.load_touch(false) {
            app.console.error(format!("touch_controls.json · {e:#}"));
        }
        if let Some(path) = demo {
            app.open_demo(&path)?;
        } else if server.is_some() {
            app.connect();
        } else if app.options.cl_skip_start_menu != 0 {
            app.browsing = true;
            app.browser.refresh();
        }
        let now = Instant::now();
        Ok(Self {
            window,
            // DXGI may send synchronous window messages during present/resize.
            // winit also requires the GUI thread to reacquire a lost HWND.
            presenter: if cfg!(windows) {
                None
            } else {
                Some(vulkan::Presenter::new(&mut renderer.canvas.gpu)?)
            },
            renderer,
            controller: Default::default(),
            audio: Default::default(),
            app,
            prefs: Some(prefs),
            last_frame: now,
            pacing: Pacing::new(now),
            last_input: now,
            last_tick: now,
            next_network: now,
            fps_start: now,
            frames: 0,
            hidden: false,
            restart: false,
            notifications: Default::default(),
            discord: Default::default(),

            zero_size: false,
        })
    }
    fn live(&self) -> bool {
        self.app
            .client
            .as_ref()
            .is_some_and(|c| c.playback().is_none())
    }
    fn active(&self) -> bool {
        !self.hidden && !self.zero_size && self.app.keys.focused
    }
    fn poll_network(&mut self) {
        if self.live()
            && let Err(e) = self.app.update_network(None)
        {
            self.app.connection_failed(e);
        }
    }
    fn run_due(&mut self, now: Instant) -> Result<bool> {
        let active = self.active();
        let app = &self.app;
        let visible =
            !self.hidden && !self.zero_size && (active || app.options.gfx_backgroundrender != 0);
        let recording = app.recorder.active();
        let rate = app.options.update_rate(active);
        let graphics = if recording || !visible {
            0
        } else {
            app.keys.camera.gfx_refresh_rate
        };
        let update = self.pacing.update(now, rate, graphics);
        if let Some(presenter) = &mut self.presenter {
            self.frames += presenter.completed()?;
        }
        let elapsed = now - self.fps_start;
        if elapsed >= Duration::from_millis(500) {
            self.renderer.canvas.fps = (self.frames as f32 / elapsed.as_secs_f32()).round() as u32;
            self.fps_start = now;
            self.frames = 0;
        }
        let present = visible
            && self.presenter.as_ref().is_none_or(|presenter| {
                presenter.ready(!recording && app.options.gfx_asyncrender_old != 0)
            })
            && self.pacing.render(now, update);
        if update {
            self.update(now);
        }
        if update || present {
            self.next_network = now + NETWORK_INTERVAL;
            return self.tick(now, present);
        }
        if now >= self.next_network && self.network_wakeup() {
            self.next_network = now + NETWORK_INTERVAL;
            self.poll_network();
        }
        Ok(true)
    }
    fn network_wakeup(&self) -> bool {
        (self.active() || self.app.options.cl_refresh_rate_inactive == 0) && self.live()
    }
    fn update(&mut self, now: Instant) {
        let app = &mut self.app;
        #[cfg(target_os = "linux")]
        app.poll_input_fifo();
        app.poll_replay();
        app.poll_video();
        app.poll_menu_server();
        if let Err(e) = app.poll_local() {
            app.local = None;
            app.error = e.to_string();
            if let Some(editor) = &mut app.editor {
                editor.status = e.to_string();
            }
        }
        app.keys.dt = (now - self.last_input).as_secs_f32();
        self.last_input = now;
        app.keys.sub_tick_aiming = app.options.cl_sub_tick_aiming != 0;
        let cursor = app.keys.cursor;
        if app.editor.is_none() {
            app.update_touch();
        }
        self.controller.poll(app);
        if app.keys.cursor != cursor && !app.keys.menu_cursor() {
            let p = app.keys.cursor;
            let _ = self
                .window
                .set_cursor_position(winit::dpi::PhysicalPosition::new(p.x as f64, p.y as f64));
        }
        self.audio.update(
            now,
            app.options.snd_rate as u32,
            app.options.snd_buffer_size as u32,
            app.options.cl_threadsoundloading != 0,
        );
        if let Some(audio) = self.audio.as_ref() {
            let mut levels = app.levels;
            if app.options.snd_game == 0 {
                levels.game = 0;
            }
            if app.options.snd_enable_music == 0 {
                levels.music = 0;
            }
            if let Some(id) = app.settings.preview_sound.take() {
                audio.play(rivive::SoundEvent::global(id));
            }
            audio.set_levels(
                levels,
                app.muted || (app.options.snd_nonactive_mute != 0 && !app.keys.focused),
                app.client.is_none(),
            );
        }
    }
    fn tick(&mut self, now: Instant, present: bool) -> Result<bool> {
        let app = &mut self.app;
        if app.client.is_some() {
            app.round_report(now);
        }
        // Menus, overlays and the editor consume input while building their
        // geometry. Keep pending edges until that pass. Gameplay samples the
        // controls on every update, even while the presenter is busy.
        let draw = present || app.recorder.active() || app.screenshot.needs_frame();
        if !draw
            && !app.console.quit
            && !app.console.minimize
            && (app.client.is_none() || app.editor.is_some() || app.keys.overlay_open())
        {
            self.poll_network();
            return Ok(true);
        }
        app.keys.dt = (now - self.last_tick).as_secs_f32();
        self.last_tick = now;
        let frame_time = now - self.last_frame;
        if draw {
            self.renderer.update_packs(app);
            if app.reload_skins {
                self.renderer.load_custom(app);
            }
            self.renderer.update_skins(app, now);
            app.step_benchmark(now, frame_time);
            self.last_frame = now;
        }
        app.sync_network_log();
        if let Some(prefs) = app.poll_import() {
            self.prefs = Some(prefs);
        }
        if app.confirm_input() && app.confirm_exit() {
            self.restart = std::mem::take(&mut app.console.restart);
            return Ok(false);
        }
        app.keys.demo_keys =
            app.client.as_ref().and_then(Client::playback).is_some() && !app.keys.overlay_open();
        if app.keys.ctrl_pressed(KeyCode::KeyE)
            && app.keys.shift_pressed(KeyCode::KeyE)
            && !app.keys.overlay_open()
            && app.controls.chat.is_none()
        {
            if app.editor.is_some() {
                app.hide_editor();
            } else if let Err(err) = app.editor_command("editor", "") {
                app.error = err.to_string();
            }
        }
        if app.editor.is_some() {
            app.console_input();
        } else if app.keys.confirmation.is_none() && !app.demo_dialog_input() {
            if app.keys.binding.is_some() {
                app.controls_input();
            } else {
                app.scoreboard_input();
                app.pause_input();
                app.settings_shortcuts();
                app.pause_shortcuts();
                if !app.keys.game_menu {
                    app.console_input();
                    app.volume_input();
                }
            }
        }
        if std::mem::take(&mut app.console.quit) {
            let restart = std::mem::take(&mut app.console.restart);
            if (!restart
                || app.editor.is_some()
                || !app.ask_to_leave(confirmation::Request::Restart))
                && app.confirm_exit()
            {
                self.restart = restart;
                return Ok(false);
            }
        }
        if std::mem::take(&mut app.console.minimize) {
            self.window.set_minimized(true);
        }
        if app.keys.pressed(KeyCode::F11) {
            app.toggle_fullscreen();
        }
        app.sync_display(&self.window, now);
        let online = app.editor.is_none()
            && app
                .client
                .as_ref()
                .is_some_and(|c| c.state() == State::Online && c.playback().is_none());
        if app.start_settings && app.keys.overlay_open() && !app.keys.game_menu {
            app.settings.values = serde_json::Value::Null;
        }
        app.settings_input(online);
        if online && app.controls.chat.is_none() && !app.keys.overlay_open() {
            let shortcut = |key| app.keys.ctrl_pressed(key) && app.keys.shift_pressed(key);
            if shortcut(KeyCode::KeyD) {
                app.options.debug ^= 1;
            }
            if shortcut(KeyCode::KeyG) {
                app.diagnostics.graphs ^= 1;
                app.diagnostics.reset();
            }
            if app.keys.hit(Action::SaveReplay) {
                let message = app
                    .demo_command("save_replay", "")
                    .unwrap_or_else(|e| e.to_string());
                app.notice = Some((message, now));
            }
            if app.keys.mouse_capture_pressed() || (app.keys.released && app.keys.clicked()) {
                app.keys.released = !app.keys.released;
                app.keys.reset();
            }
            if app.keys.hit(Action::SensDown) || app.keys.hit(Action::SensUp) {
                let step = if app.keys.hit(Action::SensDown) {
                    if app.keys.sensitivity <= 0.101 {
                        -0.01
                    } else {
                        -0.1
                    }
                } else {
                    if app.keys.sensitivity < 0.099 {
                        0.01
                    } else {
                        0.1
                    }
                };
                app.keys.sensitivity = ((app.keys.sensitivity + step) * 100.)
                    .round()
                    .clamp(1., input::MOUSE_SENS_MAX as f32)
                    / 100.;
                app.notice = Some((
                    format!(
                        "{}   {:.0}%",
                        language(app.locale)("Mouse sensitivity", "Чувствительность мыши"),
                        app.keys.sensitivity * 100.
                    ),
                    now,
                ));
            }
        }
        // Winit delivers the physical pixel size to Keys::event before
        // drawing. Avoid two synchronous X11 geometry queries per frame.
        let previous_hover = if draw {
            self.renderer.canvas.begin(app.keys.size);
            app.menu_hover.take()
        } else {
            None
        };
        if app.editor.is_some() {
            if app.client.as_ref().is_some_and(|c| c.playback().is_none()) {
                if let Err(err) = app.update_network(None) {
                    app.connection_failed(err);
                } else {
                    app.process_server_text();
                    app.store_team_saves();
                }
            }
            if draw {
                self.renderer.edit_map(app);
            }
        } else if app.client.is_some() {
            if let Err(e) = app.play(
                &mut self.renderer,
                self.audio.as_ref(),
                draw.then_some(frame_time),
            ) {
                app.connection_failed(e);
            }
        } else if !draw {
            return Ok(true);
        } else if !self.renderer.menu(app)
            && !app.ask_to_leave(confirmation::Request::Quit)
            && app.confirm_exit()
        {
            return Ok(false);
        }
        let online = app.editor.is_none()
            && app
                .client
                .as_ref()
                .is_some_and(|c| c.state() == State::Online && c.playback().is_none());
        if let Some(c) = &mut app.client {
            if let Some((addr, latency)) = c.take_server_latency() {
                app.browser
                    .record_ping(addr, browser::Ping::Measured(latency.as_millis()));
            }
            if let Some(reply) = c.take_ping_reply() {
                match reply {
                    Ok(t) => app.console.print(format!(
                        "{}  {:.2} {}",
                        language(app.locale)("Latency", "Задержка"),
                        t.as_secs_f64() * 1000.,
                        language(app.locale)("ms", "мс")
                    )),
                    Err(_) => app
                        .console
                        .warn(language(app.locale)("Ping timed out", "Нет ответа на ping")),
                }
            }
        }
        self.discord.update(app, now);
        if self.notifications.update(app) {
            self.window
                .request_user_attention(Some(winit::window::UserAttentionType::Informational));
        }
        // Capture the world before drawing either console, including RCON prompts.
        if !app.keys.overlay_open()
            && app.controls.chat.is_none()
            && app.keys.hit(Action::Screenshot)
            && let Err(e) = app.screenshot.request("")
        {
            app.notice = Some((e.to_string(), now));
        }
        if draw {
            let status = match app.screenshot.tick(&mut self.renderer.canvas) {
                Ok(None) => None,
                Ok(Some(path)) => Some(format!(
                    "{}  {}",
                    language(app.locale)("Screenshot", "Снимок"),
                    path.display()
                )),
                Err(e) => Some(format!(
                    "{}  {e:#}",
                    language(app.locale)("Screenshot failed", "Ошибка снимка")
                )),
            };
            if let Some(line) = status {
                app.console.print(&line);
                app.notice = Some((line, now));
            }
            if app.keys.confirmation.is_some() {
                app.draw_confirmation(&self.renderer.canvas);
            } else if app.keys.game_menu {
                app.draw_pause(&self.renderer);
            } else if app.keys.console_open {
                let console = if app.remote.open {
                    &mut app.remote.console
                } else {
                    &mut app.console
                };
                console.draw(&self.renderer.canvas, app.locale, &app.keys, &app.options);
            }
            if let Some(old) = previous_hover
                && app.menu_hover.is_some_and(|v| v.0 == old.0)
            {
                app.menu_hover = Some(old);
            }
            if app.keys.confirmation.is_none() && !app.keys.console_open && app.editor.is_none() {
                self.renderer.menu_hint(app);
            }
            app.draw_back(&self.renderer.canvas);
        }
        let capture = if self.hidden || self.zero_size {
            Capture::Free
        } else if !online || app.keys.overlay_open() || app.editor.is_some() {
            Capture::Menu
        } else if app.controls.chat.is_some() {
            Capture::Chat
        } else {
            Capture::Game
        };
        app.keys.capture(&self.window, capture);
        if draw && app.keys.menu_cursor() && (!app.demo_panel.hidden || app.keys.overlay_open()) {
            let c = &self.renderer.canvas;
            c.screen_layout();
            let size = Vec2::splat(c.size.y * (24. / 600.));
            c.sprite(
                &self.renderer.gui_cursor,
                Rect::new(0., 0., 64., 64.),
                app.keys.cursor + size * 0.5,
                size,
                0.,
                false,
                WHITE,
            );
        }
        app.keys.update_ime(
            &self.window,
            !self.hidden && !self.zero_size,
            (online && !app.keys.overlay_open()).then_some(app.controls.chat.is_some()),
            app.options.inp_ime_native_ui != 0,
        );
        app.keys.finish();
        if present {
            let canvas = &mut self.renderer.canvas;
            let vsync = app.keys.camera.gfx_vsync != 0;
            canvas.gpu.set_vsync(vsync);
            if let Some(presenter) = &mut self.presenter {
                presenter.submit(canvas.frame.get_mut(), app.keys.drawable, vsync)?;
            } else {
                self.frames += u32::from(
                    canvas
                        .gpu
                        .present(canvas.frame.get_mut(), app.keys.drawable)?,
                );
            }
        }
        Ok(true)
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.app.keys.capture(&self.window, Capture::Free);
        self.app.settings_input(false);
        if let Some(prefs) = self.prefs.take()
            && let Err(e) = prefs.save(&self.app)
        {
            eprintln!("Cannot save preferences: {e}");
        }
    }
}

struct Runtime {
    startup: Option<(Config, Option<String>, bool, Option<std::path::PathBuf>)>,
    session: Option<Session>,
    error: Option<anyhow::Error>,
}
impl ApplicationHandler for Runtime {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let Some((config, server, muted, demo)) = self.startup.take() else {
            return;
        };
        match Session::new(el, config, server, muted, demo) {
            Ok(session) => self.session = Some(session),
            Err(e) => {
                self.error = Some(e);
                el.exit();
            }
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(s) = self.session.as_mut() else {
            return;
        };
        if s.window.id() != id {
            return;
        }
        if let WindowEvent::KeyboardInput { event, .. } = &event
            && event.state.is_pressed()
            && s.app.keys.ime_press(event.physical_key)
        {
            return;
        }
        if s.app.editor.is_none() && (s.app.alert_input(&event) || s.app.welcome_input(&event))
            || s.app.back_input(&event)
        {
            return;
        }
        if s.app.editor.is_none()
            && let WindowEvent::Touch(t) = &event
        {
            s.app.touch_event(t);
        }
        s.app.keys.keyboard.configure(&s.app.options);
        s.app.keys.event(&event);
        if matches!(
            event,
            WindowEvent::Focused(false) | WindowEvent::Occluded(true)
        ) {
            s.app.keys.update_ime(&s.window, false, None, false);
        }
        if let WindowEvent::Ime(winit::event::Ime::Commit(_)) = &event
            && s.app.keys.focused
            && s.app.keys.console_open
        {
            s.app.console_key_input();
        }
        if let WindowEvent::KeyboardInput {
            event,
            is_synthetic: false,
            ..
        } = &event
            && event.state.is_pressed()
            && s.app.keys.focused
        {
            s.app.console_key_input();
        }
        match event {
            WindowEvent::CloseRequested => {
                if (s.app.editor.is_some() || !s.app.ask_to_leave(confirmation::Request::Quit))
                    && s.app.confirm_exit()
                {
                    el.exit();
                }
            }
            WindowEvent::Destroyed => el.exit(),
            WindowEvent::Focused(false) => s.app.keys.capture(&s.window, Capture::Free),
            WindowEvent::Occluded(hidden) => {
                s.hidden = hidden;
                s.pacing = Pacing::new(Instant::now());
                if hidden {
                    s.app.keys.capture(&s.window, Capture::Free);
                }
            }
            WindowEvent::Resized(size) => {
                s.zero_size = size.width == 0 || size.height == 0;
                s.pacing = Pacing::new(Instant::now());
            }
            WindowEvent::Focused(true) => s.pacing = Pacing::new(Instant::now()),
            _ => {}
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        let Some(s) = self.session.as_mut() else {
            return;
        };
        #[cfg(target_os = "linux")]
        let x11 = !s.app.display.wayland;
        #[cfg(not(target_os = "linux"))]
        let x11 = false;
        match event {
            DeviceEvent::MouseMotion { delta } => {
                s.app.keys.raw_motion(id, delta, x11);
                s.app.back_motion();
            }
            DeviceEvent::Button { button, state } if x11 && s.app.keys.focused => {
                s.app.keys.x11_button(id, button, state.is_pressed());
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(s) = self.session.as_mut() else {
            return;
        };
        if el.exiting() {
            return;
        }
        match s.run_due(Instant::now()) {
            Ok(true) => {}
            Ok(false) => el.exit(),
            Err(e) => {
                self.error = Some(e);
                el.exit();
            }
        }
        let mut wake = s.pacing.wake();
        if s.network_wakeup() {
            wake = wake.min(s.next_network);
        }
        el.set_control_flow(if wake <= Instant::now() {
            ControlFlow::Poll
        } else {
            ControlFlow::WaitUntil(wake)
        });
    }
}
pub fn run(
    mut config: Config,
    server: Option<String>,
    muted: bool,
    demo: Option<std::path::PathBuf>,
) -> Result<()> {
    config.visuals = true;
    diagnostics::install_logger();
    if let Err(e) = ddnet::copy_profile() {
        eprintln!("DDNet profile: {e:#}");
    }
    let mut runtime = Runtime {
        startup: Some((config, server, muted, demo)),
        session: None,
        error: None,
    };
    EventLoop::new()?.run_app(&mut runtime)?;
    if let Some(e) = runtime.error {
        return Err(e);
    }
    if runtime.session.as_ref().is_some_and(|s| s.restart) {
        // Drop writes preferences and closes the old connection. Restart in
        // the menu without replaying the original address or CLI arguments.
        drop(runtime.session.take());
        std::process::Command::new(std::env::current_exe()?)
            .env_remove("RIVIVE_PASSWORD")
            .env_remove("RIVIVE_BACKEND")
            .spawn()?;
    }
    Ok(())
}
