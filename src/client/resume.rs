//! Timeout codes are scoped to the ordered server addresses, protocols and player.
//! The server uses the chat command only after advertising support for it.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RetryReason {
    Timeout,
    Full,
}
impl std::fmt::Display for RetryReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Timeout => "connection timed out",
            Self::Full => "server full",
        })
    }
}
impl std::error::Error for RetryReason {}

#[derive(Debug)]
struct ServerClosed {
    reason: String,
    timeout: bool,
}
impl std::fmt::Display for ServerClosed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "server disconnected: {:?}", self.reason)
    }
}
impl std::error::Error for ServerClosed {}

impl RetryReason {
    pub(super) fn closed(reason: &str) -> anyhow::Error {
        let lower = reason.to_ascii_lowercase();
        let timeout = lower.contains("timeout") || lower.contains("too weak connection");
        let err = anyhow::Error::new(ServerClosed {
            reason: reason.into(),
            timeout,
        });
        if lower.contains("full") || lower.contains("reserved") {
            err.context(Self::Full)
        } else if timeout {
            err.context(Self::Timeout)
        } else {
            err
        }
    }

    /// DDNet checks each configured interval before testing the reason.
    /// A mixed reply can therefore still trigger a timeout retry when full
    /// retries are disabled. Keep unrelated transport errors out of this path.
    pub fn schedule(error: &anyhow::Error, full: u64, timeout: u64) -> Option<(Self, u64)> {
        let reason = *error.downcast_ref::<Self>()?;
        if reason == Self::Full && full > 0 {
            Some((Self::Full, full))
        } else if timeout > 0
            && (reason == Self::Timeout || error.downcast_ref::<ServerClosed>()?.timeout)
        {
            Some((Self::Timeout, timeout))
        } else {
            None
        }
    }
}

/// No Debug/serialization: timeout codes grant access to the old character.
#[derive(Clone)]
pub struct Resume {
    pub(super) peers: Vec<Endpoint>,
    codes: [String; 2],
    pub(super) redirected: bool,
}
impl Resume {
    pub(super) fn new(peers: &[Endpoint], seed: &str) -> Self {
        // DDNet 20.4 GenerateTimeoutCode, Linux NETADDR including tail padding.
        let mut addresses = Vec::with_capacity(peers.len() * 24);
        for endpoint in peers {
            let peer = endpoint.address();
            let sixup = endpoint.sixup();
            let mut addr = [0u8; 24];
            let kind: u32 = match peer.ip() {
                std::net::IpAddr::V4(ip) => {
                    addr[4..8].copy_from_slice(&ip.octets());
                    1
                }
                std::net::IpAddr::V6(ip) => {
                    addr[4..20].copy_from_slice(&ip.octets());
                    2
                }
            };
            let kind = if endpoint.websocket() {
                kind << 2
            } else {
                kind
            };
            addr[..4].copy_from_slice(&(kind | (u32::from(sixup) << 5)).to_le_bytes());
            addr[20..22].copy_from_slice(&peer.port().to_le_bytes());
            addresses.extend(addr);
        }
        let codes = ["normal", "dummy"].map(|role| {
            if seed.is_empty() {
                return Uuid::new_v4().simple().to_string();
            }
            let digest = md5::Md5::new()
                .chain_update(role)
                .chain_update([0])
                .chain_update(seed)
                .chain_update([0])
                .chain_update(&addresses)
                .finalize();
            const VALUES: &[u8] = b"ABCDEFGHKLMNPRSTUVWXYZabcdefghjkmnopqt23456789";
            let mut code = String::with_capacity(16);
            for &pair in digest.as_chunks::<2>().0 {
                let n = usize::from(u16::from_le_bytes(pair) % 2048);
                code.push(VALUES[n / VALUES.len()] as char);
                code.push(VALUES[n % VALUES.len()] as char);
            }
            code
        });
        Self {
            peers: peers.to_vec(),
            redirected: false,
            codes,
        }
    }
    pub fn reconnect(&self, mut config: Config) -> Result<Client> {
        if self.redirected {
            config.join.run_on_join.clear();
        }
        let mut c = Client::connect_endpoints(&self.peers, config)?;
        c.resume.clone_from(self);
        Ok(c)
    }
}
const EYES: [&str; 6] = ["normal", "pain", "happy", "surprise", "angry", "blink"];

#[derive(Clone, PartialEq, Eq)]
pub struct JoinSettings {
    pub eyes: [u8; 2],
    pub eye_duration: u32,
    pub eye_wheel: bool,
    pub run_on_join: String,
}
impl Default for JoinSettings {
    fn default() -> Self {
        Self {
            eyes: [0; 2],
            eye_duration: 999999,
            eye_wheel: true,
            run_on_join: String::new(),
        }
    }
}
impl JoinSettings {
    pub fn valid_command(text: &str) -> bool {
        text.len() < 100 && !text.chars().any(char::is_control)
    }
    fn expression(&self, id: u8) -> Option<String> {
        let name = EYES.get(usize::from(id))?;
        Some(format!(
            "emote {name} {}",
            self.eye_duration.clamp(1, 999999)
        ))
    }
    fn message(&self, code: &str, slot: usize) -> String {
        let mut line = format!("timeout {code}");
        let eye = self.eyes[slot];
        if eye != 0
            && let Some(expr) = self.expression(eye)
        {
            line.push(';');
            line.push_str(&expr);
        }
        if !self.run_on_join.is_empty() && Self::valid_command(&self.run_on_join) {
            line.push(';');
            line.push_str(&self.run_on_join);
        }
        if line.contains(';') || self.eyes != [0; 2] {
            format!("/mc;{line}")
        } else {
            format!("/{line}")
        }
    }
}
impl Client {
    pub fn set_join_settings(&mut self, settings: &JoinSettings) {
        self.config.join.clone_from(settings);
        if self.resume.redirected {
            self.config.join.run_on_join.clear();
        }
    }
    pub fn eye_wheel_allowed(&self) -> bool {
        self.config.join.eye_wheel
            && self.playback.is_none()
            && self.snapshot().is_some_and(|s| {
                s.local_id().is_some()
                    && !s.spectating()
                    && s.extended(crate::snapshot::GAME_INFO_EX).next().map_or(
                        self.supports_timeout,
                        |(_, info)| match info {
                            [flags, version, ..] if *version >= 2 => flags & (1 << 14) != 0,
                            [flags, ..] => flags & ((1 << 4) | (1 << 5) | (1 << 6) | (1 << 8)) != 0,
                            _ => false,
                        },
                    )
            })
    }
    pub fn eye_emote(&mut self, id: u8) -> Result<()> {
        ensure!(self.eye_wheel_allowed(), "eye wheel disabled");
        let expr = self
            .config
            .join
            .expression(id)
            .context("invalid eye emote")?;
        self.say(&format!("/{expr}"), false)
    }
    pub fn resume_ticket(&self) -> Option<Resume> {
        (self.playback.is_none() && !self.is_dummy).then(|| self.resume.clone())
    }
    pub(super) fn post_connect(&mut self) -> Result<()> {
        self.post_frames = self.post_frames.saturating_add(1);
        if self.post_frames == 51 && self.supports_timeout {
            let slot = usize::from(self.is_dummy);
            let line = self.config.join.message(&self.resume.codes[slot], slot);
            self.say(&line, false)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timeout_code_is_stable_and_scoped() {
        let codes = |addr: &str, seven| {
            Resume::new(
                &[Endpoint::Udp(addr.parse().unwrap(), seven)],
                "Rivive-test",
            )
            .codes
        };
        let main = codes("127.0.0.1:8303", false);
        assert_eq!(main, ["AfL2b6cjAUPgPnFa", "fqAjZS2GSd2NndT2"]);
        assert_eq!(
            codes("[::1]:8303", true),
            ["cmo24LHm8XafVSjF", "e62ANP4pjmCZRBTG"]
        );
        assert_ne!(main, codes("127.0.0.1:8304", false));
        assert_ne!(main, codes("127.0.0.1:8303", true));
        let mut peers = [
            Endpoint::Udp("127.0.0.1:8303".parse().unwrap(), false),
            Endpoint::Udp("[::1]:8303".parse().unwrap(), true),
        ];
        let list = Resume::new(&peers, "Rivive-test").codes;
        assert_eq!(list, ["cg6BjY2t54VDZZLX", "meEPVNFTD9XEeYZF"]);
        peers.reverse();
        assert_ne!(list, Resume::new(&peers, "Rivive-test").codes);
    }
    #[test]
    fn list_codes_survive_winner_selection_dummy_and_reconnect() -> Result<()> {
        use std::net::UdpSocket;
        let first = UdpSocket::bind("127.0.0.1:0")?;
        let winner = UdpSocket::bind("127.0.0.1:0")?;
        winner.set_read_timeout(Some(Duration::from_secs(1)))?;
        let peer = winner.local_addr()?;
        let peers = [(first.local_addr()?, true), (peer, false)];
        let mut main = Client::connect_many(&peers, Config::default())?;
        let before = main.resume_ticket().unwrap();
        assert_eq!(before.peers, peers.map(|(a, s)| Endpoint::Udp(a, s)));
        let mut buf = [0; 1400];
        let (n, to) = winner.recv_from(&mut buf)?;
        assert_eq!(&buf[..n], b"\x10\0\0\x01TKEN\xff\xff\xff\xff");
        winner.send_to(b"\x10\0\0\x02TKENabcd", to)?;
        main.update(&Input::default())?;
        assert_eq!(main.server_address(), Some(peer));
        main.state = State::Online;
        main.allow_dummy = true;
        let dummy = main.connect_dummy()?;
        let after = main.resume_ticket().unwrap();
        assert_eq!(after.peers, [Endpoint::Udp(peer, false)]);
        let retry = after.reconnect(Config::default())?;
        for c in [&main, &dummy, &retry] {
            assert_eq!(c.server_address(), Some(peer));
            assert!(c.resume.codes == before.codes);
        }
        Ok(())
    }

    #[test]
    fn separate_expressions_and_command_share_one_timeout_packet() {
        let code = "example";
        let mut settings = JoinSettings::default();
        let timeout = format!("timeout {code}");
        assert_eq!(settings.message(code, 0), format!("/{timeout}"));
        settings.eyes = [2, 0];
        assert_eq!(settings.message(code, 1), format!("/mc;{timeout}"));
        settings.eye_duration = 20;
        settings.eyes[1] = 5;
        settings.run_on_join = "showall 1".into();
        assert_eq!(
            settings.message(code, 0),
            format!("/mc;{timeout};emote happy 20;showall 1")
        );
        assert_eq!(
            settings.message(code, 1),
            format!("/mc;{timeout};emote blink 20;showall 1")
        );
        assert!(!JoinSettings::valid_command(&"я".repeat(50)));
        assert!(!JoinSettings::valid_command("x\ny"));
        assert!(settings.expression(6).is_none());
    }
    #[test]
    fn retry_intervals_select_the_first_enabled_reason() {
        use RetryReason::{Full, Timeout};
        let closed = RetryReason::closed;
        let schedule = RetryReason::schedule;
        for msg in [
            "Server full (timeout)",
            "Reserved slots: TOO WEAK connection",
        ] {
            let err = closed(msg).context("connecting");
            assert_eq!(schedule(&err, 7, 42), Some((Full, 7)));
            assert_eq!(schedule(&err, 7, 0), Some((Full, 7)));
            assert_eq!(schedule(&err, 0, 42), Some((Timeout, 42)));
            assert_eq!(schedule(&err, 0, 0), None);
        }
        assert_eq!(schedule(&closed("reserved"), 0, 42), None);
        assert_eq!(schedule(&closed("timeout"), 7, 0), None);
        assert_eq!(schedule(&Timeout.into(), 7, 42), Some((Timeout, 42)));
        assert_eq!(schedule(&Full.into(), 0, 42), None);
        assert_eq!(schedule(&anyhow::anyhow!("disk full"), 7, 42), None);
    }
    #[test]
    fn only_retry_supported_disconnect_reasons() {
        for (msg, reason) in [
            ("This server is full", Some(RetryReason::Full)),
            ("Only reserved slots left", Some(RetryReason::Full)),
            ("Reserved", Some(RetryReason::Full)),
            ("Queue FULL", Some(RetryReason::Full)),
            ("Connection timeout", Some(RetryReason::Timeout)),
            ("Network: Too weak connection", Some(RetryReason::Timeout)),
            ("Timeout", Some(RetryReason::Timeout)),
            (
                "Too weak connection (not acked for 5 seconds)",
                Some(RetryReason::Timeout),
            ),
            ("Wrong password", None),
            ("Kicked", None),
            ("You are banned", None),
        ] {
            assert_eq!(
                RetryReason::closed(msg)
                    .downcast_ref::<RetryReason>()
                    .copied(),
                reason
            );
        }
    }
}
