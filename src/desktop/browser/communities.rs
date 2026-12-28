//! Community membership is assigned by the DDNet directory, never by
//! matching a substring of the name supplied by a game server.
use super::*;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

const LIMIT: u64 = 4 * 1024 * 1024;
const TTL: Duration = Duration::from_secs(30 * 60);
fn valid(s: &str) -> bool {
    !s.trim().is_empty() && s.len() < 32 && !s.chars().any(char::is_control)
}
#[derive(Debug)]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub region: String,
    pub flag: i32,
    pub kind: String,
}
impl Default for Tag {
    fn default() -> Self {
        Self {
            id: "none".into(),
            name: "None".into(),
            region: "none".into(),
            flag: -1,
            kind: "None".into(),
        }
    }
}
#[derive(Default)]
struct Directory {
    map_mirror: Option<String>,
    icons: Vec<icons::Spec>,
    location: Location,
    servers: BTreeMap<SocketAddr, Arc<Tag>>,
    names: BTreeMap<String, String>,
}
impl Directory {
    fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() as u64 <= LIMIT, "community directory too large");
        let root: Value = serde_json::from_slice(bytes)?;
        let mut dir = Self {
            map_mirror: root["map-download-url"]
                .as_str()
                .filter(|s| s.len() < 100)
                .map(str::to_owned),
            location: Location::parse(root["location"].as_str().unwrap_or("")),
            ..Default::default()
        };
        for c in root["communities"]
            .as_array()
            .context("missing communities")?
            .iter()
            .take(256)
        {
            let Some(id) = c["id"]
                .as_str()
                .filter(|s| valid(s) && !matches!(*s, "all" | "none"))
            else {
                continue;
            };
            let name = clean(&c["name"]);
            if name.is_empty() || dir.names.contains_key(id) {
                continue;
            }
            let rows = c["servers"]
                .as_array()
                .or_else(|| c["icon"]["servers"].as_array())
                .or_else(|| match id {
                    "ddnet" => root["servers"].as_array(),
                    "kog" => root["servers-kog"].as_array(),
                    _ => None,
                });
            let Some(rows) = rows else { continue };
            for row in rows {
                let Some(region) = row["name"].as_str().filter(|s| valid(s)) else {
                    continue;
                };
                let Some(flag) = row["flagId"].as_i64().filter(|n| (-1..=999).contains(n)) else {
                    continue;
                };
                let Some(types) = row["servers"].as_object() else {
                    continue;
                };
                for (kind, addresses) in types {
                    if !valid(kind) {
                        continue;
                    }
                    let Some(addrs) = addresses.as_array() else {
                        continue;
                    };
                    let tag = Arc::new(Tag {
                        id: id.into(),
                        name: name.clone(),
                        region: region.into(),
                        flag: flag as i32,
                        kind: kind.clone(),
                    });
                    for peer in addrs
                        .iter()
                        .filter_map(|a| a.as_str()?.parse::<SocketAddr>().ok())
                    {
                        ensure!(dir.servers.len() < 40000, "too many community addresses");
                        if peer.port() != 0 {
                            dir.servers.entry(peer).or_insert_with(|| tag.clone());
                        }
                    }
                }
            }
            if dir.icons.len() < 64
                && let Some(icon) = icons::Spec::parse(id, &c["icon"])
            {
                dir.icons.push(icon);
            }
            dir.names.insert(id.into(), name);
        }
        ensure!(!dir.servers.is_empty(), "no community servers");
        Ok(dir)
    }
    fn fetch(cache: Option<&Path>) -> Result<Self> {
        let cached = cache.and_then(|file| {
            let meta = fs::metadata(file).ok()?;
            if !meta.is_file() || meta.len() > LIMIT {
                return None;
            }
            let data = fs::File::open(file).ok()?;
            let dir = Self::read(data).ok()?;
            let fresh = meta.modified().ok()?.elapsed().is_ok_and(|age| age < TTL);
            Some((dir, fresh))
        });
        if let Some((dir, true)) = cached {
            return Ok(dir);
        }
        let request = || -> Result<Self> {
            // Intentionally omit the optional player-name query.
            let response = rivive::http_request(
                ureq::get("https://info.ddnet.org/info").timeout(Duration::from_secs(8)),
            )?;
            let mut bytes = Vec::new();
            response
                .into_reader()
                .take(LIMIT + 1)
                .read_to_end(&mut bytes)?;
            let directory = Self::parse(&bytes)?;
            if let Some(path) = cache {
                let _ = rivive::store_cache_file(path, &bytes);
            }
            Ok(directory)
        };
        request().or_else(|e| cached.map(|(dir, _)| dir).ok_or(e))
    }
    fn read(file: fs::File) -> Result<Self> {
        let mut bytes = Vec::new();
        file.take(LIMIT + 1).read_to_end(&mut bytes)?;
        Self::parse(&bytes)
    }
}
type Exclusions = BTreeMap<String, BTreeSet<String>>;
#[derive(Default)]
pub struct Groups {
    pub icons: icons::Icons,
    directory: Directory,
    pending: Option<Receiver<Result<Directory>>>,
    loaded: Option<Instant>,
    pub cache: Option<PathBuf>,
    pub favorites: Vec<String>,
    pub hidden: BTreeSet<String>,
    pub regions: Exclusions,
    pub types: Exclusions,
    pub active: Option<String>,
    pub open: bool,
    pub offsets: [usize; 3],
    pub inline_offsets: [usize; 3],
    pub show_types: bool,
    pub rows: [Vec<Row>; 3],
    masked: [BTreeSet<String>; 2],
}
#[derive(Default)]
pub struct Row {
    pub key: String,
    pub label: String,
    pub flag: Option<i32>,
    pub count: usize,
    pub players: usize,
}
impl Groups {
    pub fn map_mirror(&self) -> Option<&str> {
        self.directory.map_mirror.as_deref()
    }
    pub(super) fn tutorial(&self, addr: &SocketAddr) -> bool {
        self.directory
            .servers
            .get(addr)
            .is_some_and(|tag| tag.id == "ddnet" && tag.kind == "Tutorial")
    }
    pub fn scope(&self) -> &str {
        self.active.as_deref().unwrap_or("all")
    }
    pub(super) fn location(&self) -> Location {
        self.directory.location
    }
    pub fn ready(&self) -> bool {
        !self.directory.servers.is_empty()
    }
    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }
    pub fn name(&self, id: &str) -> String {
        self.directory
            .names
            .get(id)
            .cloned()
            .unwrap_or_else(|| id.into())
    }
    pub fn refresh(&mut self) {
        if self.pending.is_some() || self.loaded.is_some_and(|t| t.elapsed() < TTL) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let cache = self.cache.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Directory::fetch(cache.as_deref()));
        });
    }
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.pending else {
            return false;
        };
        let result = rx.try_recv();
        if matches!(result, Err(mpsc::TryRecvError::Empty)) {
            return false;
        }
        self.pending = None;
        if let Ok(Ok(dir)) = result {
            self.icons.start(
                &dir.icons,
                self.cache
                    .as_deref()
                    .map(|p| p.with_file_name("communityicons")),
            );
            self.directory = dir;
            self.loaded = Some(Instant::now());
            if self
                .active
                .as_ref()
                .is_some_and(|id| !self.directory.names.contains_key(id) && id != "none")
            {
                self.active = None;
            }
            return true;
        }
        false
    }
    pub fn assign(&self, entries: &mut [Entry]) {
        let none = Arc::new(Tag::default());
        for e in entries {
            let group = e
                .all_addresses()
                .find_map(|ip| self.directory.servers.get(ip))
                .unwrap_or(&none)
                .clone();
            e.group = group;
        }
    }
    pub fn reset(&mut self) {
        self.hidden.clear();
        self.regions.clear();
        self.types.clear();
        self.active = None;
        self.offsets = [0; 3];
        self.inline_offsets = [0; 3];
    }
    pub fn filtered(&self) -> bool {
        self.active.is_some()
            || !self.hidden.is_empty()
            || [&self.types, &self.regions]
                .iter()
                .any(|m| m.get(self.scope()).is_some_and(|v| !v.is_empty()))
    }
    fn selected(&self, id: &str) -> bool {
        self.active
            .as_deref()
            .map_or_else(|| !self.hidden.contains(id), |wanted| id == wanted)
    }
    pub fn excluded(&self, column: usize, key: &str) -> bool {
        if column == 0 {
            self.hidden.contains(key)
        } else {
            self.masked[column - 1].contains(key)
        }
    }
    fn replace_exclusions(&mut self, col: usize, values: BTreeSet<String>) {
        let scope = self.scope().to_owned();
        if col == 0 {
            self.active = None;
            self.hidden = values;
        } else {
            let map = if col == 1 {
                &mut self.regions
            } else {
                &mut self.types
            };
            if values.is_empty() {
                map.remove(&scope);
            } else {
                map.insert(scope, values);
            }
        }
    }
    pub fn only(&mut self, col: usize, key: &str) {
        let mut values: BTreeSet<_> = self.rows[col]
            .iter()
            .filter(|r| r.key != key)
            .map(|r| r.key.clone())
            .collect();
        if !self.excluded(col, key) && values.iter().all(|s| self.excluded(col, s)) {
            values.clear();
        }
        self.replace_exclusions(col, values);
    }
    // The compact DDNet filters operate on the currently selectable items.
    // Other communities may expose additional countries and game types later.
    pub fn filter_click(&mut self, col: usize, key: &str, button: winit::event::MouseButton) {
        use winit::event::MouseButton;
        let rows = &self.rows[col];
        let mut values = match col {
            0 => self.hidden.clone(),
            1 => self.regions.get(self.scope()).cloned().unwrap_or_default(),
            _ => self.types.get(self.scope()).cloned().unwrap_or_default(),
        };
        let other = |r: &Row| r.key != key && !(col != 0 && r.key.eq_ignore_ascii_case("none"));
        let all = values.is_empty();
        let last = !self.excluded(col, key)
            && rows
                .iter()
                .filter(|r| other(r))
                .all(|r| self.excluded(col, &r.key));
        if button == MouseButton::Middle || (!all && last) {
            for row in rows {
                values.remove(&row.key);
                if let Some(flag) = row.flag {
                    values.remove(&flag.to_string());
                }
            }
        } else if all && button == MouseButton::Left {
            values.extend(rows.iter().filter(|r| other(r)).map(|r| r.key.clone()));
        } else if self.excluded(col, key) {
            values.remove(key);
            if let Some(flag) = rows.iter().find(|r| r.key == key).and_then(|r| r.flag) {
                values.remove(&flag.to_string());
            }
        } else if rows.len() > 1 {
            values.insert(key.into());
        }
        self.replace_exclusions(col, values);
    }
    pub fn toggle(&mut self, col: usize, key: &str) -> Result<()> {
        let mut values = if col == 0 {
            self.hidden.clone()
        } else {
            self.masked[col - 1].clone()
        };
        if !values.remove(key) {
            update(&mut values, key.into(), true)?;
        }
        if self.rows[col].iter().all(|r| values.contains(&r.key)) {
            values.clear();
        }
        self.replace_exclusions(col, values);
        Ok(())
    }
    pub fn change(
        &mut self,
        add: bool,
        what: &str,
        id: String,
        value: Option<String>,
    ) -> Result<()> {
        ensure!(valid(&id), "invalid community id");
        match what {
            "favorite_community" => {
                ensure!(id != "all" && value.is_none(), "expected community id");
                self.favorites.retain(|s| s != &id);
                if add {
                    if self.favorites.len() >= 5 {
                        self.favorites.remove(0);
                    }
                    self.favorites.push(id);
                }
                if self
                    .active
                    .as_ref()
                    .is_some_and(|x| !self.favorites.contains(x))
                {
                    self.active = None;
                }
            }
            "excluded_community" => {
                ensure!(id != "all" && value.is_none(), "expected community id");
                update(&mut self.hidden, id, add)?;
            }
            "excluded_type" | "excluded_country" => {
                let v = value
                    .filter(|s| valid(s))
                    .context("expected community and country or type")?;
                let map = if what == "excluded_type" {
                    &mut self.types
                } else {
                    &mut self.regions
                };
                if add {
                    ensure!(
                        map.len() < 256 || map.contains_key(&id),
                        "too many communities"
                    );
                    update(map.entry(id).or_default(), v, true)?;
                } else if let Some(set) = map.get_mut(&id) {
                    set.remove(&v);
                    if set.is_empty() {
                        map.remove(&id);
                    }
                }
            }
            _ => bail!("unknown community command"),
        }
        Ok(())
    }
    pub fn load(&mut self, v: &Value) {
        self.reset();
        self.favorites.clear();
        let data = &v["browser_groups"];
        if !data["favorites"].is_array() {
            self.favorites.push("ddnet".into());
        }
        for (key, what) in [
            ("favorites", "favorite_community"),
            ("hidden", "excluded_community"),
        ] {
            for id in data[key]
                .as_array()
                .into_iter()
                .flatten()
                .take(256)
                .filter_map(Value::as_str)
            {
                let _ = self.change(true, what, id.into(), None);
            }
        }
        for (key, what) in [
            ("countries", "excluded_country"),
            ("types", "excluded_type"),
        ] {
            for (id, items) in data[key].as_object().into_iter().flatten().take(256) {
                for s in items
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(256)
                    .filter_map(Value::as_str)
                {
                    let _ = self.change(true, what, id.clone(), Some(s.into()));
                }
            }
        }
    }
    pub fn save(&self, v: &mut Value) {
        v["browser_groups"] = json!({"favorites":self.favorites,"hidden":self.hidden,"countries":self.regions,"types":self.types});
    }
    // Counts and selectable values are recalculated on changes, never in the draw loop.
    pub fn recount(&mut self, entries: &[Entry]) {
        let mut columns: [BTreeMap<&str, Row>; 3] = Default::default();
        // The community directory may be ready before the master list.
        // Let the player configure filters while the list is still loading.
        let fallback = self
            .directory
            .servers
            .values()
            .filter(|_| entries.is_empty());
        for t in entries.iter().map(|e| &e.group).chain(fallback) {
            for (i, key) in [t.id.as_str(), t.region.as_str(), t.kind.as_str()]
                .into_iter()
                .enumerate()
            {
                if i != 0 && !self.selected(&t.id) {
                    break;
                }
                columns[i]
                    .entry(key)
                    .or_insert_with(|| Row {
                        key: key.into(),
                        label: if i == 0 { t.name.clone() } else { key.into() },
                        flag: (i == 1).then_some(t.flag),
                        count: 0,
                        players: 0,
                    })
                    .count += 1;
            }
        }
        for entry in entries {
            if let Some(row) = columns[0].get_mut(entry.group.id.as_str()) {
                row.players += entry.players;
            }
        }
        self.rows = columns.map(|m| m.into_values().collect());
        self.rows[0]
            .sort_by_key(|row| (std::cmp::Reverse(row.players), std::cmp::Reverse(row.count)));
        for i in 0..2 {
            let map = if i == 0 { &self.regions } else { &self.types };
            let mask = &mut self.masked[i];
            mask.clear();
            if let Some(set) = map.get(self.active.as_deref().unwrap_or("all")) {
                for row in &self.rows[i + 1] {
                    if set.contains(&row.key)
                        || row.flag.is_some_and(|f| set.contains(&f.to_string()))
                    {
                        mask.insert(row.key.clone());
                    }
                }
                // Selecting every exclusion is equivalent to clearing this column in DDNet.
                if mask.len() == self.rows[i + 1].len() {
                    mask.clear();
                }
            }
        }
    }
    pub fn predicate(&self) -> impl Fn(&Tag) -> bool + '_ {
        move |t| {
            self.selected(&t.id)
                && !self.masked[0].contains(&t.region)
                && !self.masked[1].contains(&t.kind)
        }
    }
}
fn update(set: &mut BTreeSet<String>, v: String, add: bool) -> Result<()> {
    if add {
        ensure!(set.len() < 256 || set.contains(&v), "too many exclusions");
        set.insert(v);
    } else {
        set.remove(&v);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn directory() -> Vec<u8> {
        serde_json::to_vec(&json!({
            "map-download-url":"https://mirror.ddnet.org/maps",
            "news":"New maps",
            "communities":[
                {"id":"ddnet","name":"Network"},
                {"id":"kog","name":"King of Gores"},
                {"id":"another","name":"Private Club","icon":{"servers":[
                    {"name":"RUS","flagId":643,"servers":{"Trick Map":["127.0.0.4:8303","bogus"]}}]}},
                {"id":"modern","name":"Modern","servers":[
                    {"name":"DEU","flagId":276,"servers":{"DM":["127.0.0.5:8303"]}}]},
                {"id":"broken","name":"Serverless"}
            ],
            "servers":[
                {"name":"RUS","flagId":643,"servers":{"Race":["127.0.0.1:8303"]}},
                {"name":"EUR","flagId":901,"servers":{"Test":["127.0.0.2:8303"]}}
            ],
            "servers-kog":[{"name":"EUR","flagId":901,"servers":{"Gores":["127.0.0.3:8303"]}}]
        })).unwrap()
    }
    fn sample() -> Browser {
        let list = (1..=6)
            .map(|n| {
                json!({"addresses":[format!("tw-0.6+udp://[::1]:{}",8400+n),
            format!("tw-0.6+udp://127.0.0.{n}:8303")],"info":{"name":"Server","max_clients":64}})
            })
            .collect::<Vec<_>>();
        let mut b = Browser {
            entries: parse(&serde_json::to_vec(&json!({"servers":list})).unwrap()).unwrap(),
            ..Default::default()
        };
        b.groups.directory = Directory::parse(&directory()).unwrap();
        assert_eq!(b.groups.map_mirror(), Some("https://mirror.ddnet.org/maps"));
        b.groups.assign(&mut b.entries);
        b.search();
        b
    }
    #[test]
    fn reset_keeps_the_community_tab_and_other_tabs_filters() {
        let mut b = sample();
        b.groups.favorites.push("ddnet".into());
        b.groups.hidden.insert("kog".into());
        b.groups
            .regions
            .insert("all".into(), BTreeSet::from(["EUR".into()]));
        b.set_page(9, false);
        b.groups
            .filter_click(1, "EUR", winit::event::MouseButton::Left);
        b.reset_filters();
        assert_eq!(b.page(), 9);
        assert_eq!(b.filtered.len(), 2);
        assert!(b.groups.hidden.contains("kog"));
        assert!(b.groups.regions["all"].contains("EUR"));
    }
    #[test]
    fn compact_filters_select_toggle_restore_and_preserve_unavailable_items() {
        use winit::event::MouseButton::*;
        let mut b = sample();
        b.groups.filter_click(0, "ddnet", Left);
        b.search();
        assert_eq!(b.filtered.len(), 2);
        b.groups.filter_click(1, "EUR", Left);
        b.search();
        assert_eq!(b.filtered.len(), 1);
        b.groups.filter_click(1, "EUR", Left);
        b.search();
        assert_eq!(b.filtered.len(), 2);
        b.groups.filter_click(0, "ddnet", Middle);
        b.search();
        assert_eq!(b.filtered.len(), 6);
        b.groups.filter_click(1, "RUS", Left);
        b.search();
        assert!(!b.groups.excluded(1, "none"));
        b.groups.filter_click(1, "RUS", Middle);
        b.groups.filter_click(0, "kog", Right);
        b.search();
        assert_eq!(b.filtered.len(), 5);
        b.groups
            .regions
            .entry("all".into())
            .or_default()
            .insert("missing".into());
        b.groups.filter_click(1, "EUR", Middle);
        assert!(b.groups.regions["all"].contains("missing"));
    }
    #[test]
    fn tutorial_uses_only_official_addresses_and_reserves_ten_player_slots() {
        let mut b = sample();
        for i in 0..3 {
            let addr = format!("127.0.0.{}:8303", i + 1).parse().unwrap();
            let old = &b.entries[i].group;
            b.groups.directory.servers.insert(
                addr,
                Arc::new(Tag {
                    id: old.id.clone(),
                    kind: "Tutorial".into(),
                    ..Default::default()
                }),
            );
        }
        b.entries[0].ping = Ping::Estimated(99);
        b.entries[1].ping = Ping::Measured(14);
        b.entries[2].ping = Ping::Measured(1);
        b.entries[3].name = "DDNet Tutorial".into();
        b.entries[3].ping = Ping::Measured(0);
        b.entries[1].playing = (54, 64);
        b.filters.br_filter_string = "no matches".into();
        b.search();
        assert_eq!(b.tutorial().as_deref(), Some("127.0.0.2:8303"));
        b.entries[1].playing = (55, 64);
        assert_eq!(b.tutorial().as_deref(), Some("127.0.0.1:8303"));
        b.entries[0].locked = true;
        assert!(b.tutorial().is_none());
        b.entries[1].playing = (0, 64);
        b.entries[1]
            .alternate
            .push("127.0.0.2:8303".parse().unwrap());
        b.entries[1].addresses.retain(|a| a.is_ipv6());
        assert_eq!(b.tutorial().as_deref(), Some("tw-0.7+udp://127.0.0.2:8303"));
        b.lan = true;
        assert!(b.tutorial().is_none());
    }
    #[test]
    fn directory_schemas_alternate_addresses_and_search() {
        let mut b = sample();
        let ids: Vec<_> = b.entries.iter().map(|e| e.group.id.as_str()).collect();
        assert_eq!(ids, ["ddnet", "ddnet", "kog", "another", "modern", "none"]);
        assert_eq!(b.groups.rows[0][0].count, 2);
        let group = &b.entries[3].group;
        assert_eq!(group.name, "Private Club");
        assert_eq!(group.region, "RUS");
        assert_eq!(group.kind, "Trick Map");
        b.groups
            .filter_click(0, "another", winit::event::MouseButton::Left);
        b.search();
        assert_eq!(b.filtered, [3]);
        b.reset_filters();
        b.favorites_only = true;
        b.favorites
            .command("add_favorite", &["127.0.0.4".into()])
            .unwrap();
        b.search();
        assert_eq!(b.filtered, [3]);
        b.favorite(3);
        assert!(b.filtered.is_empty());
        assert!(Directory::parse(br#"{"communities":[]}"#).is_err());
        assert!(Directory::parse(&vec![0; LIMIT as usize + 1]).is_err());
    }
    #[test]
    fn favorite_tabs_independent_domains_and_lan() {
        let mut b = sample();
        b.groups
            .change(true, "excluded_country", "all".into(), Some("643".into()))
            .unwrap();
        b.groups
            .change(true, "excluded_type", "ddnet".into(), Some("Test".into()))
            .unwrap();
        b.groups
            .change(true, "excluded_community", "ddnet".into(), None)
            .unwrap();
        b.search();
        assert_eq!(b.filtered, [2, 4, 5]);
        assert!(b.groups.excluded(1, "RUS"));
        b.groups.active = Some("ddnet".into());
        b.search();
        assert_eq!(b.filtered, [0]);
        b.groups.toggle(2, "Race").unwrap();
        b.search();
        assert_eq!(b.filtered, [0, 1]);
        b.groups.only(1, "EUR");
        b.search();
        assert_eq!(b.filtered, [1]);
        b.groups.only(1, "EUR");
        b.search();
        assert_eq!(b.filtered, [0, 1]);
        b.lan = true;
        b.search();
        assert_eq!(b.filtered.len(), 6);
        b.lan = false;
        b.groups.active = None;
        b.search();
        assert_eq!(b.filtered, [2, 4, 5]);
        b.groups.only(0, "another");
        b.search();
        assert_eq!(b.filtered, [3]);
        b.reset_filters();
        assert_eq!(b.filtered.len(), 6);
    }
    #[test]
    fn delayed_directory_keeps_selection_and_roster() {
        let mut b = sample();
        b.selected = 3;
        b.details = Some(2);
        let (tx, rx) = mpsc::channel();
        b.groups.pending = Some(rx);
        b.groups.hidden.insert("ddnet".into());
        tx.send(Directory::parse(&directory())).unwrap();
        b.poll();
        assert_eq!(b.filtered[b.selected], 3);
        assert_eq!(b.details, Some(2));
        b.groups.hidden.insert("another".into());
        b.search_preserving_selection();
        assert_eq!(b.details, None);
    }
    #[test]
    fn pins_reorder_evict_and_roundtrip() {
        let mut g = Groups::default();
        for id in ["a", "b", "c", "d", "e", "a", "f"] {
            g.change(true, "favorite_community", id.into(), None)
                .unwrap();
        }
        assert_eq!(g.favorites, ["c", "d", "e", "a", "f"]);
        let mut v = json!({});
        g.change(
            true,
            "excluded_type",
            "all".into(),
            Some("Trick Map".into()),
        )
        .unwrap();
        g.save(&mut v);
        let mut other = Groups::default();
        other.load(&v);
        assert_eq!(g.favorites, other.favorites);
        assert_eq!(g.types, other.types);
        other.load(&json!({"browser_groups":{"favorites":[]}}));
        assert!(other.favorites.is_empty());
    }
    #[test]
    #[ignore = "uses DDNet public community directory and master"]
    fn live_directory() -> Result<()> {
        let dir = Directory::fetch(None)?;
        let mut b = Browser {
            entries: fetch()?,
            ..Default::default()
        };
        b.groups.directory = dir;
        b.groups.assign(&mut b.entries);
        b.groups.active = Some("ddnet".into());
        b.search();
        ensure!(!b.filtered.is_empty(), "missing DDNet addresses");
        println!(
            "{} DDNet servers among {} compatible servers, {} communities",
            b.filtered.len(),
            b.entries.len(),
            b.groups.directory.names.len()
        );
        assert!(b.filtered.iter().all(|&i| b.entries[i].group.id == "ddnet"));
        Ok(())
    }
}
