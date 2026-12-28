use super::*;
use winit::event::MouseButton;

#[test]
#[ignore = "requires DDNET_SERVER and loopback UDP"]
fn triple_fly() -> Result<()> {
    // Drop each new arrival onto the previous tee. No platform, ceiling,
    // tuning or other source of lift in the flight path.
    let mut map = rivive::map::Document::new(32, 80)?;
    map.set(76 * 32 + 2, [0, 0])?;
    map.set(70 * 32 + 16, [192, 0])?;
    let (_server, addr) = crate::test_server::start_map(
        &["sv_max_clients_per_ip 4"],
        Some(("Triple", &map.playtest()?)),
    )?;
    let config = || Config {
        cache: None,
        ..Default::default()
    };
    let mut passenger = Client::connect(addr, config())?;
    let start = Instant::now();
    while passenger.snapshots < 18 {
        ensure!(start.elapsed().as_secs() < 6);
        passenger.update(&Input::default())?;
        sleep(Duration::from_millis(2));
    }
    let mut a = App::new(vec2(1024., 720.), config(), None, true);
    a.keys.focused = true;
    a.command(&format!("connect {addr}"))?;
    let view = View::new(Vec2::ZERO, 1., a.keys.size);
    let mut launch = None;
    let mut prev = -1;
    let mut held = false;
    let mut hook = false;
    let mut last_press = -20;
    let mut hits = Vec::new();
    let mut chains = 0;
    let mut linked = false;
    let mut best = 0;
    while start.elapsed().as_secs() < 20 {
        passenger.update(&Input::default())?;
        if a.dummy.is_none() && a.client.as_ref().unwrap().snapshots >= 18 {
            a.controls.select_weapon(1);
            a.command("dummy_connect")?;
        }
        if launch.is_none() && a.dummy.as_ref().is_some_and(|d| d.client.snapshots >= 24) {
            // Dummy leads, Main hammers upward, both copy the downward hook.
            a.command("cl_dummy 1")?;
            a.command("cl_dummy_copy_moves 1")?;
            a.keys.bindings.bind("w", "+toggle cl_dummy_hammer 1 0")?;
            let s = a.active_client().snapshot().unwrap();
            let ids = [
                s.local_id().unwrap(),
                a.client
                    .as_ref()
                    .unwrap()
                    .snapshot()
                    .unwrap()
                    .local_id()
                    .unwrap(),
                passenger.snapshot().unwrap().local_id().unwrap(),
            ];
            let y = ids.map(|id| s.get(CHARACTER, id).unwrap()[2]);
            ensure!(y[0] < y[1] && y[1] < y[2], "spawn order: {y:?}");
            launch = Some((a.active_client().last_input_tick().unwrap(), ids, y));
        }
        if let Some((t, ids, y)) = launch {
            let elapsed = a.active_client().last_input_tick().unwrap() - t;
            let s = a.active_client().snapshot().unwrap();
            let [top, mid, bottom] = ids.map(|id| s.get(CHARACTER, id).unwrap());
            let gap = mid[2] - top[2];
            if s.tick != prev {
                prev = s.tick;
                let rise = [y[0] - top[2], y[1] - mid[2], y[2] - bottom[2]];
                let dy = [top[14], mid[14]];
                let chain = top[8] == ids[1] && mid[8] == ids[2];
                ensure!(bottom[8] == -1 && bottom[21] == 0 && top[21] == 0);
                if chain {
                    ensure!(
                        dy == [256, 256] && top[13] == 0 && mid[13] == 0,
                        "hook direction: {dy:?}"
                    );
                    chains += usize::from(!linked);
                    best = best.max(*rise.iter().min().unwrap());
                }
                linked = chain;
                // 0.6 HammerHit events carry a position but no owner. Main
                // is the only attacker; count distinct hits above its centre.
                if mid[19] == 0
                    && mid[21] > 0
                    && hits.last() != Some(&mid[21])
                    && s.objects(16).any(|(_, hit)| hit[1] < mid[2])
                {
                    hits.push(mid[21]);
                }
                if chain
                    && rise.iter().all(|&h| h >= 16 * 32)
                    && hits.len() >= 4
                    && chains >= 3
                    && !held
                {
                    println!(
                        "Triple Fly: ids (Dummy, Main, passenger) {ids:?}, tick {}, rise {rise:?}, hook dy {dy:?}, linked {chains} times, hammer hits {hits:?}",
                        s.tick - t
                    );
                    return Ok(());
                }
                ensure!(
                    elapsed < 450,
                    "best rise {best}, chains {chains}, hits {hits:?}"
                );
            }
            a.keys.aim = vec2(0., 200.);
            // Tap W when back in reach after the 16-tick hammer reload.
            if elapsed - last_press >= 18 && gap <= 60 {
                last_press = elapsed;
            }
            let w = elapsed - last_press < 5;
            if w != held {
                if w {
                    a.keys.press(KeyCode::KeyW, false, None);
                } else {
                    a.keys.release_key(KeyCode::KeyW);
                }
                a.settings_input(true);
                held = w;
                ensure!(a.dummy.as_ref().unwrap().actions() == [w, true]);
            }
            // Rehook before the server's hook timeout.
            let h = elapsed % 42 < 40;
            if h != hook {
                mouse(&mut a.keys, MouseButton::Right, h);
                hook = h;
            }
        }
        a.update_players(view)?;
        a.keys.finish();
        sleep(Duration::from_millis(2));
    }
    anyhow::bail!("timeout: best rise {best}, chains {chains}, hits {hits:?}")
}
