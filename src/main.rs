#![forbid(unsafe_code)]
#![cfg_attr(
    all(windows, feature = "desktop", not(debug_assertions)),
    windows_subsystem = "windows"
)]
use anyhow::{Context, Result, bail, ensure};
use rivive::{Client, Config, Input, State};
use std::{
    env,
    net::{IpAddr, SocketAddr, ToSocketAddrs},
    thread::sleep,
    time::{Duration, Instant},
};

#[cfg(feature = "desktop")]
mod desktop;
mod wardrobe;

#[cfg(all(test, feature = "desktop"))]
#[path = "../tests/support/mod.rs"]
mod test_server;

fn resolve(address: &str, bind: &rivive::UdpBinding) -> Result<SocketAddr> {
    let address = address.trim();
    let s = if let Some(url) = address
        .strip_prefix("tw-0.6+udp://")
        .or_else(|| address.strip_prefix("tw-0.7+udp://"))
    {
        let authority = url.split(['/', '?', '#']).next().unwrap_or_default();
        let host = authority
            .split_once('@')
            .map_or(authority, |(_, host)| host);
        ensure!(!host.is_empty() && !host.contains('@'), "invalid UDP URL");
        host
    } else {
        address
    };
    ensure!(!s.is_empty() && !s.contains("://"), "unsupported address");
    if let Some(ip) = s.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return Ok(SocketAddr::new(IpAddr::V6(ip.parse()?), 8303));
    }
    if let Ok(ip) = s.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, 8303));
    }
    let mut addrs = if s.contains(':') {
        s.to_socket_addrs()?
    } else {
        (s, 8303).to_socket_addrs()?
    };
    addrs
        .find(|a| bind.supports(a.ip()))
        .context("no server address matches bindaddr")
}
fn resolve_all(address: &str, bind: &rivive::UdpBinding) -> Result<Vec<(SocketAddr, bool)>> {
    let mut peers = Vec::new();
    for part in address.split(',').map(str::trim) {
        let Some(peer) = usable_address(part, bind) else {
            continue;
        };
        peers.push((peer, part.starts_with("tw-0.7+udp://")));
        if peers.len() == 16 {
            break;
        }
    }
    ensure!(
        !peers.is_empty(),
        "no usable UDP server address matches bindaddr"
    );
    Ok(peers)
}
fn usable_address(part: &str, bind: &rivive::UdpBinding) -> Option<SocketAddr> {
    let mut peer = resolve(part, bind).ok()?;
    let ip = peer.ip().to_canonical();
    if !bind.supports(peer.ip())
        || ip.is_multicast()
        || ip.is_unspecified()
        || ip == std::net::Ipv4Addr::BROADCAST
    {
        return None;
    }
    if peer.port() == 0 {
        peer.set_port(8303);
    }
    Some(peer)
}
#[test]
fn udp_urls_resolve_only_the_host_and_port() -> Result<()> {
    let bind = rivive::UdpBinding::new("", 0)?;
    for (url, expected) in [
        ("tw-0.6+udp://127.0.0.1:8304/", "127.0.0.1:8304"),
        ("tw-0.7+udp://user@[::1]:8305/path?x=@#a", "[::1]:8305"),
        ("tw-0.7+udp://[::1]#fragment", "[::1]:8303"),
        ("tw-0.6+udp://127.0.0.1?x=1", "127.0.0.1:8303"),
        ("127.0.0.1", "127.0.0.1:8303"),
    ] {
        assert_eq!(resolve(url, &bind)?, expected.parse::<SocketAddr>()?);
    }
    for bad in ["tw-0.7+udp:///empty", "tw-0.6+udp://a@b@127.0.0.1"] {
        assert!(resolve(bad, &bind).is_err());
    }
    Ok(())
}
#[test]
fn mixed_udp_lists_keep_supported_order_and_limit() -> Result<()> {
    let bind = rivive::UdpBinding::new("127.0.0.1", 0)?;
    let list = resolve_all(
        "ws://ignored, [::1], tw-0.7+udp://127.0.0.1:0, ddnet-20+wss://ignored,127.0.0.2:8304",
        &bind,
    )?;
    assert_eq!(
        list,
        [
            ("127.0.0.1:8303".parse()?, true),
            ("127.0.0.2:8304".parse()?, false)
        ]
    );
    assert_eq!(resolve_all(&"127.0.0.1,".repeat(17), &bind)?.len(), 16);
    assert!(resolve_all("ws://ignored,wss://ignored,::1,0.0.0.0,224.0.0.1", &bind).is_err());
    Ok(())
}
fn main() -> Result<()> {
    let mut config = Config {
        password: env::var("RIVIVE_PASSWORD").unwrap_or_default(),
        ..Config::default()
    };
    let mut headless = !cfg!(feature = "desktop");
    let mut server = None;
    let mut info = false;
    let mut bindaddr = String::new();
    let mut port = 0;
    #[cfg(feature = "desktop")]
    let mut muted = false;
    #[cfg(feature = "desktop")]
    let mut render = None;
    #[cfg(feature = "desktop")]
    let mut video = desktop::VideoOptions::default();
    let mut frames = None;
    let mut demo = None;
    let mut convert = None;
    let mut keep_chat = true;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bindaddr" => bindaddr = args.next().context("--bindaddr requires local address")?,
            "--port" => {
                port = args
                    .next()
                    .context("--port requires UDP port")?
                    .parse::<u16>()?
            }
            "--dummy-name" => {
                config.dummy_name = args.next().context("--dummy-name requires a name")?
            }
            "--skin7" | "--dummy-skin7" => {
                let name = args.next().context("expected 0.7 preset name")?;
                let skin = wardrobe::named(&name)?;
                if arg == "--skin7" {
                    config.skin7 = Some(skin);
                } else {
                    config.dummy_skin7 = Some(skin);
                }
            }
            "--dummy-skin" => {
                config.dummy_skin = args.next().context("--dummy-skin requires a skin")?
            }
            "--skin" => config.skin = args.next().context("--skin requires a name")?,
            "--clan" => config.clan = args.next().context("--clan requires a value")?,
            "--country" => {
                config.country = args
                    .next()
                    .context("--country requires a number")?
                    .parse()?
            }
            "--no-cache" => config.cache = None,
            "--no-http" => config.https = false,
            #[cfg(feature = "desktop")]
            "--mute" => muted = true,
            "--info" => info = true,
            #[cfg(feature = "desktop")]
            f if f.starts_with("--video-") || f.starts_with("--no-video-") => {
                video.parse(f, &mut args)?
            }
            #[cfg(feature = "desktop")]
            "--render-demo" => {
                ensure!(demo.is_none(), "multiple demo inputs");
                demo = Some(std::path::PathBuf::from(
                    args.next().context("demo filename required")?,
                ));
                render = Some(std::path::PathBuf::from(
                    args.next().context("MP4 filename required")?,
                ));
            }
            "--convert-demo6" => {
                ensure!(demo.is_none(), "multiple demo inputs");
                demo = Some(std::path::PathBuf::from(
                    args.next().context("input demo required")?,
                ));
                convert = Some(std::path::PathBuf::from(
                    args.next().context("output demo required")?,
                ));
            }
            "--no-demo-chat" => keep_chat = false,
            "--play" | "--demo-info" => {
                ensure!(demo.is_none(), "multiple demo inputs");
                demo = Some(std::path::PathBuf::from(
                    args.next().context("demo filename required")?,
                ));
                headless |= arg == "--demo-info";
            }
            "--headless" => headless = true,
            "--name" => config.name = args.next().context("--name requires a value")?,
            "--maps" => {
                config.maps = Some(args.next().context("--maps requires a directory")?.into())
            }
            "--download" => {
                config.maps = None;
                config.cache = None;
                config.https = false;
            }
            "--frames" => {
                frames = Some(
                    args.next()
                        .context("--frames requires a count")?
                        .parse::<u64>()?,
                );
                headless = true;
            }
            "-V" | "--version" => {
                println!(
                    "Rivive {} (Alpha, DDNet 20.4, protocols 0.6 and 0.7, {})",
                    env!("CARGO_PKG_VERSION"),
                    if cfg!(feature = "desktop") {
                        if cfg!(windows) {
                            "OpenGL, DirectX 11 (ANGLE), DirectX 12, Vulkan"
                        } else if cfg!(target_os = "macos") {
                            "Metal"
                        } else if cfg!(target_os = "linux") {
                            "OpenGL, OpenGL ES, Vulkan"
                        } else {
                            "OpenGL, Vulkan"
                        }
                    } else {
                        "headless"
                    }
                );
                return Ok(());
            }
            "-h" | "--help" => {
                println!(
                    "Rivive — Rust DDNet client\nUsage: rivive [HOST[:PORT]] [--bindaddr LOCAL_ADDRESS] [--port SOURCE_PORT] [--name NAME] [--skin SKIN] [--skin7 PRESET] [--dummy-skin7 PRESET] [--dummy-name NAME] [--dummy-skin SKIN] [--clan CLAN] [--country N] [--maps DIR | --download] [--no-http] [--no-cache] [--mute] [--info | --headless | --frames N] [--play FILE | --demo-info FILE | --convert-demo6 INPUT.demo OUTPUT.demo [--no-demo-chat] | --render-demo INPUT.demo OUTPUT.mp4]\nVideo options: --video-size WxH --video-fps N --video-speed MULTIPLIER --video-crf 0..51 --video-preset 0..9 --no-video-chat --no-video-hud --no-video-alerts --no-video-sound\nDefault port 8303. Use tw-0.7+udp://HOST:PORT for 0.7. Set RIVIVE_PASSWORD for private servers. --frames exits after N snapshots."
                );
                return Ok(());
            }
            s if !s.starts_with('-') && server.is_none() => server = Some(arg),
            _ => bail!("unknown argument: {arg}"),
        }
    }
    config.bind = rivive::UdpBinding::new(&bindaddr, port)?;

    ensure!(
        demo.is_none() || (server.is_none() && !info),
        "choose demo or server"
    );
    #[cfg(feature = "desktop")]
    ensure!(
        !video.specified() || render.is_some(),
        "video options require --render-demo"
    );
    ensure!(
        keep_chat || convert.is_some(),
        "--no-demo-chat requires --convert-demo6"
    );
    if let Some(dest) = convert {
        let mut client = Client::open_demo(demo.as_deref().context("missing input")?, config)?;
        client.export_demo6(&dest, None, keep_chat)?;
        println!("Saved 0.6 demo · {}", dest.display());
        return Ok(());
    }
    #[cfg(feature = "desktop")]
    if let Some(dest) = render {
        ensure!(!headless, "--render-demo requires the desktop renderer");
        return desktop::render_demo(
            config,
            demo.as_deref().context("missing input")?,
            &dest,
            muted,
            video,
        );
    }
    if let Some(path) = demo.as_ref()
        && headless
    {
        let mut d = rivive::demo::Demo::open(path)?;
        println!(
            "{} · {} · {} · {:.2} s · {} frames · {} markers · {}",
            d.map_name,
            d.kind,
            d.timestamp,
            (d.last_tick() - d.first_tick()) as f64 / 50.,
            d.frame_count(),
            d.markers.len(),
            d.net_version
        );
        while d.next_frame()?.is_some() {}
        return Ok(());
    }
    if info {
        let peers = resolve_all(
            &server.context("--info requires a server address")?,
            &config.bind,
        )?;
        let (info, ping) = config.bind.query_server(peers[0].0, peers[0].1)?;
        println!(
            "{:?}  {:?}  {:?}  {:?}  {} / {} players  {} / {} clients  password={}  {} ms",
            info.name,
            info.version,
            info.game_type,
            info.map,
            info.players,
            info.max_players,
            info.clients,
            info.max_clients,
            info.password,
            ping.as_millis()
        );
        if let Some(meta) = info.seven {
            println!(
                "hostname={:?} skill={} score={}",
                meta.hostname,
                meta.skill
                    .map_or_else(|| "unknown".into(), |n| n.to_string()),
                if meta.time_score { "time" } else { "points" }
            );
        }
        return Ok(());
    }
    #[cfg(feature = "desktop")]
    if !headless {
        return desktop::run(config, server, muted, demo);
    }
    ensure!(
        headless && frames != Some(0),
        "frame count must be positive"
    );
    let peers = resolve_all(
        &server.context("provide a server address for headless mode")?,
        &config.bind,
    )?;
    let mut client = Client::connect_many(&peers, config)?;
    let mut state = State::Connecting;
    let mut last = Instant::now();
    let mut count = 0;
    println!("Connecting to {} UDP endpoint(s)", peers.len());
    loop {
        client.update(&Input::default())?;
        if let Some(change) = client.take_server_transition() {
            println!("Server transition {change:?}");
            last = Instant::now();
            count = 0;
        }
        if client.state() != state {
            state = client.state();
            println!("{state:?} {}", client.map_name);
        }
        if client.snapshots != count {
            last = Instant::now();
            count = client.snapshots;
            if count == 1 || count.is_multiple_of(100) || frames == Some(count) {
                let s = client.snapshot().context("missing snapshot")?;
                println!(
                    "tick={} local={:?} snapshots={} resyncs={}",
                    s.tick,
                    s.local_id(),
                    count,
                    client.resyncs
                );
            }
            if frames.is_some_and(|n| count >= n) {
                return Ok(());
            }
        }
        if state == State::Downloading {
            last = Instant::now();
        }
        ensure!(
            last.elapsed() < Duration::from_secs(20),
            "no new snapshot for 20 seconds"
        );
        sleep(Duration::from_millis(2));
    }
}
