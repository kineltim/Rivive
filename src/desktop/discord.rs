//! Discord local RPC. Keep blocking pipe operations off the game thread.
use super::{App, State};
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    sync::mpsc::{self, SyncSender},
    time::{Duration, Instant},
};

const REFRESH: Duration = Duration::from_secs(15);
const RIVIVE_APP_ID: &str = "1587384492136333465";
const ICON: &str =
    "https://cdn.discordapp.com/app-icons/1587384492136333465/a8ae00652132f73a6aec77d22ca24395.png";

fn badge_url(skin: &str, colors: Option<[i32; 2]>) -> (&str, String) {
    let skin = if super::skin::online::valid(skin) {
        skin
    } else {
        "default"
    };
    let bundled = super::assets::SKINS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(skin))
        .map(|(name, _)| *name);
    if let Some(name) = bundled
        && colors.is_none()
    {
        return (
            name,
            format!(
                "https://raw.githubusercontent.com/kineltim/Rivive/main/assets/discord/{name}.png"
            ),
        );
    }
    // Discord fetches a rendered tee, not the sprite sheet. Keep the host
    // fixed and encode the entire skin name as one path component.
    let name = bundled.unwrap_or(skin);
    let mut url = url::Url::parse("https://skinapi.ddfight.net/render").unwrap();
    {
        let mut path = url.path_segments_mut().unwrap();
        path.push(name);
        if let Some([body, feet]) = colors {
            path.push(&(body & 0xffffff).to_string())
                .push(&(feet & 0xffffff).to_string());
        }
        path.push("");
    }
    (name, url.into())
}

fn activity(
    mode: &str,
    map: &str,
    nickname: Option<&str>,
    skin: &str,
    colors: Option<[i32; 2]>,
) -> Value {
    let (badge, image) = badge_url(skin, colors);
    let (details, state) = if map.is_empty() {
        (mode.to_owned(), "Rivive Alpha")
    } else {
        let mut line = format!("Map: {map}");
        line.truncate(line.floor_char_boundary(128));
        (line, mode)
    };
    json!({
        "details": details,
        "state": nickname.filter(|n| !n.is_empty()).map_or_else(|| state.to_owned(), |n| format!("Player: {n}")),
        "assets": {
            "large_image": ICON,
            "large_text": "Rivive Alpha",
            "small_image": image,
            "small_text": format!("Skin: {badge}")
        }
    })
}

fn current_activity(app: &App, show_name: bool) -> Value {
    // A legacy skin without a six-part equivalent travels as "default" on
    // 0.7. Preserve the active profile's original name and packed colors.
    let (mut skin, mut colors, native) = if app.dummy.as_ref().is_some_and(|d| d.active) {
        (
            app.config.dummy_skin.clone(),
            app.config.dummy_colors.packed(),
            app.config.dummy_skin7.is_some(),
        )
    } else {
        (
            app.config.skin.clone(),
            app.config.colors.packed(),
            app.config.skin7.is_some(),
        )
    };
    let mut name = app.config.name.clone();
    let mut map = "";
    let mode = match &app.client {
        Some(c) if c.playback().is_some() => {
            map = &c.map_name;
            "Watching a demo"
        }
        Some(c) if c.state() == State::Online => {
            map = &c.map_name;
            if let Some(s) = app.active_client().snapshot()
                && let Some(id) = s.local_id()
            {
                name = s.name(id);
                if native && s.skin7(id).is_some() {
                    skin = s.skin(id);
                    colors = s.colors(id);
                }
            }
            "Playing online"
        }
        Some(_) => "Connecting",
        None if app.editor.is_some() => "Editing a map",
        None => "Main menu",
    };
    activity(mode, map, show_name.then_some(&name), &skin, colors)
}

fn application_id<'a>(runtime: Option<&'a str>, build: Option<&'a str>) -> Option<&'a str> {
    // GitHub Actions passes an empty string for an unset repository variable.
    let id = [runtime, build]
        .into_iter()
        .flatten()
        .find(|s| !s.is_empty())
        .unwrap_or(RIVIVE_APP_ID);
    (id.bytes().all(|b| b.is_ascii_digit()) && id.parse::<u64>().is_ok_and(|n| n > 0)).then_some(id)
}

#[derive(Default)]
pub(super) struct Presence {
    sender: Option<SyncSender<Value>>,
    next: Option<Instant>,
    show_name: bool,
}

impl Presence {
    pub(super) fn update(&mut self, app: &App, now: Instant) {
        if app.options.cl_discord_presence == 0 || app.options.cl_streamer_mode != 0 {
            *self = Self::default();
            return;
        }
        let show_name = app.options.cl_discord_show_name != 0;
        if self.show_name == show_name && self.next.is_some_and(|t| now < t) {
            return;
        }
        self.show_name = show_name;
        self.next = Some(now + REFRESH);
        if self.sender.is_none() {
            let runtime = std::env::var("RIVIVE_DISCORD_APP_ID").ok();
            let Some(id) = application_id(runtime.as_deref(), option_env!("RIVIVE_DISCORD_APP_ID"))
            else {
                return;
            };
            let id = id.to_owned();
            let (tx, rx) = mpsc::sync_channel(1);
            if std::thread::Builder::new()
                .name("Discord".into())
                .spawn(move || {
                    let mut pipe = None;
                    let start = chrono::Utc::now().timestamp();
                    for activity in rx {
                        if pipe.is_none() {
                            pipe = connect()
                                .and_then(|mut stream| {
                                    handshake(&mut stream, &id)?;
                                    Ok(stream)
                                })
                                .ok();
                        }
                        if let Some(stream) = &mut pipe
                            && publish(stream, activity, start).is_err()
                        {
                            pipe = None;
                        }
                    }
                    // Closing the IPC connection removes this process's activity.
                })
                .is_err()
            {
                return;
            }
            self.sender = Some(tx);
        }
        if let Some(tx) = &self.sender
            && let Err(mpsc::TrySendError::Disconnected(_)) =
                tx.try_send(current_activity(app, show_name))
        {
            self.sender = None;
        }
    }
}

#[cfg(unix)]
fn connect() -> io::Result<std::os::unix::net::UnixStream> {
    let root = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    for sub in ["", "app/com.discordapp.Discord", "snap.discord"] {
        for i in 0..10 {
            if let Ok(stream) = std::os::unix::net::UnixStream::connect(
                root.join(sub).join(format!("discord-ipc-{i}")),
            ) {
                let timeout = Some(Duration::from_secs(3));
                stream.set_read_timeout(timeout)?;
                stream.set_write_timeout(timeout)?;
                return Ok(stream);
            }
        }
    }
    Err(io::ErrorKind::NotConnected.into())
}

#[cfg(windows)]
fn connect() -> io::Result<std::fs::File> {
    (0..10)
        .find_map(|i| {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(format!(r"\\.\pipe\discord-ipc-{i}"))
                .ok()
        })
        .ok_or_else(|| io::ErrorKind::NotConnected.into())
}

fn send(stream: &mut impl Write, opcode: u32, body: &Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(body)?;
    let mut frame = opcode.to_le_bytes().to_vec();
    frame.extend((bytes.len() as u32).to_le_bytes());
    frame.extend(bytes);
    stream.write_all(&frame)
}

fn reply(stream: &mut impl Read) -> io::Result<Value> {
    let mut word = [0; 4];
    stream.read_exact(&mut word)?;
    if u32::from_le_bytes(word) != 1 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    stream.read_exact(&mut word)?;
    let len = u32::from_le_bytes(word) as usize;
    if len > 65536 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut buf = vec![0; len];
    stream.read_exact(&mut buf)?;
    Ok(serde_json::from_slice(&buf)?)
}

fn handshake(stream: &mut (impl Read + Write), id: &str) -> io::Result<()> {
    send(stream, 0, &json!({"v":1,"client_id":id}))?;
    if reply(stream)?["evt"] != "READY" {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

fn publish(stream: &mut (impl Read + Write), mut activity: Value, start: i64) -> io::Result<()> {
    let nonce = uuid::Uuid::new_v4().to_string();
    activity["timestamps"] = json!({"start":start});
    send(
        stream,
        1,
        &json!({
            "cmd":"SET_ACTIVITY","nonce":nonce,
            "args":{"pid":std::process::id(),"activity":activity}
        }),
    )?;
    let response = reply(stream)?;
    if response["nonce"] != nonce || response["evt"] == "ERROR" {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_defaults_and_saved_preferences() {
        let mut options = super::super::settings::Options::default();
        assert_eq!(
            (options.cl_discord_presence, options.cl_discord_show_name),
            (1, 0)
        );
        options.load(&json!({"cl_discord_presence":0, "cl_discord_show_name":1}));
        assert_eq!(
            (options.cl_discord_presence, options.cl_discord_show_name),
            (0, 1)
        );
    }

    #[test]
    fn community_skin_is_not_replaced_by_default() {
        let value = activity("Playing online", "dm1", None, "10Fox", None);
        assert_eq!(value["assets"]["small_text"], "Skin: 10Fox");
        assert_eq!(
            value["assets"]["small_image"],
            "https://skinapi.ddfight.net/render/10Fox/"
        );
        assert_eq!(
            badge_url("default", Some([65280, 123456])).1,
            "https://skinapi.ddfight.net/render/default/65280/123456/"
        );
        assert_eq!(
            badge_url("Fox #1%", None).1,
            "https://skinapi.ddfight.net/render/Fox%20%231%25/"
        );
    }

    #[test]
    fn map_badge_and_optional_name() {
        let hidden = activity("Playing online", "Карта", None, "../private", None);
        assert_eq!(hidden["details"], "Map: Карта");
        assert_eq!(hidden["state"], "Playing online");
        assert!(!hidden.to_string().contains("private"));
        assert_eq!(hidden["assets"]["small_text"], "Skin: default");
        let visible = activity(
            "Playing online",
            "Tutorial",
            Some("Игрок"),
            "BlueKitty",
            None,
        );
        assert_eq!(visible["state"], "Player: Игрок");
        assert!(
            visible["assets"]["small_image"]
                .as_str()
                .unwrap()
                .ends_with("/bluekitty.png")
        );
        for (skin, _) in super::super::assets::SKINS {
            assert!(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join(format!("assets/discord/{skin}.png"))
                    .is_file()
            );
        }
    }

    #[test]
    fn bundled_id_and_overrides() {
        assert_eq!(application_id(None, None), Some("1587384492136333465"));
        assert_eq!(application_id(None, Some("")), Some(RIVIVE_APP_ID));
        assert_eq!(application_id(Some(""), Some("123")), Some("123"));
        assert_eq!(application_id(Some("456"), Some("123")), Some("456"));
        assert_eq!(application_id(Some("0"), None), None);
        assert_eq!(application_id(None, Some("bad")), None);
    }

    #[cfg(unix)]
    #[test]
    fn local_rpc_handshake_and_activity() {
        let (mut client, mut server) = std::os::unix::net::UnixStream::pair().unwrap();
        let peer = std::thread::spawn(move || {
            let mut header = [0; 8];
            server.read_exact(&mut header).unwrap();
            assert_eq!(header[..4], [0; 4]);
            let mut bytes = vec![0; u32::from_le_bytes(header[4..].try_into().unwrap()) as usize];
            server.read_exact(&mut bytes).unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&bytes).unwrap(),
                json!({"v":1,"client_id":RIVIVE_APP_ID})
            );
            send(&mut server, 1, &json!({"evt":"READY"})).unwrap();
            let msg = reply(&mut server).unwrap();
            assert_eq!(msg["cmd"], "SET_ACTIVITY");
            let sent = &msg["args"]["activity"];
            assert_eq!(sent["details"], "Main menu");
            assert_eq!(sent["state"], "Rivive Alpha");
            assert_eq!(sent["timestamps"]["start"], 1234);
            assert_eq!(sent["assets"]["large_image"], ICON);
            assert_eq!(sent["assets"]["small_text"], "Skin: bluekitty");
            send(&mut server, 1, &json!({"nonce":msg["nonce"]})).unwrap();
        });
        handshake(&mut client, application_id(None, Some("")).unwrap()).unwrap();
        publish(
            &mut client,
            activity("Main menu", "", None, "bluekitty", None),
            1234,
        )
        .unwrap();
        peer.join().unwrap();
        assert!(reply(&mut &[1, 0, 0, 0, 255, 255, 255, 255][..]).is_err());
    }
}
