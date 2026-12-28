//! DDNET_SERVER must point to a DDNet-Server built with -DWEBSOCKETS=ON.
#![cfg(feature = "websockets")]

use anyhow::{Context, Result, ensure};
use rivive::{Client, Config, Endpoint, Input, State, UdpBinding};
use std::{
    sync::Arc,
    thread::sleep,
    time::{Duration, Instant},
};

#[allow(dead_code)]
mod support;

#[test]
#[ignore = "requires DDNET_SERVER with WebSockets and loopback TCP"]
fn main_and_dummy_on_original_websocket_server() -> Result<()> {
    let (server, addr) = support::start_with(&["sv_ipv4only 1", "stdout_output_level 2"])?;
    let endpoint = Endpoint::WebSocket(addr);
    let mut main = Client::connect_endpoints(
        &[endpoint],
        Config {
            bind: UdpBinding::new("127.0.0.1", 0)?,
            name: "WsMain".into(),
            dummy_name: "WsDummy".into(),
            maps: None,
            cache: None,
            https: false,
            ..Config::default()
        },
    )?;
    let input = Input::default();
    let start = Instant::now();
    while main.state() != State::Online {
        main.update(&input).context("Main WebSocket join")?;
        ensure!(
            start.elapsed() < Duration::from_secs(30),
            "Main: {:?} {:?}",
            main.state(),
            main.progress()
        );
        sleep(Duration::from_millis(2));
    }
    assert_eq!(main.server_endpoint(), Some(endpoint));
    let mut dummy = main.connect_dummy()?;
    let start = Instant::now();
    let mut sent = false;
    loop {
        main.update(&input)?;
        dummy.update_dummy(&input, &main)?;
        ensure!(
            dummy.state() != State::Downloading,
            "Dummy downloaded the map again"
        );
        ensure!(
            start.elapsed() < Duration::from_secs(10),
            "Main: {:?}, Dummy: {:?}, chat sent: {sent}",
            main.state(),
            dummy.state()
        );
        if !sent
            && dummy.state() == State::Online
            && let Some(s) = dummy.snapshot()
            && let Some(other) = s.local_id()
            && let Some(primary) = main.snapshot()
            && primary.name(other) == "WsDummy"
        {
            assert_eq!(dummy.server_endpoint(), Some(endpoint));
            let a = main.local_port().context("missing Main port")?;
            let b = dummy.local_port().context("missing Dummy port")?;
            assert_ne!(a, b);
            assert!(Arc::ptr_eq(
                main.map.as_ref().unwrap(),
                dummy.map.as_ref().unwrap()
            ));
            let id = primary.local_id().context("missing Main ID")?;
            assert_ne!(id, other);
            assert_eq!(s.name(id), "WsMain");
            assert_eq!(s.name(other), "WsDummy");
            println!("{endpoint:?}: Main {id} port {a}, Dummy {other} port {b}");
            dummy.say("hello over WS", false)?;
            sent = true;
        }
        if sent
            && main
                .messages
                .iter()
                .any(|m| m.name == "WsDummy" && m.contains("hello over WS"))
        {
            break;
        }
        sleep(Duration::from_millis(2));
    }
    for line in std::fs::read_to_string(server.1.join("server.log"))?
        .lines()
        .filter(|l| l.contains("Connection established with") || l.contains("version 20.4"))
    {
        println!("{line}");
    }
    Ok(())
}
