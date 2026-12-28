use super::*;
use crate::{ghost::Ghost, map::Document};

#[test]
fn game_info_versions() {
    let mode = "Mod FaStCaP+";
    let rule = |info: &[i32], name: &str| start_rule(info, name, || Some([1, 2]));
    let flag = StartRule::Flag(Some([1, 2]));
    assert_eq!(rule(&[], mode), flag);
    assert_eq!(rule(&[0], mode), flag);
    assert_eq!(rule(&[512, 0], "CTF"), StartRule::Tiles);
    assert_eq!(rule(&[4, 1], "CTF"), flag);
    assert_eq!(rule(&[512, 1], mode), StartRule::Tiles);
    assert_eq!(rule(&[4, 2], mode), StartRule::Tiles);
    assert_eq!(rule(&[514, 2], ""), flag);
    assert_eq!(rule(&[512, 2], mode), StartRule::Disabled);
    assert_eq!(rule(&[516, 3], mode), StartRule::Disabled);
    assert_eq!(rule(&[1536, 3], ""), flag);
}

#[test]
fn enemy_stand_only_and_strict_radius() {
    let map = Map {
        width: 5,
        height: 2,
        tiles: vec![33, 195, 0, 0, 0, 0, 195, 0, 196, 195],
        ..Default::default()
    };
    assert_eq!(flag_stands(&map), [Some([48, 48]), Some([112, 48])]);
    let mut line = StartLine::default();
    let rule = StartRule::Flag(Some([112, 48]));
    for (tick, (pos, hit)) in [
        ([16, 16], false),  // tile 33
        ([48, 48], false),  // own stand
        ([144, 48], false), // passed through between snapshots
        ([135, 71], false),
        ([112, 80], false),
        ([112, 79], true),
        ([112, 48], false),
        ([80, 48], false),
        ([81, 48], true),
    ]
    .into_iter()
    .enumerate()
    {
        let tick = tick as i32;
        assert_eq!(
            line.detect(&map, pos, tick, None, rule),
            hit.then_some(tick)
        );
    }
    assert_eq!(line.detect(&map, [16, 16], 11, Some(10), rule), Some(10));
    assert_eq!(line.detect(&map, [112, 48], 12, Some(10), rule), None);
    assert_eq!(
        line.detect(&map, [16, 16], 13, None, StartRule::Flag(None)),
        None
    );
}

// Feed both snapshot decoders, including native Sv_ClientInfo on seven.
fn frame(c: &mut Client, tick: i32, team: i32, x: i32) -> Result<()> {
    let seven = c.sixup.is_some();
    let mut s = Snapshot::default();
    if seven {
        s.items.insert(6 << 16, vec![0; 3]);
        s.items.insert(
            0x4000,
            GAME_INFO_EX
                .as_bytes()
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(i32::from_be_bytes)
                .collect(),
        );
        s.items.insert(0x4000 << 16, vec![1536, 3, 0]);
    } else {
        s.items.insert(6 << 16, vec![0; 8]);
    }
    for id in [0, 1] {
        let mut ch = vec![0; 22];
        ch[1] = match (id, team) {
            (1, _) => x,
            (_, 0) => 336,
            _ => 112,
        };
        ch[2] = 144;
        if seven {
            s.items.insert((10 << 16) | id, ch);
            s.items.insert((11 << 16) | id, vec![0; 3]);
        } else {
            s.items.insert((CHARACTER << 16) | id, ch);
            s.items
                .insert((PLAYER_INFO << 16) | id, vec![id, id, team, 0, 0]);
            let mut profile = vec![0; 17];
            profile[0] = i32::from_be_bytes((*b"Tee\0").map(|v| v + 128));
            s.items.insert((11 << 16) | id, profile);
        }
    }
    let crc = s
        .items
        .values()
        .flatten()
        .copied()
        .fold(0, i32::wrapping_add);
    let delta = s
        .pack_delta(&Snapshot::default(), crate::demo::sizes(seven))
        .unwrap();
    let packet = Message::system(7)
        .int(tick)
        .int(tick + 1)
        .int(crc)
        .int(delta.len() as i32)
        .bytes(&delta);
    c.message(false, Reader(&packet.0))?;
    assert_eq!(c.snapshot().unwrap().tick, tick);
    assert_eq!(c.recording_error, None);
    Ok(())
}

#[test]
fn local_fastcap_recordings_and_playback() -> Result<()> {
    let mut doc = Document::new(16, 8)?;
    for row in 1..=4 {
        doc.set(row * 16 + 5, [0, 0])?;
    }
    doc.set(4 * 16 + 3, [195, 0])?;
    doc.set(4 * 16 + 10, [196, 0])?;
    let data = doc.encode()?;
    let socket = std::net::UdpSocket::bind("127.0.0.1:0")?;
    for (sixup, team) in [(false, 0), (false, 1), (true, 0), (true, 1)] {
        let dir = std::env::temp_dir().join(format!("fastcap-{}", Uuid::new_v4()));
        let mut c = Client::connect(
            socket.local_addr()?,
            Config {
                sixup,
                replays: true,
                race_demo_dir: Some(dir.clone()),
                ..Default::default()
            },
        )?;
        c.map_name = "Fast".into();
        c.state = State::Online;
        c.map = Some(Arc::new(Map::read(&data)?));
        c.raw_map = Some(data.clone().into());
        assert!(!c.map.as_ref().unwrap().tiles.contains(&33));
        if let Some(session) = &mut c.sixup {
            let profile = Message::game(18)
                .int(1)
                .int(1)
                .int(team)
                .string("Tee")
                .string("")
                .int(0);
            let skin = crate::Skin7::from_legacy("default", Default::default());
            session.packet(&skin.write(profile).0, true)?;
        } else {
            c.server_info = Some(crate::server_info::update(
                &[
                    [255; 10].as_slice(),
                    b"inf3-1\0v\0Server\0Fast\0FastCap\x000\x000\x008\x000\x008\0",
                ]
                .concat(),
            )?);
        }
        let (own, enemy) = if team == 0 { (112, 336) } else { (336, 112) };
        frame(&mut c, 99, team, enemy)?;
        assert!(!c.ghost_recording() && !c.race_recording());
        frame(&mut c, 100, team, own)?;
        frame(&mut c, 101, team, enemy - 32)?;
        assert!(!c.ghost_recording());
        assert_eq!(c.race_rec.pending.as_ref().unwrap().start, None);
        frame(&mut c, 102, team, enemy - 31)?;
        frame(&mut c, 103, team, enemy)?;
        assert_eq!(c.race_rec.pending.as_ref().unwrap().start, Some(102));
        let finish = if sixup {
            Message::game(35)
        } else {
            Message::game(0).bytes(uuid::uuid!("c915ba68-0a49-3324-915a-7a6220cecf33").as_bytes())
        }
        .int(1)
        .int(1234)
        .int(0)
        .int(1);
        c.record_wire(&finish.0);
        let finish = if let Some(session) = &mut c.sixup {
            session.packet(&finish.0, true)?[0].take().unwrap()
        } else {
            finish
        };
        c.message(true, Reader(&finish.0))?;
        let g = c.take_finished_ghost().unwrap();
        assert_eq!((g.start, g.len()), (102, 2));
        frame(&mut c, 154, team, own)?;
        let path = fs::read_dir(&dir)?.next().unwrap()?.path();
        assert!(path.to_string_lossy().ends_with("1.234.demo"));
        let ghost = dir.join("best.gho");
        g.save(&ghost)?;
        assert_eq!(Ghost::open(&ghost)?.start, 102);
        let replay = c.save_replay(&dir.join("replay.demo"), 2)?.finish()?;
        for file in [path, replay] {
            let demo = crate::demo::Demo::open(&file)?;
            assert_eq!(demo.net_version.starts_with("0.7"), sixup);
            let mut playback = Client::open_demo(&file, Config::default())?;
            playback.seek_demo(999.)?;
            assert_eq!(playback.snapshot().unwrap().local_id(), Some(1));
            assert_eq!(playback.race.personal_best, Some(1234));
            assert!(!playback.race_recording() && !playback.ghost_recording());
        }
        frame(&mut c, 155, team, enemy)?;
        assert_eq!(c.race_rec.pending.as_ref().unwrap().start, Some(155));
        assert!(c.ghost_recording());
        assert_eq!(
            c.ghost_pose().unwrap().1.position,
            [(enemy - 31) as f32, 144.]
        );
        drop(c);
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}
