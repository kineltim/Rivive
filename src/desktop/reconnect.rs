use super::*;
use rivive::{Resume, RetryReason, ServerTransition};

pub(super) struct Pending {
    pub reason: RetryReason,
    pub at: Instant,
    ticket: Resume,
    password: String,
    dummy: Option<bool>,
}
impl App {
    pub(super) fn connection_failed(&mut self, e: anyhow::Error) {
        let live = self.client.as_ref().is_some_and(|c| c.playback().is_none());
        self.error = format!("{e:#}");
        self.console.error(self.error.clone());
        if self.local.is_some() {
            if let Some(editor) = &mut self.editor {
                editor.status = self.error.clone();
            }
            self.disconnect();
            return;
        }
        let next = RetryReason::schedule(&e, self.reconnect_full, self.reconnect_timeout).and_then(
            |(reason, delay)| {
                Some(Pending {
                    reason,
                    at: Instant::now() + Duration::from_secs(delay),
                    ticket: self.client.as_ref()?.resume_ticket()?,
                    password: std::mem::take(&mut self.config.password),
                    dummy: self
                        .restore_dummy
                        .or_else(|| self.dummy.as_ref().map(|d| d.active)),
                })
            },
        );
        self.disconnect();
        self.pending = next;
        if live && self.pending.is_none() {
            let reason = self.error.to_ascii_lowercase();
            self.connection_prompt = Some(
                if [
                    "wrong password",
                    "password incorrect",
                    "incorrect password",
                    "invalid password",
                    "password required",
                ]
                .iter()
                .any(|s| reason.contains(s))
                {
                    ui::dialog::Prompt::Incorrect
                } else {
                    ui::dialog::Prompt::Disconnected
                },
            );
            self.selected = false;
            self.keys.reset();
        }
    }
    pub(super) fn retry_now(&mut self) -> Result<()> {
        let pending = self.pending.take().context("no pending connection")?;
        let mut cfg = self.config.clone();
        cfg.password.clone_from(&pending.password);
        let c = pending.ticket.reconnect(cfg)?;
        self.config.password = pending.password;
        self.client = Some(c);
        self.restore_dummy = pending.dummy;
        self.error.clear();
        self.keys.reset();
        Ok(())
    }
    pub(super) fn process_transitions(&mut self) {
        let main = self
            .client
            .as_mut()
            .and_then(Client::take_server_transition);
        let secondary = self
            .dummy
            .as_mut()
            .and_then(|d| d.client.take_server_transition());
        let redirected_dummy = match main {
            Some(ServerTransition::Redirect(peer)) => self
                .dummy_redirect
                .take()
                .filter(|(target, _, at)| *target == peer && at.elapsed() < Duration::from_secs(5))
                .map(|(_, active, _)| active),
            _ => None,
        };
        let restore = self
            .restore_dummy
            .or_else(|| self.dummy.as_ref().map(|d| d.active))
            .or(redirected_dummy);
        if let Some(change @ (ServerTransition::Reconnect | ServerTransition::Redirect(_))) = main {
            // Client has already opened the replacement socket. Drop all UI,
            // RCON and input state tied to the previous server.
            let client = self.client.take();
            let local = self.local.take();
            let password = std::mem::take(&mut self.config.password);
            self.disconnect();
            self.client = client;
            self.local = local;
            self.restore_dummy = restore;
            if let ServerTransition::Redirect(peer) = change {
                self.address = if self
                    .client
                    .as_ref()
                    .and_then(Client::server_endpoint)
                    .is_some_and(|p| p.websocket())
                {
                    format!("ddnet-20+ws://{peer}")
                } else if self.config.sixup {
                    format!("tw-0.7+udp://{peer}")
                } else {
                    peer.to_string()
                };
            } else {
                self.config.password = password;
            }
            self.keys.reset();
            self.console
                .print(format!("Connecting to {}", self.console_address()));
        } else if (main == Some(ServerTransition::MapReload) || secondary.is_some())
            && let Some(d) = &mut self.dummy
        {
            // No movement, camera or button latch may cross into a new world.
            self.restore_dummy = restore;
            if let Some(c) = &mut self.client {
                c.forget_rcon_login();
            }
            d.client.forget_rcon_login();
            self.dummy_settings.release();
            if d.active || main.is_some() {
                self.controls = Controls::default();
                self.keys.reset();
            }
            d.reset_after_transition();
        }
    }

    pub(super) fn retry_dummy(&mut self) {
        let Some(active) = self.restore_dummy else {
            return;
        };
        let Some(main) = self.client.as_ref().filter(|c| c.state() == State::Online) else {
            return;
        };
        if let Some(d) = &mut self.dummy {
            if d.client.state() == State::Online
                && main.map_generation() == d.client.map_generation()
            {
                self.restore_dummy = None;
                if active && !d.active {
                    std::mem::swap(&mut self.controls, &mut d.other);
                    self.keys.swap_aim(&mut d.aim);
                    d.active = true;
                    self.keys.reset();
                }
            }
        } else {
            self.last_dummy = None;
            if let Err(e) = self.set_dummy_connection(true) {
                self.restore_dummy = None;
                self.notice = Some((e.to_string(), Instant::now()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_and_retries_preserve_only_the_intended_session() -> Result<()> {
        let mut app = App::new(vec2(800., 600.), Config::default(), None, true);
        let socket = std::net::UdpSocket::bind("127.0.0.1:0")?;
        let peer = socket.local_addr()?;
        app.config.password = "temporary".into();
        app.client = Some(Client::connect(peer, app.config.clone())?);
        app.connection_failed(RetryReason::Timeout.into());
        assert!(app.config.password.is_empty());
        assert!(app.pending.is_some());
        app.retry_now()?;
        assert_eq!(app.config.password, "temporary");
        app.connection_failed(RetryReason::Full.into());
        app.disconnect();
        assert!(app.pending.is_none() && app.config.password.is_empty());
        app.client = Some(Client::connect(peer, app.config.clone())?);
        app.reconnect_full = 0;
        app.connection_failed(RetryReason::Full.into());
        assert!(app.pending.is_none());
        app.client = Some(Client::connect(peer, app.config.clone())?);
        app.connection_failed(anyhow::anyhow!("wrong password"));
        assert!(app.pending.is_none());
        assert_eq!(app.connection_prompt, Some(ui::dialog::Prompt::Incorrect));
        assert!(app.config.password.is_empty());
        Ok(())
    }
}
