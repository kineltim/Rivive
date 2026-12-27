//! Discord local RPC. Keep blocking pipe operations off the game thread.
use super::{App, State};
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    sync::mpsc::{self, SyncSender},
    time::{Duration, Instant},
};

const REFRESH: Duration = Duration::from_secs(15);

#[derive(Default)]
pub(super) struct Presence {
    sender: Option<SyncSender<&'static str>>,
    next: Option<Instant>,
}

impl Presence {
    pub(super) fn update(&mut self, app: &App, now: Instant) {
        if app.options.cl_discord_presence == 0 || app.options.cl_streamer_mode != 0 {
            *self = Self::default();
            return;
        }
        if self.next.is_some_and(|t| now < t) {
            return;
        }
        self.next = Some(now + REFRESH);
        if self.sender.is_none() {
            let Some(id) = std::env::var("RIVIVE_DISCORD_APP_ID")
                .ok()
                .or_else(|| option_env!("RIVIVE_DISCORD_APP_ID").map(str::to_owned))
                .filter(|s| {
                    s.parse::<u64>().is_ok_and(|n| n > 0) && s.bytes().all(|b| b.is_ascii_digit())
                })
            else {
                return;
            };
            let (tx, rx) = mpsc::sync_channel::<&'static str>(1);
            if std::thread::Builder::new()
                .name("Discord".into())
                .spawn(move || {
                    let mut pipe = None;
                    let start = chrono::Utc::now().timestamp();
                    for details in rx {
                        if pipe.is_none() {
                            pipe = connect()
                                .and_then(|mut stream| {
                                    handshake(&mut stream, &id)?;
                                    Ok(stream)
                                })
                                .ok();
                        }
                        if let Some(stream) = &mut pipe
                            && publish(stream, details, start).is_err()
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
        let details = match &app.client {
            Some(c) if c.playback().is_some() => "Watching a demo",
            Some(c) if c.state() == State::Online => "Playing online",
            Some(_) => "Connecting",
            None if app.editor.is_some() => "Editing a map",
            None => "Main menu",
        };
        if let Some(tx) = &self.sender
            && let Err(mpsc::TrySendError::Disconnected(_)) = tx.try_send(details)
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

fn publish(stream: &mut (impl Read + Write), details: &str, start: i64) -> io::Result<()> {
    let nonce = uuid::Uuid::new_v4().to_string();
    send(
        stream,
        1,
        &json!({
            "cmd":"SET_ACTIVITY","nonce":nonce,
            "args":{"pid":std::process::id(),"activity":{
                "details":details,"state":"Rivive Alpha","timestamps":{"start":start}
            }}
        }),
    )?;
    let response = reply(stream)?;
    if response["nonce"] != nonce || response["evt"] == "ERROR" {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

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
                json!({"v":1,"client_id":"123"})
            );
            send(&mut server, 1, &json!({"evt":"READY"})).unwrap();
            let msg = reply(&mut server).unwrap();
            assert_eq!(msg["cmd"], "SET_ACTIVITY");
            assert_eq!(
                msg["args"]["activity"],
                json!({"details":"Main menu","state":"Rivive Alpha","timestamps":{"start":1234}})
            );
            send(&mut server, 1, &json!({"nonce":msg["nonce"]})).unwrap();
        });
        handshake(&mut client, "123").unwrap();
        publish(&mut client, "Main menu", 1234).unwrap();
        peer.join().unwrap();
        assert!(reply(&mut &[1, 0, 0, 0, 255, 255, 255, 255][..]).is_err());
    }
}
