mod communities;
mod favorites;
mod filters;
mod icons;
mod latency;
mod masters;
use masters::fetch_from;
mod ordering;
mod pages;
mod ranks;
mod roster;
use super::scroll::Region;
use anyhow::{Context, Result, bail, ensure};
use communities::{Groups, Tag};
use favorites::Favorites;
pub(super) use filters::{Filters, NAMES};
use ordering::Location;
pub use ordering::Sort;
pub(super) use roster::{Player, PlayerSkin};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    net::SocketAddr,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

use rivive::server_info::{LanProtocol, LanServer};
#[derive(Clone, Copy, Debug, Default)]
pub enum Ping {
    #[default]
    Unknown,
    Pending,
    Timeout,
    Measured(u128),
    Estimated(u16),
}
fn local(server: LanServer) -> Entry {
    let LanServer {
        address,
        info,
        ping,
        protocol,
    } = server;
    Entry {
        hits: Default::default(),
        sixup: protocol == LanProtocol::Seven,
        alternate: if protocol == LanProtocol::Both {
            vec![address]
        } else {
            Vec::new()
        },
        addresses: vec![address],
        direct: false,
        group: Default::default(),
        clients: info.roster.into_iter().map(Player::from).collect(),
        address,
        name: info.name,
        version: info.version,
        score: if protocol == LanProtocol::Seven
            && let Some(meta) = &info.seven
        {
            if meta.time_score {
                Score::Time
            } else {
                Score::Points
            }
        } else {
            Score::parse("", &info.game_type)
        },
        meta: info.seven,
        map: info.map,
        mode_color: ordering::mode_color(&info.game_type),
        mode: info.game_type,
        location: Location::Unknown,
        country: "LAN".into(),
        players: info.clients as usize,
        capacity: info.max_clients as usize,
        locked: info.password,
        playing: (info.players as usize, info.max_players as usize),
        login: false,
        connecting: [0; 2],
        ping: Ping::Measured(ping.as_millis()),
    }
    .indexed()
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Score {
    Points,
    Time,
    Legacy,
}
impl Score {
    fn parse(kind: &str, mode: &str) -> Self {
        if kind.starts_with("time") {
            return Self::Time;
        }
        let mode = mode.to_ascii_lowercase();
        if !kind.starts_with("points") && (mode.contains("race") || mode.contains("fastcap")) {
            Self::Legacy
        } else {
            Self::Points
        }
    }
    fn format(self, value: i32) -> String {
        let seconds = match self {
            Self::Points => return value.to_string(),
            Self::Legacy if !matches!(value.unsigned_abs(), 0 | 9999) => value.unsigned_abs(),
            Self::Time if value >= 0 => value as u32,
            _ => return "—".into(),
        };
        format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    }
}
pub struct Entry {
    pub hits: filters::Hits,
    score: Score,
    pub version: String,
    pub meta: Option<rivive::server_info::ServerInfo7>,
    pub sixup: bool,
    pub ping: Ping,
    pub clients: Vec<Player>,
    pub address: SocketAddr,
    pub addresses: Vec<SocketAddr>,
    // Never infer that an address advertised for one protocol also serves the other.
    alternate: Vec<SocketAddr>,
    direct: bool,
    pub group: std::sync::Arc<Tag>,
    pub name: String,
    pub map: String,
    pub mode: String,
    pub mode_color: super::Color,
    location: Location,
    pub country: String,
    pub players: usize,
    pub capacity: usize,
    pub locked: bool,
    pub login: bool,
    playing: (usize, usize),
    connecting: [usize; 2],
}
impl Entry {
    pub fn dual(&self) -> bool {
        !self.alternate.is_empty()
    }
    fn all_addresses(&self) -> impl Iterator<Item = &SocketAddr> {
        self.addresses.iter().chain(&self.alternate)
    }
    pub fn starred(&self, favorites: &Favorites) -> bool {
        self.all_addresses().any(|a| favorites.contains(a))
    }
    fn select_protocol(&mut self, seven: bool) {
        if self.sixup == seven || !self.dual() {
            return;
        }
        std::mem::swap(&mut self.addresses, &mut self.alternate);
        self.sixup = seven;
        if !self.addresses.contains(&self.address) {
            self.address = self.addresses[0];
            self.ping = Ping::Unknown;
        } else if matches!(self.ping, Ping::Pending | Ping::Timeout) {
            self.ping = Ping::Unknown;
        }
    }
    pub fn timed(&self) -> bool {
        self.score != Score::Points
    }
    pub fn score_label(&self, score: i32) -> String {
        self.score.format(score)
    }
    pub fn endpoint(&self) -> String {
        let scheme = if self.sixup { "tw-0.7+udp://" } else { "" };
        self.addresses
            .iter()
            .map(|addr| format!("{scheme}{addr}"))
            .collect::<Vec<_>>()
            .join(",")
    }
    fn indexed(mut self) -> Self {
        let timed = self.timed();
        self.clients.sort_by(|a, b| {
            b.playing
                .cmp(&a.playing)
                .then_with(|| (timed && a.score < 0).cmp(&(timed && b.score < 0)))
                .then_with(|| {
                    if self.score == Score::Time {
                        a.score.cmp(&b.score)
                    } else {
                        b.score.cmp(&a.score)
                    }
                })
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        for p in &self.clients {
            if filters::connecting(p) {
                self.connecting[0] += 1;
                self.connecting[1] += usize::from(p.playing);
            }
        }
        self
    }
}
impl Browser {
    pub fn loading_servers(&self) -> bool {
        self.pending.is_some() || self.pages.retry || self.groups.loading()
    }
    pub fn tutorial(&self) -> Option<String> {
        if self.lan || self.loading_servers() || !self.status.is_empty() {
            return None;
        }
        self.entries
            .iter()
            .filter(|e| !e.locked && !e.direct && e.playing.1.saturating_sub(e.playing.0) >= 10)
            .filter_map(|e| {
                // Only connect to the address listed by DDNet, even on dual-protocol entries.
                let (addr, seven) = e
                    .addresses
                    .iter()
                    .map(|a| (a, e.sixup))
                    .chain(e.alternate.iter().map(|a| (a, !e.sixup)))
                    .find(|(addr, _)| self.groups.tutorial(addr))?;
                let prefix = if seven { "tw-0.7+udp://" } else { "" };
                Some((
                    e.ping.millis().unwrap_or(u128::MAX),
                    format!("{prefix}{addr}"),
                ))
            })
            .min_by_key(|(ping, _)| *ping)
            .map(|(_, endpoint)| endpoint)
    }
}
fn clean(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(128)
        .collect()
}
fn parse(bytes: &[u8]) -> Result<Vec<Entry>> {
    let doc: Value = serde_json::from_slice(bytes)?;
    let servers = doc["servers"]
        .as_array()
        .context("invalid master response")?;
    let mut entries = Vec::new();
    for server in servers.iter().take(20000) {
        let addresses_for = |prefix: &str| {
            server["addresses"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|value| {
                    value
                        .as_str()?
                        .strip_prefix(prefix)?
                        .parse::<SocketAddr>()
                        .ok()
                })
                .filter(|peer| {
                    peer.port() != 0 && !peer.ip().is_unspecified() && !peer.ip().is_multicast()
                })
                .take(16)
                .collect::<Vec<_>>()
        };
        let mut addresses = addresses_for("tw-0.6+udp://");
        let mut alternate = addresses_for("tw-0.7+udp://");
        let sixup = addresses.is_empty();
        if sixup {
            std::mem::swap(&mut addresses, &mut alternate);
        }
        let Some(&address) = addresses.first() else {
            continue;
        };
        let info = &server["info"];
        let name = clean(&info["name"]);
        if name.is_empty() {
            continue;
        }
        let map = clean(&info["map"]["name"]);
        let mode = clean(&info["game_type"]);
        let country = clean(&server["location"])
            .split(':')
            .next_back()
            .unwrap_or("")
            .to_uppercase();
        let players = info["clients"].as_array().map_or(0, Vec::len);
        let capacity = info["max_clients"].as_u64().unwrap_or(0) as usize;
        let locked = info["passworded"].as_bool().unwrap_or(false);
        let clients: Vec<_> = info["clients"]
            .as_array()
            .into_iter()
            .flatten()
            .take(128)
            .map(|p| Player {
                skin: PlayerSkin::parse(&p["skin"]),
                afk: p["afk"].as_bool().unwrap_or(false),
                name: clean(&p["name"]),
                clan: clean(&p["clan"]),
                country: p["country"]
                    .as_i64()
                    .and_then(|n| i32::try_from(n).ok())
                    .unwrap_or(-1),
                playing: p["is_player"].as_bool().unwrap_or(true),
                score: p["score"]
                    .as_i64()
                    .and_then(|v| i32::try_from(v).ok())
                    .unwrap_or_default(),
            })
            .collect();
        entries.push(
            Entry {
                hits: Default::default(),
                version: clean(&info["version"]),
                meta: None,
                score: Score::parse(
                    info["client_score_kind"].as_str().unwrap_or_default(),
                    &mode,
                ),
                sixup,
                alternate,
                ping: Ping::Unknown,
                login: info["requires_login"].as_bool().unwrap_or(false),
                playing: (
                    clients.iter().filter(|p| p.playing).count(),
                    info["max_players"]
                        .as_u64()
                        .map_or(capacity, |n| n as usize),
                ),
                connecting: [0; 2],
                clients,
                address,
                addresses,
                direct: false,
                group: Default::default(),
                name,
                map,
                mode_color: ordering::mode_color(&mode),
                mode,
                location: Location::parse(server["location"].as_str().unwrap_or("")),
                country,
                players,
                capacity,
                locked,
            }
            .indexed(),
        );
    }
    ensure!(!entries.is_empty(), "no compatible servers");
    // Stable browser sorts use the original master order to break ties.
    Ok(entries)
}
pub(super) const SERVER_LINE: f32 = 17. * 1.2;
pub(super) const PAUSE_TABS: f32 = 28.8;

#[cfg(test)]
fn fetch() -> Result<Vec<Entry>> {
    fetch_from(0).map(|(list, _)| list)
}
fn master_url(index: u8) -> String {
    format!("https://master{index}.ddnet.org/ddnet/15/servers.json")
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Search,
    Exclude,
    Address,
    GameType,
    AddressFilter,
    FriendName,
    FriendClan,
}
type ServerList = Receiver<Result<(Vec<Entry>, u8)>>;
#[derive(Default)]
pub struct Browser {
    pub last_click: Option<(String, Instant)>,
    pub input: Option<Field>,
    pub host: String,
    pub pages: pages::Pages,
    probe_token: Option<std::sync::Arc<()>>,
    pub contact: rivive::UdpBinding,
    pub favorites: Favorites,
    probes: Option<Receiver<Option<(bool, LanServer)>>>,
    pub groups: Groups,
    pub ranks: ranks::Ranks,
    pub friends: rivive::Contacts,
    pub favorites_only: bool,
    pub sort: Sort,
    pub order: u8,
    location: Location,
    pub entries: Vec<Entry>,
    pub filtered: Vec<usize>,
    pub unfiltered_count: usize,
    pub filters: Filters,
    pub selected: Option<usize>,
    pub servers: Region,
    pub tab_height: f32,
    pub status: String,
    pending: Option<ServerList>,
    pub lan: bool,
    latency: latency::Cache,
    measuring: Option<Receiver<(SocketAddr, bool, Ping)>>,
    ping_token: Option<std::sync::Arc<()>>,
    pings: Option<Receiver<(SocketAddr, bool, Ping)>>,
}
impl Browser {
    pub fn list_height(&self) -> f32 {
        544.8 - self.tab_height
    }

    pub fn reset_filters(&mut self) {
        self.input = None;
        self.filters = Filters::default();
        if !self.lan {
            let scope = self.groups.scope().to_owned();
            if self.groups.active.is_none() {
                self.groups.hidden.clear();
            }
            self.groups.regions.remove(&scope);
            self.groups.types.remove(&scope);
            self.groups.inline_offsets = Default::default();
        }
        self.cancel_probes();
        self.search();
    }
    pub fn selected_id(&self) -> Option<usize> {
        self.filtered.get(self.selected?).copied()
    }
    // Filtering or a late directory response must never redirect Enter to a
    // different server. The address stays editable even with no matching row.
    pub fn match_host(&mut self) {
        self.selected = self
            .filtered
            .iter()
            .position(|&id| self.entries[id].endpoint() == self.host);
    }
    pub fn switch_protocol(&mut self) {
        let Some(id) = self.selected_id() else {
            return;
        };
        let entry = &mut self.entries[id];
        if !entry.dual() {
            return;
        }
        entry.select_protocol(!entry.sixup);
        self.host = entry.endpoint();
        self.pages.copied = None;
        self.restore_ping();
        self.search_preserving_selection();
    }
    pub fn measure(&mut self) {
        let Some(id) = self.selected_id() else {
            return;
        };
        if self.measuring.is_some() {
            return;
        }
        let address = self.entries[id].address;
        let seven = self.entries[id].sixup;
        self.entries[id].ping = Ping::Pending;
        let (tx, rx) = mpsc::channel();
        self.measuring = Some(rx);
        let contact = self.contact.clone();
        std::thread::spawn(move || {
            let ping = contact
                .query_server(address, seven)
                .map_or(Ping::Timeout, |(_, t)| Ping::Measured(t.as_millis()));
            let _ = tx.send((address, seven, ping));
        });
    }
    pub fn cancel_pings(&mut self) {
        self.pings = None;
        self.ping_token = None;
    }
    pub fn ping_all(&mut self) -> usize {
        self.cancel_pings();
        let mut seen = BTreeSet::new();
        let targets: Vec<(SocketAddr, bool)> = self
            .entries
            .iter()
            .filter_map(|e| {
                let target = (e.address, e.sixup);
                seen.insert(target).then_some(target)
            })
            .collect();
        let count = targets.len();
        if count == 0 {
            return 0;
        }
        let (tx, rx) = mpsc::channel();
        self.pings = Some(rx);
        let cap = if self.contact.port() == 0 { 8 } else { 1 };
        let limit = self.pages.limit.max(1);
        let workers = count.min(limit).min(cap);
        let token = std::sync::Arc::new(());
        self.ping_token = Some(token.clone());
        let pending = std::sync::Arc::new(std::sync::Mutex::new(targets.into_iter()));
        for _ in 0..workers {
            let token = std::sync::Arc::downgrade(&token);
            let tx = tx.clone();
            let pending = pending.clone();
            let contact = self.contact.clone();
            std::thread::spawn(move || {
                loop {
                    if token.strong_count() == 0 {
                        return;
                    }
                    let Some((address, seven)) = pending.lock().unwrap().next() else {
                        break;
                    };
                    let ping = contact
                        .query_server(address, seven)
                        .map_or(Ping::Timeout, |(_, t)| Ping::Measured(t.as_millis()));
                    if tx.send((address, seven, ping)).is_err() {
                        return;
                    }
                }
            });
        }
        count
    }
    fn poll_pings(&mut self) {
        let Some(rx) = &self.pings else { return };
        let mut results = Vec::new();
        let mut disconnected = false;
        loop {
            match rx.try_recv() {
                Ok(item) => results.push(item),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            self.cancel_pings();
        }
        for (addr, seven, ping) in results {
            if self
                .entries
                .iter()
                .any(|e| e.address == addr && e.sixup == seven)
            {
                self.record_ping(addr, ping);
            }
        }
    }
    pub fn refresh(&mut self) {
        if self.pending.is_some() {
            return;
        }
        if !self.ready_to_fetch() {
            self.pages.retry = self.entries.is_empty();
            return;
        }
        self.pages.retry = false;
        if !self.lan {
            self.groups.refresh();
            self.ranks.retry();
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.cancel_probes();
        self.cancel_pings();
        self.status = "Loading servers…".into();
        let lan = self.lan;
        let preferred = self.pages.master;
        let contact = self.contact.clone();
        std::thread::spawn(move || {
            let _ = tx.send(if lan {
                contact
                    .discover_lan()
                    .map(|list| (list.into_iter().map(local).collect(), 0))
            } else {
                fetch_from(preferred)
            });
        });
    }
    pub(super) fn search_preserving_selection(&mut self) {
        let selected = self.selected_id();
        self.restore_selected(selected);
    }
    fn restore_selected(&mut self, selected: Option<usize>) {
        let side_scroll = self.pages.side_scroll;
        let servers = self.servers;
        let old_index = self.selected;
        self.search();
        if self.selected.is_none() && selected.is_none() {
            self.servers = servers;
        }
        if let Some(old_index) = old_index
            && let Some(i) = self.filtered.iter().position(|&id| Some(id) == selected)
        {
            self.selected = Some(i);
            self.host = self.entries[self.filtered[i]].endpoint();
            self.servers = servers;
            let top = old_index as f32 * SERVER_LINE - servers.offset;
            if old_index != i && (0. ..self.list_height()).contains(&top) {
                self.select(0);
            }
            self.pages.side_scroll = side_scroll;
        }
    }
    pub fn poll(&mut self) {
        if self.pages.retry {
            self.refresh();
        }
        self.poll_favorites();
        self.poll_pings();
        if self.groups.poll() && !self.lan {
            self.groups.assign(&mut self.entries);
            self.search_preserving_selection();
        }
        if let Some((addr, seven, ping)) = self.measuring.as_ref().and_then(|r| r.try_recv().ok()) {
            self.measuring = None;
            if self
                .entries
                .iter()
                .any(|e| e.address == addr && e.sixup == seven)
            {
                self.record_ping(addr, ping);
            }
        }
        if let Some(result) = self.pending.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.pending = None;
            match result {
                Ok((mut list, master)) => {
                    if master != 0 {
                        self.pages.master = master;
                    }
                    let old = self
                        .selected_id()
                        .map(|id| (self.entries[id].address, self.entries[id].sixup));
                    for entry in &mut list {
                        let preference = old
                            .filter(|(addr, _)| entry.all_addresses().any(|a| a == addr))
                            .or_else(|| self.favorites.preferred(entry));
                        if let Some((addr, seven)) = preference {
                            entry.select_protocol(seven);
                            if entry.addresses.contains(&addr) {
                                entry.address = addr;
                            }
                        }
                    }
                    self.entries = list;
                    if !self.lan {
                        self.groups.assign(&mut self.entries);
                    }
                    self.restore_ping();
                    self.status.clear();
                    let selected = old.and_then(|(addr, seven)| {
                        self.entries
                            .iter()
                            .position(|e| e.sixup == seven && e.addresses.contains(&addr))
                            .or_else(|| {
                                self.entries
                                    .iter()
                                    .position(|e| e.all_addresses().any(|a| *a == addr))
                            })
                    });
                    self.restore_selected(selected);
                }
                Err(e) => self.status = e.to_string(),
            }
            self.probe_favorites();
        }
    }
    pub fn search(&mut self) {
        self.pages.contacts.dirty = true;
        self.estimate_latency();
        let groups_enabled = !self.lan && self.groups.ready();
        if groups_enabled {
            self.groups.recount(&self.entries);
        }
        {
            let group_filter = self.groups.predicate();
            let accept = self.filters.predicate(&self.friends);
            self.unfiltered_count = 0;
            self.filtered = self
                .entries
                .iter_mut()
                .enumerate()
                .filter(|(_, s)| {
                    if self.favorites_only {
                        s.starred(&self.favorites)
                    } else {
                        !s.direct
                    }
                })
                .inspect(|_| self.unfiltered_count += 1)
                .filter(|(_, s)| !groups_enabled || group_filter(&s.group))
                .filter(|(_, s)| {
                    self.lan
                        || !self.filters.br_filter_unfinished_map
                        || !self.ranks.finished(&s.group.id, &s.map)
                })
                .filter_map(|(i, s)| accept(s).then_some(i))
                .collect();
        }
        self.sort_filtered();
        self.match_host();
        self.servers = Region::default();
        if self.pages.toolbox == 1 {
            self.pages.side_scroll = Region::default();
        }
    }
    pub fn favorite(&mut self, id: usize) {
        self.cancel_probes();
        self.favorites.toggle_entry(&self.entries[id]);
        if self.sort == Sort::Favorites && !self.favorites_only {
            self.search_preserving_selection();
        }
        if self.favorites_only {
            self.search();
        }
    }
    pub fn toggle_friend(&mut self, name: &str, clan: &str) {
        self.pages.contacts.dirty = true;
        if !self.friends.remove(name, clan) {
            let _ = self.friends.add(name, clan);
        }
    }
    pub fn select(&mut self, delta: isize) {
        let Some(last) = self.filtered.len().checked_sub(1) else {
            self.selected = None;
            self.servers.jump(0.);
            return;
        };
        let index = self
            .selected
            .map_or(if delta == isize::MAX { last } else { 0 }, |i| {
                i.saturating_add_signed(delta).min(last)
            });
        self.selected = Some(index);
        self.host = self.entries[self.filtered[index]].endpoint();
        self.servers
            .reveal(index as f32 * SERVER_LINE, SERVER_LINE, self.list_height());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dual_list() -> Result<Vec<Entry>> {
        parse(br#"{"servers":[
            {"addresses":["tw-0.7+udp://[::1]:8304","tw-0.6+udp://127.0.0.1:8303"],"info":{"name":"Dual"}},
            {"addresses":["tw-0.7+udp://127.0.0.1:8305"],"info":{"name":"Seven"}},
            {"addresses":["tw-0.6+udp://127.0.0.1:8306"],"info":{"name":"Six"}}
        ]}"#)
    }
    fn refresh_dual_list(browser: &mut Browser) -> Result<()> {
        let (tx, rx) = mpsc::channel();
        browser.pending = Some(rx);
        tx.send(Ok((dual_list()?, 1))).unwrap();
        browser.poll();
        Ok(())
    }
    #[test]
    fn endpoint_keeps_order_and_only_selected_protocol() -> Result<()> {
        let mut entries = parse(br#"{"servers":[{"addresses":["tw-0.6+udp://[::1]:8304","tw-0.7+udp://[::1]:8305","tw-0.6+udp://127.0.0.1:8303","tw-0.7+udp://127.0.0.1:8306"],"info":{"name":"Dual"}}]}"#)?;
        let entry = &mut entries[0];
        entry.address = entry.addresses[1];
        assert_eq!(entry.endpoint(), "[::1]:8304,127.0.0.1:8303");
        entry.select_protocol(true);
        assert_eq!(
            entry.endpoint(),
            "tw-0.7+udp://[::1]:8305,tw-0.7+udp://127.0.0.1:8306"
        );
        Ok(())
    }
    #[test]
    fn protocol_switch_routes_search_copy_refresh_and_favorites() -> Result<()> {
        let mut b = Browser::default();
        b.filters.br_filter_string = "Dual;Seven".into();
        refresh_dual_list(&mut b)?;
        assert_eq!(b.filtered.len(), 2);
        b.filters.br_filter_serveraddress = "[::1]:8304".into();
        b.search();
        assert_eq!(b.filtered, [0]);
        assert_eq!(b.entries[0].endpoint(), "127.0.0.1:8303");
        b.select(1);
        b.switch_protocol();
        let url = "tw-0.7+udp://[::1]:8304";
        assert_eq!(b.entries[0].endpoint(), url);
        refresh_dual_list(&mut b)?;
        assert_eq!(b.entries[0].endpoint(), url);
        b.favorite(0);
        let mut data = serde_json::json!({});
        b.favorites.save(&mut data);
        assert_eq!(data["favorites"], serde_json::json!([url]));
        let mut restored = Browser {
            favorites_only: true,
            ..Default::default()
        };
        restored.favorites.load(&data);
        refresh_dual_list(&mut restored)?;
        assert_eq!(restored.filtered, [0]);
        assert_eq!(restored.entries[0].endpoint(), url);
        restored.select(1);
        restored.switch_protocol();
        assert_eq!(restored.filtered, [0]);
        assert_eq!(restored.entries[0].endpoint(), "127.0.0.1:8303");
        restored.favorite(0);
        assert!(restored.filtered.is_empty());
        for (i, url) in [(1, "tw-0.7+udp://127.0.0.1:8305"), (2, "127.0.0.1:8306")] {
            assert!(!b.entries[i].dual());
            b.entries[i].select_protocol(i == 2);
            assert_eq!(b.entries[i].endpoint(), url);
        }
        Ok(())
    }

    #[test]
    fn stale_timeout_cannot_replace_the_new_protocol_ping() -> Result<()> {
        let mut b = Browser {
            entries: parse(br#"{"servers":[{"addresses":["tw-0.6+udp://127.0.0.1:8303","tw-0.7+udp://127.0.0.1:8303"],"info":{"name":"Both"}}]}"#)?,
            ..Default::default()
        };
        b.search();
        let (tx, rx) = mpsc::channel();
        b.measuring = Some(rx);
        b.entries[0].ping = Ping::Pending;
        b.select(1);
        b.switch_protocol();
        tx.send((b.entries[0].address, false, Ping::Timeout))
            .unwrap();
        b.poll();
        assert!(!matches!(b.entries[0].ping, Ping::Pending | Ping::Timeout));
        assert_eq!(b.entries[0].endpoint(), "tw-0.7+udp://127.0.0.1:8303");
        Ok(())
    }
    #[test]
    fn time_scores_precede_unfinished_players_and_spectators() -> Result<()> {
        let list=parse(br#"{"servers":[{"addresses":["tw-0.6+udp://127.0.0.1:8303"],"info":{"name":"Room","client_score_kind":"time","clients":[{"name":"D","score":0,"is_player":false},{"name":"C","score":-9999},{"name":"B","score":123},{"name":"A","score":61}]}}]}"#)?;
        assert_eq!(
            list[0]
                .clients
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["A", "B", "C", "D"]
        );
        assert_eq!(list[0].score_label(61), "00:01:01");
        assert_eq!(list[0].score_label(-1), "—");
        assert_eq!(Score::parse("", "DDRace").format(-3601), "01:00:01");
        assert_eq!(Score::parse("points", "DDRace").format(-2), "-2");
        Ok(())
    }
    #[test]
    fn filtering_and_refresh_never_replace_a_typed_address() -> Result<()> {
        let mut b = Browser {
            host: "localhost:8309".into(),
            ..Default::default()
        };
        b.filters.br_filter_string = "Dual".into();
        refresh_dual_list(&mut b)?;
        assert_eq!(b.selected_id(), None);
        assert_eq!(b.host, "localhost:8309");
        b.select(1);
        assert_eq!(b.selected_id(), Some(0));
        let chosen = b.host.clone();
        b.filters.br_filter_string = "Seven".into();
        b.search();
        assert_eq!(b.selected_id(), None);
        refresh_dual_list(&mut b)?;
        assert_eq!(b.host, chosen);
        b.filters.br_filter_string.clear();
        b.search();
        assert_eq!(b.selected_id(), Some(0));
        Ok(())
    }
    #[test]
    fn scrolling_keeps_the_server_and_keyboard_navigation_reveals_it() {
        let mut b = Browser {
            entries: dual_list().unwrap(),
            filtered: vec![0; 100],
            selected: Some(8),
            ..Default::default()
        };
        b.servers.jump(44. * SERVER_LINE);
        assert_eq!(b.selected, Some(8));
        b.select(1);
        assert_eq!(b.selected, Some(9));
        assert_eq!(b.servers.offset, 9. * SERVER_LINE);
        b.select(isize::MAX);
        assert_eq!(b.selected, Some(99));
        assert!((b.servers.offset + b.list_height() - 100. * SERVER_LINE).abs() < 0.001);
        b.tab_height = PAUSE_TABS;
        b.select(isize::MAX);
        assert!((b.servers.offset + b.list_height() - 100. * SERVER_LINE).abs() < 0.001);
        b.filtered.clear();
        b.select(0);
        assert_eq!((b.servers.offset, b.selected), (0., None));
    }
    #[test]
    #[ignore = "requires DDNET_SERVER and loopback UDP"]
    fn selected_server_latency() -> Result<()> {
        use std::time::Instant;
        let (_server, address) = crate::test_server::start()?;
        let (info, ping) = rivive::server_info::query(address)?;
        let mut b = Browser {
            entries: vec![local(LanServer {
                protocol: LanProtocol::Six,
                info,
                address,
                ping,
            })],
            lan: true,
            ..Default::default()
        };
        b.search();
        assert_eq!(b.entries[0].map, "Tutorial");
        b.select(1);
        b.measure();
        assert!(matches!(b.entries[0].ping, Ping::Pending));
        let start = Instant::now();
        while b.measuring.is_some() {
            b.poll();
            ensure!(start.elapsed() < Duration::from_secs(3), "ping failed");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(matches!(b.entries[0].ping, Ping::Measured(_)));
        Ok(())
    }
    #[test]
    fn filter_by_mode_map_and_country() {
        let entries=parse(br#"{"servers":[{"addresses":["tw-0.7+udp://127.0.0.1:8303"],"info":{"name":"other"}},{"addresses":["tw-0.6+udp://127.0.0.1:8303"],"location":"eu:de","info":{"name":"Race","game_type":"DDRace","map":{"name":"Tutorial"},"max_clients":64,"clients":[{}]}}]}"#).unwrap();
        let mut b = Browser {
            entries,
            ..Default::default()
        };
        b.filters.br_filter_string = "tut".into();
        b.filters.br_filter_gametype = "ddrace".into();
        b.search();
        assert_eq!(b.filtered, [1]);
        assert_eq!(b.entries[1].country, "DE");
        assert!(b.entries[0].sixup && !b.entries[1].sixup);
        assert_eq!(b.entries[1].players, 1);
        b.filters.br_filter_gametype = "ctf".into();
        b.search();
        assert!(b.filtered.is_empty());
    }
    #[test]
    fn favorites_players_friends_and_sorting() {
        let entries=parse(br#"{"servers":[
        {"addresses":["tw-0.6+udp://127.0.0.1:8303"],"info":{"name":"Zulu","map":{"name":"Tutorial"},"max_clients":1,"clients":[{"name":"Runner","clan":"Cats"}]}},
        {"addresses":["tw-0.6+udp://127.0.0.2:8303"],"info":{"name":"Alpha","map":{"name":"Zoo"},"max_clients":2,"clients":[]}}]}"#).unwrap();
        let mut b = Browser {
            entries,
            sort: Sort::Name,
            ..Default::default()
        };
        b.search();
        assert_eq!(b.entries[b.filtered[0]].name, "Alpha");
        b.order = 1;
        b.search();
        let id = b.filtered[0];
        assert_eq!(b.entries[id].name, "Zulu");
        b.sort = Sort::Latency;
        b.search();
        let selected = b.filtered[0];
        b.select(1);
        let address = b.entries[id].address;
        b.record_ping(address, Ping::Measured(45));
        assert_eq!(b.filtered[0], id);
        assert_eq!(b.selected_id(), Some(selected));
        b.order = 1;
        b.search();
        assert_eq!(b.filtered[0], id);
        b.entries[id].ping = Ping::Unknown;
        b.restore_ping();
        assert!(matches!(b.entries[id].ping, Ping::Measured(45)));
        b.record_ping(address, Ping::Timeout);
        assert!(matches!(b.entries[id].ping, Ping::Timeout));
        for query in ["run", "CAT"] {
            b.filters.br_filter_string = query.into();
            b.search();
            assert_eq!(b.filtered, [id]);
        }
        b.filters.br_filter_string.clear();
        b.favorite(id);
        b.favorites_only = true;
        b.search();
        assert_eq!(b.filtered, [id]);
        b.favorite(id);
        assert!(b.filtered.is_empty());
        b.favorites_only = false;
        b.toggle_friend("Runner", "");
        b.filters.br_filter_friends = true;
        b.search();
        assert_eq!(b.filtered, [id]);
        b.filters.br_filter_friends = false;
        b.filters.br_filter_full = true;
        b.filters.br_filter_pw = true;
        b.search();
        assert_eq!(b.entries[b.filtered[0]].name, "Alpha");
    }
    #[test]
    fn ping_all_deduplicates_and_poll_pings_records_results() -> Result<()> {
        let mut empty = Browser::default();
        assert_eq!(empty.ping_all(), 0);
        assert!(empty.pings.is_none());
        let mut b = Browser {
            entries: parse(
                br#"{"servers":[
                {"addresses":["tw-0.6+udp://127.0.0.1:8303"],"info":{"name":"A"}},
                {"addresses":["tw-0.6+udp://127.0.0.1:8303"],"info":{"name":"A dup"}},
                {"addresses":["tw-0.7+udp://127.0.0.1:8303"],"info":{"name":"A seven"}}
            ]}"#,
            )?,
            ..Default::default()
        };
        assert_eq!(b.ping_all(), 2);
        assert!(b.pings.is_some() && b.ping_token.is_some());
        b.cancel_pings();
        assert!(b.pings.is_none() && b.ping_token.is_none());
        let (tx, rx) = mpsc::channel();
        b.pings = Some(rx);
        let addr: SocketAddr = "127.0.0.1:8303".parse()?;
        tx.send((addr, false, Ping::Measured(19))).unwrap();
        drop(tx);
        b.poll();
        assert!(b.pings.is_none());
        assert!(matches!(b.entries[0].ping, Ping::Measured(19)));
        assert!(matches!(b.entries[1].ping, Ping::Measured(19)));
        Ok(())
    }
    #[test]
    #[ignore = "uses the official DDNet master list"]
    fn live_master() {
        let list = fetch().unwrap();
        let skins = list
            .iter()
            .flat_map(|s| &s.clients)
            .filter(|p| p.skin.is_some())
            .count();
        println!("{} compatible servers, {skins} player skins", list.len());
        assert!(skins > 0);
    }
}
