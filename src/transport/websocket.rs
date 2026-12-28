//! One DDNet packet per binary message. TCP connect, upgrade and writes all
//! advance from the normal game poll, under the transport's connect deadline.
use crate::UdpBinding;
use anyhow::Result;
use socket2::{Domain, Socket, Type};
use std::{
    io::{self, ErrorKind},
    net::{SocketAddr, TcpStream},
};
use tungstenite::{
    Error, HandshakeError, Message, WebSocket,
    client::IntoClientRequest,
    handshake::{MidHandshake, client::ClientHandshake},
    protocol::WebSocketConfig,
};

pub(super) enum Stream {
    Connecting(TcpStream),
    Upgrade(MidHandshake<ClientHandshake<TcpStream>>),
    Ready(WebSocket<TcpStream>),
    Closed,
}

fn pending() -> io::Error {
    ErrorKind::WouldBlock.into()
}

// Neither HTTP response headers nor a peer-supplied close reason are safe
// diagnostics. In particular, never propagate tungstenite's Debug output.
fn failure(error: Error) -> io::Error {
    match error {
        Error::Io(e) if e.kind() == ErrorKind::WouldBlock => pending(),
        Error::Capacity(_) => io::Error::other("WebSocket packet or buffer too large"),
        _ => io::Error::other("WebSocket connection failed"),
    }
}

impl Stream {
    pub fn open(peer: SocketAddr, binding: &UdpBinding) -> Result<Self> {
        let socket = Socket::new(Domain::for_address(peer), Type::STREAM, None)?;
        socket.set_nonblocking(true)?;
        let ip = binding.local_ip(peer.is_ipv4())?;
        let bind = |port| socket.bind(&SocketAddr::new(ip, port).into());
        if binding.port() == 0 || bind(binding.port()).is_err() {
            bind(0)?;
        }
        if let Err(e) = socket.connect(&peer.into()) {
            #[cfg(unix)]
            let in_progress = e.raw_os_error() == Some(libc::EINPROGRESS);
            #[cfg(not(unix))]
            let in_progress = e.kind() == ErrorKind::WouldBlock;
            if !in_progress {
                return Err(e.into());
            }
        }
        let tcp: TcpStream = socket.into();
        tcp.set_nodelay(true)?;
        Ok(Self::Connecting(tcp))
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        match self {
            Self::Connecting(s) => s.local_addr(),
            Self::Upgrade(h) => h.get_ref().get_ref().local_addr(),
            Self::Ready(ws) => ws.get_ref().local_addr(),
            Self::Closed => Err(ErrorKind::NotConnected.into()),
        }
    }

    fn advance(&mut self, stats: &mut super::NetworkStats) -> io::Result<()> {
        if let Self::Connecting(tcp) = self {
            if let Some(e) = tcp.take_error()? {
                return Err(e);
            }
            let peer = match tcp.peer_addr() {
                Err(e) if e.kind() == ErrorKind::NotConnected => return Err(pending()),
                result => result?,
            };
            let mut request = format!("ws://{peer}/")
                .into_client_request()
                .map_err(failure)?;
            request
                .headers_mut()
                .insert("Sec-WebSocket-Protocol", "binary".parse().unwrap());
            let config = WebSocketConfig::default()
                .max_message_size(Some(1400))
                .max_frame_size(Some(1400))
                .read_buffer_size(4096)
                .write_buffer_size(0)
                .max_write_buffer_size(64 * 1024);
            let Self::Connecting(tcp) = std::mem::replace(self, Self::Closed) else {
                unreachable!()
            };
            *self =
                Self::Upgrade(ClientHandshake::start(tcp, request, Some(config)).map_err(failure)?);
        }
        if matches!(self, Self::Upgrade(_)) {
            let Self::Upgrade(h) = std::mem::replace(self, Self::Closed) else {
                unreachable!()
            };
            match h.handshake() {
                Ok((ws, _)) => {
                    *self = Self::Ready(ws);
                    stats.sent(self.send(super::CONNECT)?);
                }
                Err(HandshakeError::Interrupted(h)) => {
                    *self = Self::Upgrade(h);
                    return Err(pending());
                }
                Err(HandshakeError::Failure(_)) => {
                    return Err(io::Error::other("WebSocket upgrade failed"));
                }
            }
        }
        Ok(())
    }

    pub fn send(&mut self, data: &[u8]) -> io::Result<usize> {
        match self {
            Self::Ready(ws) => {
                // WouldBlock leaves the unsent suffix queued in tungstenite.
                if let Err(e) = ws.send(Message::binary(data.to_vec())).map_err(failure)
                    && e.kind() != ErrorKind::WouldBlock
                {
                    return Err(e);
                }
            }
            Self::Connecting(_) | Self::Upgrade(_) if data == super::CONNECT => return Ok(0),
            _ => return Err(ErrorKind::NotConnected.into()),
        }
        Ok(data.len())
    }

    pub fn receive(
        &mut self,
        buf: &mut [u8],
        stats: &mut super::NetworkStats,
    ) -> io::Result<usize> {
        self.advance(stats)?;
        let Self::Ready(ws) = self else {
            return Err(ErrorKind::NotConnected.into());
        };
        if let Err(e) = ws.flush().map_err(failure)
            && e.kind() != ErrorKind::WouldBlock
        {
            return Err(e);
        }
        match ws.read().map_err(failure)? {
            Message::Binary(bytes) => {
                buf[..bytes.len()].copy_from_slice(&bytes);
                Ok(bytes.len())
            }
            Message::Ping(_) | Message::Pong(_) => Err(pending()),
            Message::Close(_) => {
                let _ = ws.flush();
                Err(io::Error::other("WebSocket closed"))
            }
            _ => Err(io::Error::other("expected binary WebSocket message")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{CONNECT, Endpoint, Event, Transport};
    use std::{
        io::Write,
        net::{TcpListener, UdpSocket},
        thread,
        time::{Duration, Instant},
    };
    use tungstenite::handshake::server::{Request, Response};

    fn accept(listener: TcpListener) -> WebSocket<TcpStream> {
        let (s, _) = listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        tungstenite::accept_hdr(s, |req: &Request, mut response: Response| {
            assert_eq!(req.uri().path_and_query().unwrap(), "/");
            assert_eq!(req.headers()["Sec-WebSocket-Protocol"], "binary");
            assert!(!req.headers().contains_key("Authorization"));
            response
                .headers_mut()
                .insert("Sec-WebSocket-Protocol", "binary".parse().unwrap());
            Ok(response)
        })
        .unwrap()
    }

    fn drive(t: &mut Transport) -> Result<Event> {
        let start = Instant::now();
        loop {
            if let Some(event) = t.poll()?.into_iter().next() {
                return Ok(event);
            }
            assert!(start.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn binary_upgrade_wins_against_udp_at_same_address() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let udp = UdpSocket::bind(addr)?;
        udp.set_read_timeout(Some(Duration::from_secs(2)))?;
        let (connected, wait) = std::sync::mpsc::channel();
        let server = thread::spawn(move || {
            let mut ws = accept(listener);
            assert_eq!(ws.read().unwrap(), Message::binary(CONNECT));
            ws.send(Message::Ping(b"ok".as_slice().into())).unwrap();
            ws.send(Message::binary(b"\x10\0\0\x02TKENabcd".as_slice()))
                .unwrap();
            assert_eq!(ws.read().unwrap(), Message::Pong(b"ok".as_slice().into()));
            assert_eq!(
                ws.read().unwrap(),
                Message::binary(b"\x10\0\0\x03abcd".as_slice())
            );
            wait.recv_timeout(Duration::from_secs(3)).unwrap();
            ws.send(Message::binary(b"\x10\0\0\x04bye\0abcd".as_slice()))
                .unwrap();
        });
        let endpoints = [Endpoint::Udp(addr, false), Endpoint::WebSocket(addr)];
        let mut t = Transport::open(&endpoints, &UdpBinding::default(), false)?;
        let mut buf = [0; 1400];
        let (n, _) = udp.recv_from(&mut buf)?;
        assert_eq!(&buf[..n], CONNECT);
        assert!(matches!(drive(&mut t)?, Event::Connected(peer) if peer == addr));
        assert_eq!(t.endpoint(), Endpoint::WebSocket(addr));
        connected.send(())?;
        assert!(matches!(drive(&mut t)?, Event::Closed(reason) if reason == "bye"));
        server.join().unwrap();
        Ok(())
    }

    #[test]
    fn failed_upgrade_is_redacted_and_does_not_cancel_udp() -> Result<()> {
        for mixed in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let addr = listener.local_addr()?;
            let udp = UdpSocket::bind(addr)?;
            let mut endpoints = vec![Endpoint::WebSocket(addr)];
            if mixed {
                endpoints.push(Endpoint::Udp(addr, false));
            }
            let mut t = Transport::open(&endpoints, &UdpBinding::default(), false)?;
            let (mut s, _) = listener.accept()?;
            s.set_read_timeout(Some(Duration::from_secs(2)))?;
            assert!(t.poll()?.is_empty());
            let mut buf = [0; 1400];
            assert!(std::io::Read::read(&mut s, &mut buf)? > 0);
            s.write_all(b"HTTP/1.1 403 Forbidden\r\nX-Secret: password\r\n\r\n")?;
            drop(s);
            if mixed {
                assert!(t.poll()?.is_empty());
                udp.set_read_timeout(Some(Duration::from_secs(2)))?;
                let (_, to) = udp.recv_from(&mut buf)?;
                udp.send_to(b"\x10\0\0\x02", to)?;
                assert!(matches!(drive(&mut t)?, Event::Connected(_)));
                assert_eq!(t.endpoint(), Endpoint::Udp(addr, false));
            } else {
                let error = drive(&mut t).unwrap_err();
                assert_eq!(
                    format!("{error:#}"),
                    "network receive: WebSocket upgrade failed"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn stalled_upgrade_times_out_without_blocking_udp() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let udp = UdpSocket::bind(addr)?;
        udp.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut t = Transport::open(&[Endpoint::WebSocket(addr)], &UdpBinding::default(), false)?;
        let (_stalled, _) = listener.accept()?;
        assert!(t.poll()?.is_empty());
        t.last_recv -= Duration::from_secs(11);
        assert_eq!(
            t.poll().unwrap_err().downcast_ref::<crate::RetryReason>(),
            Some(&crate::RetryReason::Timeout)
        );
        let peers = [Endpoint::WebSocket(addr), Endpoint::Udp(addr, false)];
        let mut t = Transport::open(&peers, &UdpBinding::default(), false)?;
        let (_stalled, _) = listener.accept()?;
        let (_, to) = udp.recv_from(&mut [0; 1400])?;
        udp.send_to(b"\x10\0\0\x02", to)?;
        assert!(matches!(drive(&mut t)?, Event::Connected(_)));
        assert_eq!(t.endpoint(), peers[1]);
        Ok(())
    }

    #[test]
    fn oversized_and_text_messages_are_rejected() -> Result<()> {
        for msg in [Message::binary(vec![0; 1401]), Message::text("secret")] {
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let addr = listener.local_addr()?;
            let server = thread::spawn(move || {
                let mut ws = accept(listener);
                assert_eq!(ws.read().unwrap(), Message::binary(CONNECT));
                ws.send(msg).unwrap();
            });
            let mut t =
                Transport::open(&[Endpoint::WebSocket(addr)], &UdpBinding::default(), false)?;
            let error = format!("{:#}", drive(&mut t).unwrap_err());
            assert!(error.contains("WebSocket") && !error.contains("secret"));
            server.join().unwrap();
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires DDNET_SERVER, TCP and UDP loopback"]
    fn websocket_relay_main_and_dummy_on_original_udp_server() -> Result<()> {
        use crate::{Client, Config, Input, State};
        let (server, upstream) = crate::test_server::start()?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let endpoint = Endpoint::WebSocket(listener.local_addr()?);
        let relay = || -> Result<_> {
            let listener = listener.try_clone()?;
            Ok(thread::spawn(move || -> Result<()> {
                let mut ws = accept(listener);
                ws.get_ref().set_nonblocking(true)?;
                ws.get_ref().set_nodelay(true)?;
                let udp = UdpSocket::bind("127.0.0.1:0")?;
                udp.connect(upstream)?;
                udp.set_nonblocking(true)?;
                let start = Instant::now();
                let mut buf = [0; 1401];
                while start.elapsed() < Duration::from_secs(25) {
                    loop {
                        match ws.read() {
                            Ok(Message::Binary(data)) => {
                                udp.send(&data)?;
                            }
                            Err(Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => break,
                            Err(Error::Protocol(
                                tungstenite::error::ProtocolError::ResetWithoutClosingHandshake,
                            ))
                            | Ok(Message::Close(_)) => return Ok(()),
                            Err(e) => return Err(e.into()),
                            _ => anyhow::bail!("unexpected message"),
                        }
                    }
                    while let Ok(n) = udp.recv(&mut buf) {
                        ws.send(Message::binary(buf[..n].to_vec()))?;
                    }
                    thread::sleep(Duration::from_millis(1));
                }
                anyhow::bail!("relay timeout")
            }))
        };
        let main_relay = relay()?;
        let mut main = Client::connect_endpoints(
            &[endpoint],
            Config {
                maps: None,
                cache: Some(server.1.join("cache")),
                ..Config::default()
            },
        )?;
        let start = Instant::now();
        let input = Input::default();
        while main.state() != State::Online {
            main.update(&input)?;
            anyhow::ensure!(start.elapsed() < Duration::from_secs(12), "main timeout");
            thread::sleep(Duration::from_millis(2));
        }
        let dummy_relay = relay()?;
        let mut dummy = main.connect_dummy()?;
        assert_eq!(dummy.server_endpoint(), Some(endpoint));
        while dummy.state() != State::Online {
            main.update(&input)?;
            dummy.update_dummy(&input, &main)?;
            anyhow::ensure!(start.elapsed() < Duration::from_secs(22), "dummy timeout");
            thread::sleep(Duration::from_millis(2));
        }
        assert!(main.snapshot().is_some() && dummy.snapshot().is_some());
        drop((main, dummy));
        main_relay.join().unwrap()?;
        dummy_relay.join().unwrap()?;
        Ok(())
    }
}
