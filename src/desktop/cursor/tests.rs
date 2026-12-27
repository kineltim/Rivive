use super::*;
use rivive::{map::Document, snapshot::DDNET_CHARACTER};
use std::thread::sleep;
use winit::event::{DeviceId, ElementState, MouseButton, WindowEvent};

fn click(a: &mut App, button: MouseButton) {
    for state in [ElementState::Pressed, ElementState::Released] {
        a.keys.event(&WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            button,
            state,
        });
    }
}

fn app() -> App {
    let mut a = App::new(
        vec2(1280., 800.),
        Config {
            cache: None,
            ..Config::default()
        },
        None,
        true,
    );
    a.keys.focused = true;
    a
}

#[test]
fn cursor_zoom_preserves_aim_and_compensates_camera_motion() {
    let mut a = app();
    let pointer = a.cursor_screen();
    let aim = a.keys.target();
    for zoom in [0.5, 1., 2., 4.] {
        a.zoom = zoom;
        assert_eq!(a.cursor_screen(), pointer);
        a.controls.motion.goal = vec2(48., 0.);
        for offset in [0., 12., 44., 48.] {
            a.controls.motion.offset = vec2(offset, 0.);
            let view = View::new(a.controls.motion.offset, zoom, a.keys.size);
            let world = view.center + (a.cursor_screen() - view.half) / view.scale;
            let expected = vec2(48., 0.) + (aim - vec2(48., 0.)) * zoom;
            assert!(world.distance(expected) < 0.001);
            assert_eq!(a.keys.target(), aim);
        }
        a.controls.motion = Default::default();
    }
}

#[test]
fn cursor_samples_reset_and_clip() {
    let mut samples = Samples::default();
    for i in 0..16 {
        let at = 100 + 2 * i;
        let position = samples.sample(1, at, at as f64 + 1.25, vec2(i as f32 * 2., 0.));
        if i >= 3 {
            assert!((position.x - (i as f32 * 2. - 3.)).abs() < 0.0001);
        }
    }
    assert_eq!(samples.targets.len(), 8);
    let x = vec2(-200., 47.);
    assert_eq!(samples.sample(2, 132, 132., x), x);
    assert_eq!(samples.sample(2, 9, 9., Vec2::Y), Vec2::Y);
    assert_eq!(samples.sample(2, 9, 9.5, x), x);
    assert_eq!(samples.targets.len(), 1);
    let view = View::new(vec2(18., 30.), 1., vec2(1280., 800.));
    assert_eq!(project(view, view.center), (view.half, 1.));
    let (p, a) = project(view, vec2(10000., 30.));
    assert_eq!(a, 0.5);
    assert_eq!(p, vec2(1262., 400.));
}

fn pos(c: &Client) -> Option<[i32; 2]> {
    c.snapshot_position(c.snapshot()?.local_id()?)
}

fn wait(a: &mut App, label: &str, ready: impl Fn(&App) -> bool) -> Result<()> {
    let start = Instant::now();
    while !ready(a) {
        ensure!(
            start.elapsed() < Duration::from_secs(6),
            "{label}: main {:?}, partner {:?}, last message {:?}",
            pos(a.client.as_ref().unwrap()),
            a.dummy.as_ref().and_then(|d| pos(&d.client)),
            a.active_client().messages.back()
        );
        let view = View::new(Vec2::ZERO, a.view_zoom(), a.keys.size);
        a.update_players(view)?;
        a.sync_view(a.keys.size)?;
        a.keys.finish();
        sleep(Duration::from_millis(2));
    }
    Ok(())
}

#[test]
#[ignore = "requires DDNET_SERVER and loopback UDP"]
fn cursor_practice_both_connections() -> Result<()> {
    let map = Document::new(64, 16)?.playtest()?;
    let (_server, addr) = crate::test_server::start_map(
        &["sv_ddrace_tune_reset 0", "sv_team 3", "sv_practice 1"],
        Some(("Cursor", &map)),
    )?;
    let mut a = app();
    assert!(a.command("tp_to_cursor").is_err());
    a.command(&format!("connect {addr}"))?;
    wait(&mut a, "spawn", |a| {
        a.active_client().snapshots >= 6 && pos(a.active_client()).is_some()
    })?;
    let origin = pos(a.active_client()).unwrap();
    assert!(a.command("tp_dummy_to_cursor").is_err());
    assert!(a.command("tp_to_cursor 10 5").is_err());
    a.command("tp_to_cursor")?;
    wait(&mut a, "server refused before /practice", |a| {
        a.active_client()
            .messages
            .iter()
            .any(|m| m.contains("/practice turned on"))
    })?;
    assert_eq!(pos(a.active_client()), Some(origin));
    a.command("dummy_connect")?;
    wait(&mut a, "dummy spawn", |a| {
        a.dummy
            .as_ref()
            .is_some_and(|d| d.client.snapshots >= 6 && pos(&d.client).is_some())
    })?;
    a.client.as_mut().unwrap().say("/practice", false)?;
    a.dummy.as_mut().unwrap().client.say("/practice", false)?;
    let practice = |c: &Client| {
        let Some(s) = c.snapshot() else { return false };
        s.local_id()
            .and_then(|id| s.extended_get(DDNET_CHARACTER, id))
            .is_some_and(|ch| ch[0] & (1 << 22) != 0)
    };
    wait(&mut a, "practice flag", |a| {
        practice(a.active_client()) && practice(&a.dummy.as_ref().unwrap().client)
    })?;
    a.zoom = 2.;
    let first = [origin[0] + 200, origin[1]];
    let second = [origin[0] + 400, origin[1]];
    let third = [origin[0] + 600, origin[1]];
    a.command("bind j tp_dummy_to_cursor")?;
    a.keys.press(KeyCode::KeyJ, false, None);
    wait(&mut a, "move partner by bind", |a| {
        pos(&a.dummy.as_ref().unwrap().client) == Some(first)
    })?;
    a.keys.release_key(KeyCode::KeyJ);
    assert_eq!(pos(a.active_client()), Some(origin));
    a.command("cl_dummy 1")?;
    a.command("tp_dummy_to_cursor")?;
    wait(&mut a, "move main from dummy", |a| {
        pos(a.client.as_ref().unwrap()) == Some(second)
    })?;
    assert_eq!(pos(a.active_client()), Some(first));
    a.command("tp_to_cursor")?;
    wait(&mut a, "move active dummy", |a| {
        pos(a.active_client()) == Some(second)
    })?;
    a.command("cl_dummy 0")?;
    a.command("tp_to_cursor")?;
    wait(&mut a, "move main", |a| {
        pos(a.active_client()) == Some(third)
    })?;
    assert_eq!(pos(&a.dummy.as_ref().unwrap().client), Some(second));
    println!("Practice cursor: {origin:?} -> {first:?} -> {second:?} -> {third:?}");
    Ok(())
}

#[test]
#[ignore = "requires DDNET_SERVER and loopback UDP"]
fn recorded_camera_follows_only_the_original_demo_view() -> Result<()> {
    let (_server, addr) = crate::test_server::start()?;
    let mut a = app();
    a.command(&format!("connect {addr}"))?;
    wait(&mut a, "camera info", |a| {
        a.active_client()
            .snapshot()
            .and_then(Snapshot::camera_info)
            .is_some()
    })?;
    let live = a.active_client().snapshot().unwrap().camera_info();
    a.zoom = 1.75;
    a.keys.camera.cl_mouse_followfactor = 50;
    a.sync_view(a.keys.size)?;
    let path = std::env::temp_dir().join(format!("camera-{}.demo", uuid::Uuid::new_v4()));
    let c = a.client.as_mut().unwrap();
    c.start_recording(&path)?;
    assert_eq!(c.snapshot().unwrap().camera_info(), live);
    let n = c.snapshots;
    wait(&mut a, "record camera", |a| {
        a.active_client().snapshots >= n + 6
    })?;
    a.client.as_mut().unwrap().stop_recording()?;
    a.zoom = 1.;
    a.open_demo(&path)?;
    a.client.as_mut().unwrap().pause_demo(true)?;
    assert_eq!(
        a.active_client().snapshot().unwrap().camera_info(),
        Some([1750, 0, 50])
    );
    assert_eq!(a.zoom_target(), 1.75);
    a.toggle_auto_camera();
    assert_eq!(a.zoom_target(), 1.);
    assert!(!a.controls.spec_lock);
    a.toggle_auto_camera();
    assert_eq!(a.zoom_target(), 1.75);
    a.command("spectate -1")?;
    assert_eq!(a.zoom_target(), 1.);
    a.command("spectate -2")?;
    assert_eq!(a.zoom_target(), 1.75);
    a.change_zoom("zoom+", "")?;
    assert_eq!(a.zoom_target(), a.zoom);
    a.change_zoom("zoom", "")?;
    assert_eq!(a.zoom_target(), 1.75);
    a.toggle_auto_camera();
    click(&mut a, MouseButton::Right);
    a.update_demo()?;
    a.keys.finish();
    assert_eq!(a.zoom_target(), 1.75);
    click(&mut a, MouseButton::Left);
    a.update_demo()?;
    a.keys.finish();
    assert!(a.controls.camera.is_some());
    click(&mut a, MouseButton::Left);
    a.update_demo()?;
    a.keys.finish();
    assert!(a.controls.demo_target.is_some());
    assert!(a.active_client().playback().unwrap().paused);
    a.disconnect();
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
#[ignore = "requires DDNET_SERVER and loopback UDP"]
fn cursor_spectator_receives_real_aim() -> Result<()> {
    let (_server, addr) = crate::test_server::start_with(&["sv_spamprotection 0"])?;
    let mut a = app();
    a.zoom = 1.5;
    a.command(&format!("connect {addr}"))?;
    wait(&mut a, "spawn", |a| a.active_client().snapshots >= 6)?;
    let id = a.active_client().snapshot().unwrap().local_id().unwrap();
    a.command("dummy_connect")?;
    wait(&mut a, "dummy spawn", |a| {
        a.dummy.as_ref().is_some_and(|d| d.client.snapshots >= 5)
    })?;
    a.command("cl_dummy 1")?;
    a.command("team -1")?;
    wait(&mut a, "spectate", |a| {
        a.active_client().snapshot().is_some_and(|s| s.spectating())
    })?;
    a.dummy.as_mut().unwrap().client.follow(Some(id))?;
    wait(&mut a, "follow", |a| {
        a.active_client().snapshot().is_some_and(|s| {
            s.spectator_view().is_some_and(|v| v.0 == id) && s.camera_info() == Some([1500, 0, 0])
        })
    })?;
    a.toggle_auto_camera();
    assert_eq!(a.keys.camera.cl_spec_auto_sync, 1);
    assert!(
        a.available_camera().is_none(),
        "the main player is local to the dummy"
    );
    a.toggle_auto_camera();
    assert_eq!(a.keys.camera.cl_spec_auto_sync, 0);
    // Keep both sockets alive but let a separate viewer own the spectator.
    let mut viewer = app();
    viewer.client = Some(a.dummy.take().unwrap().client);
    viewer.keys.camera.cl_smooth_spectating_time = 0;
    viewer.keys.camera.cl_smooth_zoom_time = 0;
    viewer.toggle_auto_camera();
    assert_eq!(viewer.synced_camera(), Some([1500, 0, 0]));
    viewer.advance_zoom();
    assert_eq!(viewer.view_zoom(), 1.5);
    viewer.toggle_auto_camera();
    assert_eq!(viewer.keys.camera.cl_spec_auto_sync, 1);
    assert!(viewer.synced_camera().is_none());
    viewer.advance_zoom();
    assert_eq!(viewer.view_zoom(), 1.);
    viewer.toggle_auto_camera();
    assert_eq!(viewer.keys.camera.cl_spec_auto_sync, 0);
    viewer.toggle_auto_camera();
    viewer.keys.dt = 0.125;
    viewer.advance_zoom();
    assert!(viewer.view_zoom() > 1. && viewer.view_zoom() < 1.5);
    viewer.advance_zoom();
    assert_eq!(viewer.view_zoom(), 1.5);
    let mut a = viewer;
    let mut samples = Samples::default();
    let sample = |a: &App, samples: &mut Samples| {
        let c = a.active_client();
        let now = Instant::now();
        let s = c.snapshot().unwrap();
        let p = Vec2::from(c.render_pose(id, now).unwrap().position);
        samples.follow(a, c, s, View::new(p, 1., a.keys.size), now)
    };
    let target = a
        .active_client()
        .cursor_target(id)
        .context("observer missing aim")?;
    assert_eq!(target, [100., 0.]);
    let (_, point, alpha) = sample(&a, &mut samples).context("cursor missing")?;
    assert_eq!(alpha, 1.);
    let expected = View::new(Vec2::ZERO, 1., a.keys.size).screen(vec2(150., 0.));
    assert!(point.distance(expected) < 0.001);
    a.command("cl_spec_cursor 0")?;
    assert!(sample(&a, &mut samples).is_none());
    a.command("cl_spec_cursor 1")?;
    assert!(sample(&a, &mut samples).is_some());
    a.toggle_auto_camera();
    a.command("cl_spectator_mouseclicks 0")?;
    click(&mut a, MouseButton::Right);
    wait(&mut a, "reset camera", |a| a.synced_camera().is_some())?;
    click(&mut a, MouseButton::Left);
    let n = a.active_client().snapshots;
    wait(&mut a, "ignore click", |a| {
        a.active_client().snapshots >= n + 5
    })?;
    assert!(sample(&a, &mut samples).is_some());
    a.command("cl_spectator_mouseclicks 1")?;
    click(&mut a, MouseButton::Left);
    wait(&mut a, "free camera", |a| {
        a.active_client()
            .snapshot()
            .is_some_and(|s| s.spectator_view().is_some_and(|v| v.0 < 0))
    })?;
    assert!(sample(&a, &mut samples).is_none());
    click(&mut a, MouseButton::Left);
    wait(&mut a, "closest tee", |a| {
        a.active_client()
            .snapshot()
            .is_some_and(|s| s.spectator_view().is_some_and(|v| v.0 == id))
    })?;
    Ok(())
}

#[test]
#[ignore = "requires DDNET_SERVER and loopback UDP"]
fn local_practice_on_spawn() -> Result<()> {
    let mut a = app();
    let map = Document::new(32, 16)?.playtest()?;
    a.local = Some(local::Local::launch(
        &map,
        "Practice",
        local::Options {
            practice: true,
            ..Default::default()
        },
    )?);
    let start = Instant::now();
    while a.client.is_none() {
        ensure!(
            start.elapsed() < Duration::from_secs(8),
            "missing local server"
        );
        a.poll_local()?;
        sleep(Duration::from_millis(5));
    }
    wait(&mut a, "practice from F5", |a| {
        let c = a.active_client();
        c.snapshots >= 6
            && c.snapshot().is_some_and(|s| {
                s.local_id()
                    .and_then(|id| s.extended_get(DDNET_CHARACTER, id))
                    .is_some_and(|v| v[0] & (1 << 22) != 0)
            })
    })?;
    let [x, y] = pos(a.active_client()).unwrap();
    a.command("tp_to_cursor")?;
    wait(&mut a, "practice teleport without team command", |a| {
        pos(a.active_client()) == Some([x + 100, y])
    })?;
    a.disconnect();
    assert!(a.local.is_none());
    Ok(())
}
