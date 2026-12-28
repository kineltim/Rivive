use rivive::{Endpoint, UdpBinding};

fn websocket(part: &str) -> Option<(bool, &str)> {
    let (scheme, rest) = part.trim().split_once("://")?;
    if scheme.eq_ignore_ascii_case("ddnet-20+ws") || scheme.eq_ignore_ascii_case("ws") {
        Some((false, rest))
    } else if scheme.eq_ignore_ascii_case("ddnet-20+wss") || scheme.eq_ignore_ascii_case("wss") {
        Some((true, rest))
    } else {
        None
    }
}

pub(super) fn contains_url(address: &str) -> bool {
    address.split(',').any(|part| websocket(part).is_some())
}

pub(super) fn resolve(address: &str, bind: &UdpBinding) -> anyhow::Result<Vec<Endpoint>> {
    let peers = address
        .split(',')
        .map(str::trim)
        .filter_map(|part| {
            match websocket(part) {
                #[cfg(feature = "websockets")]
                Some((false, rest)) => {
                    // Use the same authority-only parser as UDP. Never forward
                    // userinfo, query strings or fragments to the HTTP upgrade.
                    crate::usable_address(&format!("tw-0.6+udp://{rest}"), bind)
                        .map(Endpoint::WebSocket)
                }
                Some(_) => None,
                None => crate::usable_address(part, bind)
                    .map(|addr| Endpoint::Udp(addr, part.starts_with("tw-0.7+udp://"))),
            }
        })
        .take(16)
        .collect::<Vec<_>>();
    anyhow::ensure!(
        !peers.is_empty(),
        "no usable server address matches bindaddr"
    );
    Ok(peers)
}

// Never pass userinfo, host, path or query from the requested URL to the log.
pub(super) fn diagnostic(
    address: &str,
    debug: bool,
    log: impl FnOnce(&'static str),
) -> Option<&'static str> {
    let secure = address
        .split(',')
        .filter_map(websocket)
        .map(|(secure, _)| secure)
        .find(|secure| *secure || !cfg!(feature = "websockets"))?;
    if debug {
        log(if secure {
            "[websockets] WSS connection rejected before DNS lookup: TLS unsupported"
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
    fn unsupported_schemes_are_rejected_and_diagnostics_are_redacted() {
        for (scheme, transport) in [
            ("ddnet-20+ws", "WS"),
            ("DDNet-20+WSS", "WSS"),
            ("ws", "WS"),
            ("wss", "WSS"),
        ] {
            let address = format!(" {scheme}://user:secret@example.org:8303/path?token=key#id ");
            assert!(contains_url(&address));
            if transport == "WS" && cfg!(feature = "websockets") {
                assert_eq!(
                    diagnostic(&address, true, |_| panic!("unexpected log")),
                    None
                );
                continue;
            }
            let error = diagnostic(&address, false, |_| panic!("unexpected log")).unwrap();
            assert!(error.contains(transport));
            assert!(!error.contains("secret"));
            let mut line = None;
            assert_eq!(diagnostic(&address, true, |s| line = Some(s)), Some(error));
            let line = line.unwrap();
            assert!(line.starts_with(&format!(
                "[websockets] {transport} connection rejected before DNS lookup"
            )));
            assert!(
                !line.contains("secret") && !line.contains("example.org") && !line.contains("key")
            );
        }
    }

    #[test]
    fn mixed_list_reports_skipped_transport_but_resolves_udp() {
        for address in ["ws:8303", "[::1]", "tw-0.6+udp://ws", "tw-0.7+udp://wss"] {
            assert_eq!(
                diagnostic(address, true, |_| panic!("unexpected log")),
                None
            );
        }
        let list = "ddnet-20+wss://[::1], 127.0.0.1";
        assert!(diagnostic(list, false, |_| {}).is_some());
        assert_eq!(resolve(list, &Default::default()).unwrap().len(), 1);
        #[cfg(not(feature = "websockets"))]
        assert_eq!(
            resolve("ddnet-20+ws://127.0.0.1,127.0.0.2", &Default::default()).unwrap(),
            [Endpoint::Udp("127.0.0.2:8303".parse().unwrap(), false)]
        );
    }

    #[cfg(feature = "websockets")]
    #[test]
    fn mixed_endpoints_preserve_scheme_order_and_strip_userinfo() {
        let list = "ddnet-20+wss://127.0.0.1,ddnet-20+ws://user:secret@127.0.0.1:0/path?x=1,127.0.0.1,ws://[::1]:8304";
        assert_eq!(
            resolve(list, &Default::default()).unwrap(),
            [
                Endpoint::WebSocket("127.0.0.1:8303".parse().unwrap()),
                Endpoint::Udp("127.0.0.1:8303".parse().unwrap(), false),
                Endpoint::WebSocket("[::1]:8304".parse().unwrap())
            ]
        );
        assert!(resolve("ddnet-20+wss://127.0.0.1", &Default::default()).is_err());
    }
}
