//! RCON is sent over the existing DDNet connection. Only explicit local
//! input initiates authentication. Never serialize, log or recall it.
use super::*;

pub(super) fn server_password(line: &str) -> bool {
    // Include unfinished commands while typing and multi-command F1 lines.
    line.split(';').any(|part| {
        part.split_whitespace()
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("password"))
    })
}

pub(super) fn sensitive(line: &str) -> bool {
    if server_password(line)
        || line.split(';').any(|part| {
            part.split_whitespace().next().is_some_and(|s| {
                s.eq_ignore_ascii_case("whisper") || s.eq_ignore_ascii_case("cl_timeout_seed")
            })
        })
    {
        return true;
    }
    let lower = line.to_ascii_lowercase();
    [
        "ws://",
        "wss://",
        "rcon_auth",
        "rcon_login",
        "rcon_password",
        "rcon_mod_password",
        "rcon_helper_password",
        "auth_add",
        "auth_change",
    ]
    .iter()
    .any(|s| lower.contains(s))
}

fn named_login(arg: &str) -> Result<(String, String)> {
    // The final parameter consumes the rest of the line, including spaces.
    let (user, password) = if let Some(quoted) = arg.strip_prefix('"') {
        let mut escaped = false;
        let end = quoted
            .char_indices()
            .find_map(|(i, c)| {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    return Some(i + 2);
                }
                None
            })
            .context("missing closing quote")?;
        ensure!(
            arg[end..].starts_with(char::is_whitespace),
            "missing password"
        );
        (&arg[..end], arg[end..].trim_start())
    } else {
        split(arg)
    };
    ensure!(
        !user.is_empty() && !password.is_empty(),
        "rcon_login <username> <password>"
    );
    Ok((
        binds::decode_argument(user),
        binds::decode_argument(password),
    ))
}

impl App {
    pub(in crate::desktop) fn forget_pair(&mut self) {
        if let Some(main) = &mut self.client {
            main.forget_rcon_login();
        }
        if let Some(d) = &mut self.dummy {
            d.client.forget_rcon_login();
        }
    }
    pub(in crate::desktop) fn sync_rcon(&mut self) {
        self.chat_lines();
        let Some(main) = &mut self.client else { return };
        let result = if let Some(d) = &mut self.dummy {
            main.sync_rcon_login(Some(&mut d.client))
                .and_then(|_| d.client.sync_rcon_login(Some(main)))
        } else {
            main.sync_rcon_login(None)
        };
        if let Err(e) = result {
            self.remote.console.error(e.to_string());
        }
    }
    pub(super) fn rcon_line(&mut self, name: &str, arg: &str) -> Result<()> {
        let main = self.client.as_mut().context("RCON unavailable")?;
        if name == "rcon" {
            let client = match &mut self.dummy {
                Some(d) if d.active => &mut d.client,
                _ => main,
            };
            return client.rcon_command(&binds::decode_argument(arg));
        }
        let (user, password) = if name == "rcon_login" {
            named_login(arg)?
        } else {
            (String::new(), binds::decode_argument(arg))
        };
        if self.config.sixup && !user.is_empty() {
            self.console.print(language(self.locale)(
                "0.7 sends only the password",
                "Протокол 0.7 передаёт только пароль",
            ));
        }
        main.rcon_pair_login(user, password)?;
        self.console.print(language(self.locale)(
            "RCON login sent · F2 for replies",
            "Запрос RCON отправлен · ответы в F2",
        ));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_and_quoted_login_arguments() -> Result<()> {
        for (line, name, pw) in [
            ("admin test phrase", "admin", "test phrase"),
            (r#""map admin" "space; #tag""#, "map admin", "space; #tag"),
            (r#""a\"b" "demo\\value""#, "a\"b", "demo\\value"),
            (r#""" secret"#, "", "secret"),
        ] {
            let (user, password) = named_login(line)?;
            assert_eq!(user, name);
            assert_eq!(password, pw);
        }
        for bad in ["only", "", r#""unterminated"#, r#""test"noseparator"#] {
            assert!(named_login(bad).is_err());
        }
        Ok(())
    }
    #[test]
    fn private_console_input_is_not_recalled_or_dumped() {
        let mut a = super::super::tests::app();
        a.keys.console_open = true;
        for text in [
            "rcOn_AuTh private_test",
            "bind g rcon_auth private_test",
            "WhIsPeR 3 private_test",
            "status; whisper 5 private_test",
            r#"status; rcon_login "my admin" private_test"#,
            "rcon sv_rcon_password private_test",
            "status; cl_timeout_seed private_test",
            "mc;rcon auth_add pilot admin private_test",
        ] {
            a.console.replace(text.into());
            a.keys.press(KeyCode::Enter, false, None);
            a.console_input();
            assert!(a.console.history.is_empty());
            assert!(
                a.console
                    .lines
                    .iter()
                    .all(|(s, _)| !s.contains("private_test"))
            );
            assert!(a.console.input.is_empty() && a.console.draft.is_empty());
        }
        a.console.replace("rcon_auth private_test".into());
        a.toggle_console(false, true);
        assert!(a.console.input.is_empty());
    }
}
