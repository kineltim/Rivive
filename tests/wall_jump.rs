use anyhow::{Result, ensure};
use rivive::{Client, Config, Input, map::Document};
use std::{
    collections::BTreeMap,
    thread::sleep,
    time::{Duration, Instant},
};

#[allow(dead_code)]
mod support;

#[test]
#[ignore = "requires DDNET_SERVER and loopback UDP"]
fn wall_jump_prediction() -> Result<()> {
    const TILE_WALLJUMP: u8 = 16;
    const WIDTH: usize = 24;
    let mut doc = Document::new(WIDTH, 40)?;
    doc.set(36 * WIDTH + 2, [0, 0])?;
    doc.set(15 * WIDTH + 2, [192, 0])?;
    for x in 1..4 {
        doc.set(16 * WIDTH + x, [1, 0])?;
    }
    for y in 0..37 {
        doc.set(y * WIDTH + 16, [1, 0])?;
        doc.set(y * WIDTH + 15, [TILE_WALLJUMP, 0])?;
    }
    let (_server, addr) = support::start_map(&[], Some(("WallJump", &doc.playtest()?)))?;
    let mut config = Config {
        cache: None,
        maps: None,
        ..Default::default()
    };
    config.prediction_options.set("cl_prediction_margin", 240)?;
    let mut client = Client::connect(addr, config)?;
    let mut input = Input {
        target: [100, 0],
        ..Default::default()
    };
    let mut predictions = BTreeMap::new();
    let mut start = None;
    let mut air = None;
    let mut wall = None;
    let mut previous = None;
    let mut compared = 0;
    let mut server_rise = None;
    let mut predicted_rise = None;
    let mut previous_prediction = None;
    let mut mismatch = None;
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        sleep(Duration::from_millis(2));
        client.update(&input)?;
        let Some(s) = client.snapshot() else {
            continue;
        };
        let (Some(id), Some(tick)) = (s.local_id(), client.last_input_tick()) else {
            continue;
        };
        let (Some(pos), Some(server)) =
            (client.character_position(id), client.snapshot_position(id))
        else {
            continue;
        };
        if tick > s.tick {
            predictions.entry(tick).or_insert((s.tick, pos));
        }
        if tick - *start.get_or_insert(tick) >= 40 {
            input.direction = 1;
        }
        // Walk off the ledge, spend the air jump, then press again after contact.
        if pos[0] >= 160 {
            let first = *air.get_or_insert(tick);
            input.jump = tick < first + 3;
        }
        if pos[0] >= 16 * 32 - 15 {
            let contact = *wall.get_or_insert(tick);
            input.jump = (contact + 2..contact + 6).contains(&tick);
        }
        let Some(contact) = wall else { continue };
        if s.tick < contact - 4 || previous.is_some_and(|(t, _)| t == s.tick) {
            continue;
        }
        if s.tick > contact && previous.is_some_and(|(_, y)| server[1] < y) {
            server_rise.get_or_insert(s.tick);
        }
        previous = Some((s.tick, server[1]));
        if let Some(&(base, predicted)) = predictions.get(&s.tick) {
            println!(
                "tick {} base {base}: predicted {predicted:?}, server {server:?}",
                s.tick
            );
            if s.tick > contact && previous_prediction.is_some_and(|y| predicted[1] < y) {
                predicted_rise.get_or_insert(s.tick);
            }
            previous_prediction = Some(predicted[1]);
            if s.tick >= contact + 3 {
                compared += usize::from(base < contact);
                if predicted != server {
                    mismatch.get_or_insert((s.tick, predicted, server));
                }
            }
        }
        if s.tick >= contact + 20 {
            let Some(jump) = server_rise else {
                anyhow::bail!("server did not perform a wall jump");
            };
            if let Some(predicted) = predicted_rise {
                println!(
                    "first observed upward movement lag: {} ticks",
                    predicted - jump
                );
            }
            ensure!(
                compared >= 2,
                "too few predictions before contact: {compared}"
            );
            ensure!(
                predicted_rise == Some(jump),
                "predicted rise {predicted_rise:?}, server rise {jump}"
            );
            ensure!(mismatch.is_none(), "first wall jump mismatch: {mismatch:?}");
            return Ok(());
        }
    }
    anyhow::bail!("wall jump timed out: air={air:?}, wall={wall:?}")
}
