// Never pass userinfo, host, path or query from the requested URL to the log.
pub(super) fn reject(
    address: &str,
    debug: bool,
    log: impl FnOnce(&'static str),
) -> Option<&'static str> {
    let secure = address.split(',').find_map(|part| {
        let (scheme, _) = part.trim().split_once("://")?;
        if scheme.eq_ignore_ascii_case("ddnet-20+ws") || scheme.eq_ignore_ascii_case("ws") {
            Some(false)
        } else if scheme.eq_ignore_ascii_case("ddnet-20+wss") || scheme.eq_ignore_ascii_case("wss")
        {
            Some(true)
        } else {
            None
        }
    })?;
    if debug {
        log(if secure {
            "[websockets] WSS connection rejected before DNS lookup: UDP-only client"
        } else {
            "[websockets] WS connection rejected before DNS lookup: UDP-only client"
        });
    }
    Some(if secure {
        "Secure WebSockets (WSS) are not supported by this client"
    } else {
        "WebSockets (WS) are not supported by this client"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejection_is_unconditional_and_diagnostics_are_redacted() {
        for (scheme, transport) in [
            ("ddnet-20+ws", "WS"),
            ("DDNet-20+WSS", "WSS"),
            ("ws", "WS"),
            ("wss", "WSS"),
        ] {
            let address = format!(" {scheme}://user:secret@example.org:8303/path?token=key#id ");
            let error = reject(&address, false, |_| panic!("unexpected log")).unwrap();
            assert!(error.contains(transport));
            assert!(!error.contains("secret"));
            let mut line = None;
            assert_eq!(reject(&address, true, |s| line = Some(s)), Some(error));
            assert_eq!(
                line.unwrap(),
                format!(
                    "[websockets] {transport} connection rejected before DNS lookup: UDP-only client"
                )
            );
        }
    }

    #[test]
    fn udp_addresses_pass_through_unless_mixed_with_websockets() {
        for address in ["ws:8303", "[::1]", "tw-0.6+udp://ws", "tw-0.7+udp://wss"] {
            assert_eq!(reject(address, true, |_| panic!("unexpected log")), None);
        }
        assert!(reject("localhost, ddnet-20+wss://[::1]", false, |_| {}).is_some());
    }
}
