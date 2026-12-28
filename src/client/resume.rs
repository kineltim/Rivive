//! Timeout codes are scoped to one resolved endpoint, protocol and player.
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
impl RetryReason {
    pub(super) fn closed(reason: &str) -> anyhow::Error {
        let lower = reason.to_ascii_lowercase();
        let err = anyhow::anyhow!("server disconnected: {reason:?}");
        if lower.contains("full") || lower.contains("reserved") {
            err.context(Self::Full)
        } else if lower.contains("timeout") || lower.contains("too weak connection") {
            err.context(Self::Timeout)
        } else {
            err
        }
    }
}

/// No Debug/serialization: timeout codes grant access to the old character.
#[derive(Clone)]
pub struct Resume {
    peer: SocketAddr,
    codes: [String; 2],
    pub(super) redirected: bool,
}
impl Resume {
    pub(super) fn new(peer: SocketAddr, seed: &str, sixup: bool) -> Self {
        // DDNet 20.4 GenerateTimeoutCode, Linux NETADDR including tail padding.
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
        addr[..4].copy_from_slice(&(kind | (u32::from(sixup) << 5)).to_le_bytes());
        addr[20..22].copy_from_slice(&peer.port().to_le_bytes());
        let codes = ["normal", "dummy"].map(|role| {
            if seed.is_empty() {
                return Uuid::new_v4().simple().to_string();
            }
            let digest = md5::Md5::new()
                .chain_update(role)
                .chain_update([0])
                .chain_update(seed)
                .chain_update([0])
                .chain_update(addr)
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
            peer,
            redirected: false,
            codes,
        }
    }
    pub fn reconnect(&self, mut config: Config) -> Result<Client> {
        if self.redirected {
            config.join.run_on_join.clear();
        }
        let mut c = Client::connect(self.peer, config)?;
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
        let codes =
            |addr: &str, seven| Resume::new(addr.parse().unwrap(), "Rivive-test", seven).codes;
        let main = codes("127.0.0.1:8303", false);
        assert_eq!(main, ["AfL2b6cjAUPgPnFa", "fqAjZS2GSd2NndT2"]);
        assert_eq!(
            codes("[::1]:8303", true),
            ["cmo24LHm8XafVSjF", "e62ANP4pjmCZRBTG"]
        );
        assert_ne!(main, codes("127.0.0.1:8304", false));
        assert_ne!(main, codes("127.0.0.1:8303", true));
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
