use super::{CONNECT, NetworkStats};
use crate::UdpBinding;
use anyhow::{Result, ensure};
use std::{
    io::{self, ErrorKind},
    net::{SocketAddr, UdpSocket},
};

/// A resolved address retains its transport even when UDP and WS share a port.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Endpoint {
    Udp(SocketAddr, bool),
    #[cfg(feature = "websockets")]
    WebSocket(SocketAddr),
}

impl Endpoint {
    pub fn address(self) -> SocketAddr {
        match self {
            Self::Udp(addr, _) => addr,
            #[cfg(feature = "websockets")]
            Self::WebSocket(addr) => addr,
        }
    }

    pub fn sixup(self) -> bool {
        matches!(self, Self::Udp(_, true))
    }

    pub fn websocket(self) -> bool {
        !matches!(self, Self::Udp(..))
    }

    pub(crate) fn at(self, peer: SocketAddr) -> Self {
        match self {
            Self::Udp(_, seven) => Self::Udp(peer, seven),
            #[cfg(feature = "websockets")]
            Self::WebSocket(_) => Self::WebSocket(peer),
        }
    }
}

// UDP candidates of one family share the requested local port. Each WS
// candidate owns a separate stream. Only CONNECT is sent before selection.
enum Socket {
    Udp(UdpSocket),
    #[cfg(feature = "websockets")]
    Ws(Box<super::websocket::Stream>),
}

struct Route {
    socket: Socket,
    peers: Vec<Endpoint>,
}

impl Route {
    fn recv(&mut self, buf: &mut [u8], _stats: &mut NetworkStats) -> io::Result<(usize, Endpoint)> {
        let endpoint = self.peers[0];
        match &mut self.socket {
            Socket::Udp(s) => s.recv_from(buf).map(|(n, addr)| (n, endpoint.at(addr))),
            #[cfg(feature = "websockets")]
            Socket::Ws(s) => s.receive(buf, _stats).map(|n| (n, endpoint)),
        }
    }
}

pub(super) struct Datagrams {
    routes: Vec<Route>,
    next: usize,
    pub racing: bool,
}

impl Datagrams {
    pub fn open(peers: &[Endpoint], binding: &UdpBinding, seven: bool) -> Result<Self> {
        let mut routes: Vec<Route> = Vec::new();
        let mut last_error = None;
        for &peer in peers {
            let addr = peer.address();
            let endpoint = match peer {
                Endpoint::Udp(..) => Endpoint::Udp(addr, seven),
                #[cfg(feature = "websockets")]
                Endpoint::WebSocket(_) => peer,
            };
            if let Some(route) = routes.iter_mut().find(|r| {
                let first = r.peers[0];
                first == endpoint
                    || (!first.websocket()
                        && !endpoint.websocket()
                        && first.address().is_ipv4() == addr.is_ipv4())
            }) {
                if !route.peers.contains(&endpoint) {
                    route.peers.push(endpoint);
                }
                continue;
            }
            let socket = match endpoint {
                Endpoint::Udp(..) => binding.take(addr).and_then(|s| {
                    s.set_nonblocking(true)?;
                    Ok(Socket::Udp(s))
                }),
                #[cfg(feature = "websockets")]
                Endpoint::WebSocket(_) => {
                    super::websocket::Stream::open(addr, binding).map(|s| Socket::Ws(Box::new(s)))
                }
            };
            match socket {
                Ok(socket) => routes.push(Route {
                    socket,
                    peers: vec![endpoint],
                }),
                Err(e) => last_error = Some(e),
            }
            if seven {
                break;
            }
        }
        if routes.is_empty() {
            return Err(last_error.unwrap_or_else(|| anyhow::anyhow!("no server addresses")));
        }
        let mut result = Self {
            routes,
            next: 0,
            racing: true,
        };
        if result.routes.len() == 1 && result.routes[0].peers.len() == 1 {
            result.pin(result.endpoint())?;
        }
        Ok(result)
    }

    pub fn endpoint(&self) -> Endpoint {
        self.routes[0].peers[0]
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        match &self.routes[0].socket {
            Socket::Udp(s) => s.local_addr(),
            #[cfg(feature = "websockets")]
            Socket::Ws(s) => s.local_addr(),
        }
    }

    #[cfg(test)]
    pub fn peer_addr(&self) -> io::Result<SocketAddr> {
        match &self.routes[0].socket {
            Socket::Udp(s) => s.peer_addr(),
            #[cfg(feature = "websockets")]
            Socket::Ws(_) => Ok(self.endpoint().address()),
        }
    }

    pub fn probe(&mut self, stats: &mut NetworkStats) -> Result<()> {
        let mut sent = false;
        for route in &mut self.routes {
            for peer in &route.peers {
                let result = match &mut route.socket {
                    Socket::Udp(s) => s.send_to(CONNECT, peer.address()),
                    #[cfg(feature = "websockets")]
                    Socket::Ws(s) => s.send(CONNECT),
                };
                if let Ok(n) = result {
                    if n > 0 {
                        stats.sent(n);
                    }
                    sent = true;
                }
            }
        }
        ensure!(sent, "no reachable addresses");
        Ok(())
    }

    pub fn pin(&mut self, peer: Endpoint) -> io::Result<()> {
        self.routes.retain(|route| route.peers.contains(&peer));
        let route = &mut self.routes[0];
        match &route.socket {
            Socket::Udp(s) => s.connect(peer.address())?,
            #[cfg(feature = "websockets")]
            Socket::Ws(_) => {}
        }
        route.peers = vec![peer];
        self.racing = false;
        self.next = 0;
        Ok(())
    }

    pub fn reject(&mut self, peer: Endpoint) -> bool {
        if self.routes.len() == 1 && self.routes[0].peers.len() == 1 {
            return false;
        }
        self.routes.retain_mut(|route| {
            route.peers.retain(|p| *p != peer);
            !route.peers.is_empty()
        });
        self.next = 0;
        true
    }

    pub fn send(&mut self, data: &[u8]) -> io::Result<usize> {
        debug_assert!(!self.racing);
        match &mut self.routes[0].socket {
            Socket::Udp(s) => s.send(data),
            #[cfg(feature = "websockets")]
            Socket::Ws(s) => s.send(data),
        }
    }

    pub fn recv_from(
        &mut self,
        buf: &mut [u8],
        stats: &mut NetworkStats,
    ) -> io::Result<Option<(usize, Endpoint)>> {
        for _ in 0..self.routes.len() {
            let i = self.next;
            self.next = (i + 1) % self.routes.len();
            let route = &mut self.routes[i];
            match route.recv(buf, stats) {
                // UDP connect() may leave packets from losing peers queued.
                Ok((n, from)) => return Ok(route.peers.contains(&from).then_some((n, from))),
                Err(e) if e.kind() == ErrorKind::WouldBlock => continue,
                Err(e)
                    if self.racing
                        && !route.peers[0].websocket()
                        && e.kind() == ErrorKind::ConnectionReset =>
                {
                    continue;
                }
                Err(_) if self.routes.len() > 1 => {
                    self.routes.remove(i);
                    self.next = i % self.routes.len();
                }
                Err(e) => return Err(e),
            }
        }
        Err(ErrorKind::WouldBlock.into())
    }
}
