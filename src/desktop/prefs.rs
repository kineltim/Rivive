//! Only explicitly starred server addresses are saved. Never save passwords.
use super::{App, Locale, browser};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

const PROFILE_LIMIT: u64 = 8 * 1024 * 1024;

pub(super) fn path() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            if cfg!(windows) {
                std::env::var_os("APPDATA")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
            } else {
                None
            }
        })
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("rivive/settings.json"))
}

fn system_language() -> Locale {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|key| env::var(key).ok())
        .find(|lang| !lang.is_empty())
        .and_then(|lang| Locale::parse(&lang))
        .unwrap_or(Locale::ENGLISH)
}

pub struct Preferences(Value);
impl Preferences {
    pub(super) fn backend(&self) -> super::vulkan::Backend {
        self.0["gfx_backend"]
            .as_str()
            .and_then(super::vulkan::Backend::parse)
            .unwrap_or_default()
    }
    pub(super) fn gpu_name(&self) -> &str {
        self.0["gfx_gpu_name"]
            .as_str()
            .filter(|n| !n.is_empty() && n.len() <= 255 && !n.chars().any(char::is_control))
            .unwrap_or("auto")
    }
    pub fn load() -> Self {
        path().map_or_else(|| Self(json!({})), |path| Self::load_from(&path))
    }

    fn load_from(path: &Path) -> Self {
        // Only a missing profile is new. An unreadable or damaged one must
        // survive both the automatic import and the save on exit.
        let data = match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Self(json!({})),
            Ok(meta)
                if meta.is_file()
                    && super::ddnet::ordinary(&meta)
                    && meta.len() <= PROFILE_LIMIT =>
            {
                fs::read(path)
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            }
            _ => None,
        };
        match data.filter(Value::is_object) {
            Some(profile) => Self(profile),
            None => {
                eprintln!("Cannot load {}, leaving it unchanged", path.display());
                Self(Value::Null)
            }
        }
    }

    pub(super) fn startup(app: &mut App, in_menu: bool) -> Self {
        let mut prefs = Self::load();
        if prefs.0.is_object()
            && prefs.0["ddnet_settings_imported"] != true
            && let Some(source) = super::ddnet::directory()
        {
            let fresh = prefs.0.as_object().is_some_and(|o| o.is_empty());
            let mut fields = json!({});
            Self::collect(app, &mut fields);
            if let Err(e) = super::ddnet::import_settings(&source, &fields, &mut prefs.0) {
                eprintln!("DDNet settings: {e:#}");
            }
            // Prefill only the first menu. Never connect, forward a password
            // to a different host, or save the last address in settings.json.
            if fresh
                && in_menu
                && app.config.password.is_empty()
                && let Some(address) = prefs.0["ui_server_address"].as_str()
            {
                address.clone_into(&mut app.address);
                address.clone_into(&mut app.browser.host);
            }
        }
        prefs
    }

    pub fn apply(&self, app: &mut App) {
        let v = &self.0;
        app.hud.load(v);
        app.options.load(v);
        app.options.dbg_websockets = 0;
        app.display.analysis = [
            "gfx_3d_texture_analysis_renderer",
            "gfx_3d_texture_analysis_version",
        ]
        .map(|key| {
            v[key]
                .as_str()
                .filter(|s| s.len() < 128 && !s.chars().any(char::is_control))
                .unwrap_or_default()
                .to_owned()
        });
        // Rivive profiles predating these markers already have their own
        // prediction and key defaults. Do not migrate user choices twice.
        if !v["binds"].is_null() && v["cl_race_binds_set"].is_null() {
            app.options.cl_race_binds_set = 3;
        }
        if v["cl_show_welcome"].is_null() && !v["ru"].is_null() {
            app.options.cl_show_welcome = 0;
        }
        app.sync_log_levels();
        #[cfg(target_os = "linux")]
        if let Some(name) = v["cl_input_fifo"].as_str()
            && let Err(e) = app.console.set_input_fifo(name)
        {
            app.console.error(e.to_string());
        }
        if let Some(name) = v["logfile"].as_str()
            && let Err(e) = app.console.set_logfile(name)
        {
            app.console.error(e.to_string());
        }
        if v["rivive_news_revision"].as_u64() != Some(super::ui::news::revision()) {
            app.options.ui_unread_news = 1;
        }
        if let Some(seed) = v["cl_timeout_seed"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() < 64 && !s.chars().any(char::is_control))
        {
            app.config.timeout_seed = seed.to_owned();
        }
        app.config
            .map_download
            .allow_http(app.options.http_allow_insecure != 0);
        if let Some(url) = v["cl_map_download_url"].as_str() {
            let _ = app.config.map_download.set_base(url);
        }
        app.sync_map_download();
        app.packs.load(v);
        if let Some(name) = v["cl_menu_map"].as_str() {
            let _ = app.menu_theme.select(name);
        }
        if v["gfx_fullscreen"].is_null() && v["fullscreen"].as_bool() == Some(true) {
            app.options.gfx_fullscreen = 2;
        }
        if let Some(name) = v["cl_background_entities"].as_str() {
            let _ = app.entity_background.select(name);
        }
        app.display.gpu_name = self.gpu_name().to_owned();
        app.display.backend = self.backend();
        app.display.preferred = serde_json::from_value::<(u32, u32)>(v["window_size"].clone())
            .ok()
            .filter(|&(w, h)| (320..=16384).contains(&w) && (240..=16384).contains(&h));
        app.browser.filters = browser::Filters::initial();
        app.browser.filters.load(v);
        app.browser.groups.load(v);
        app.browser.load_pages(v);
        app.browser.load_order(v);
        app.demo_options.load(v);
        app.browser
            .indicate_finished(v["br_indicate_finished"] == 1);
        let join = &mut app.config.join;
        for (i, key) in ["player_default_eyes", "dummy_default_eyes"]
            .into_iter()
            .enumerate()
        {
            if let Some(n) = v[key].as_u64().filter(|n| *n <= 5) {
                join.eyes[i] = n as u8;
            }
        }
        if let Some(n) = v["cl_eye_duration"]
            .as_u64()
            .filter(|n| (1..=999999).contains(n))
        {
            join.eye_duration = n as u32;
        }
        join.eye_wheel = v["cl_eye_wheel"].as_bool().unwrap_or(true);
        if let Some(text) = v["cl_run_on_join"]
            .as_str()
            .filter(|s| rivive::JoinSettings::valid_command(s))
        {
            join.run_on_join = text.into();
        }
        app.skin_settings.load(v);
        for (key, flag, dest) in [
            ("player7", "--skin7", &mut app.config.skin7),
            ("dummy7", "--dummy-skin7", &mut app.config.dummy_skin7),
        ] {
            if !env::args().any(|arg| arg == flag) {
                *dest = rivive::Skin7::from_json(&v[key]).ok();
            }
        }
        app.skin_filter = v["cl_skin_filter_string"]
            .as_str()
            .filter(|s| s.len() < 25 && !s.chars().any(char::is_control))
            .unwrap_or_default()
            .into();
        app.keys.chat.load(v);
        app.video.load(v);
        app.reports.load(v);
        app.keys.camera.load(v);
        if let Some(guid) = v["inp_controller_guid"]
            .as_str()
            .and_then(super::controller::guid)
        {
            app.keys.controller_guid = guid;
        }
        app.config.dummy_clan = v["dummy_clan"]
            .as_str()
            .filter(|s| s.len() < 12 && !s.chars().any(char::is_control))
            .map(str::to_owned);
        for name in ["cl_port", "cl_dummy_port", "cl_contact_port"] {
            if name == "cl_port" && env::args().any(|arg| arg == "--port") {
                continue;
            }
            if let Some(port) = v[name].as_u64().and_then(|v| u16::try_from(v).ok()) {
                app.set_port(name, port);
            }
        }
        app.config.dummy_country = v["dummy_country"]
            .as_i64()
            .filter(|v| (-1..=999).contains(v))
            .map(|v| v as i32);
        app.dummy_settings.reset = v["cl_dummy_resetonswitch"].as_u64().unwrap_or(0).min(2) as u8;
        app.dummy_settings.restore =
            v["cl_dummy_restore_weapon"].as_u64().unwrap_or(1).min(1) as u8;
        app.keys.bindings.load(&v["binds"]);
        app.keys
            .bindings
            .upgrade_race_binds(app.options.cl_race_binds_set);
        app.options.cl_race_binds_set = 3;
        app.browser.favorites.load(v);
        let ignore = v["cl_friends_ignore_clan"].as_bool().unwrap_or(true);
        app.browser.friends = super::contacts::decoded(&v["friends"], ignore);
        app.config.foes = super::contacts::decoded(&v["foes"], ignore);
        for (prefix, colors) in [
            ("player", &mut app.config.colors),
            ("dummy", &mut app.config.dummy_colors),
        ] {
            let color = |k: &str| {
                v[format!("{prefix}_color_{k}")]
                    .as_i64()
                    .filter(|n| (0..=0xffffff).contains(n))
                    .unwrap_or(65408) as i32
            };
            colors.enabled = v[format!("{prefix}_use_custom_color")]
                .as_bool()
                .unwrap_or_default();
            colors.body = color("body");
            colors.feet = color("feet");
        }
        if !env::args().any(|a| a == "--clan")
            && let Some(clan) = v["clan"]
                .as_str()
                .filter(|s| s.len() < 12 && !s.chars().any(char::is_control))
        {
            app.config.clan = clan.into();
        }
        if !env::args().any(|a| a == "--country")
            && let Some(country) = v["country"].as_i64().filter(|n| (-1..=999).contains(n))
        {
            app.config.country = country as i32;
        }
        app.locale = v["cl_languagefile"]
            .as_str()
            .and_then(Locale::parse)
            .or_else(|| v["ru"].as_bool().map(Locale::legacy))
            .unwrap_or_else(system_language);
        if let Some(value) = v["conn_timeout"]
            .as_i64()
            .and_then(|v| i32::try_from(v).ok())
        {
            let _ = app.set_connection_value("conn_timeout", value);
        }
        app.reconnect_timeout = v["cl_reconnect_timeout"].as_u64().unwrap_or(120).min(600);
        app.reconnect_full = v["cl_reconnect_full"].as_u64().unwrap_or(5).min(600);
        app.favorite_skins = v["favorite_skins"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str())
            .filter(|s| s.len() < 24)
            .take(256)
            .map(str::to_owned)
            .collect();
        app.config.ghosts = v["cl_race_ghost"].as_bool().unwrap_or(true);
        app.show_ghost = v["cl_race_show_ghost"].as_bool().unwrap_or(true);
        app.save_ghost = v["cl_race_save_ghost"].as_bool().unwrap_or(true);
        app.ghost_alpha = v["cl_race_ghost_alpha"].as_u64().unwrap_or(40).min(100) as u8;
        if v["cl_auto_race_record"].as_bool().unwrap_or(false) {
            app.config.race_demo_dir = super::demos::directory().ok().map(|d| d.join("auto/race"));
        }
        app.config.race_server_control =
            v["cl_race_record_server_control"].as_bool().unwrap_or(true);
        app.config.demo_name = v["cl_demo_name"].as_bool().unwrap_or(true);
        if v["cl_auto_demo_record"].as_bool().unwrap_or(false) {
            app.config.auto_demo_dir = super::demos::directory().ok().map(|p| p.join("auto"));
        }
        app.config.auto_demo_max = v["cl_auto_demo_max"].as_u64().unwrap_or(10).min(1000) as u32;
        app.config.auto_demo_on_connect = v["cl_auto_demo_on_connect"].as_bool().unwrap_or(false);
        app.config.replays = v["cl_replays"].as_bool().unwrap_or(false);
        app.config.replay_length =
            v["cl_replay_length"].as_u64().unwrap_or(30).clamp(10, 600) as u32;
        for &name in rivive::PredictionOptions::NAMES {
            if let Some(value) = v[name].as_i64().and_then(|v| i32::try_from(v).ok()) {
                let _ = app.config.prediction_options.set(name, value);
            }
        }
        app.config.predict_weapons = v["cl_antiping_weapons"].as_bool().unwrap_or(true);
        if v["cl_config_version"] == 0
            && app.config.prediction_options.get("cl_antiping") == Some(0)
        {
            for name in ["cl_antiping_players", "cl_antiping_grenade"] {
                let _ = app.config.prediction_options.set(name, 1);
            }
            app.config.predict_weapons = true;
        }
        app.options.cl_config_version = app.options.cl_config_version.max(1);
        app.config.preinput = v["cl_antiping_preinput"].as_bool().unwrap_or(true);
        app.keys.sensitivity = v["sensitivity"]
            .as_f64()
            .unwrap_or(f64::from(super::input::MOUSE_SENS_DEFAULT) / 100.)
            .clamp(0.01, f64::from(super::input::MOUSE_SENS_MAX) / 100.)
            as f32;
        if v["cl_overlay_entities"].is_null() && v["entities"].as_bool() == Some(true) {
            app.options.cl_overlay_entities = 100;
        }
        app.zoom = v["zoom"]
            .as_f64()
            .map(|z| (z as f32).clamp(super::camera::MIN_ZOOM, app.keys.camera.max_zoom()))
            .unwrap_or_else(|| super::camera::STEP.powi(app.keys.camera.cl_default_zoom - 10));
        let level = |key: &str, fallback| v[key].as_u64().map_or(fallback, |n| n.min(100) as u8);
        app.levels.master = level("snd_volume", app.levels.master);
        app.levels.game = level("snd_game_volume", app.levels.game);
        app.levels.ambient = level("snd_ambient_volume", app.levels.ambient);
        app.levels.music = level("snd_background_music_volume", app.levels.music);
        app.levels.chat = level("snd_chat_volume", app.levels.chat);
        if v["snd_enable_music"].is_null()
            && !v["snd_background_music_volume"].is_null()
            && app.levels.music > 0
        {
            app.options.snd_enable_music = 1;
        }
        app.muted |= v["muted"].as_bool().unwrap_or(false);
        if let Some(name) = v["steam_name"]
            .as_str()
            .filter(|s| !s.trim().is_empty() && s.len() <= 15 && !s.chars().any(char::is_control))
        {
            app.config.steam_name = name.into();
        }
        for (key, flag, value) in [
            ("name", "--name", &mut app.config.name),
            ("dummy_name", "--dummy-name", &mut app.config.dummy_name),
        ] {
            if !env::args().any(|a| a == flag)
                && let Some(name) = v[key].as_str().filter(|s| {
                    (s.is_empty() || !s.trim().is_empty())
                        && s.len() <= 15
                        && !s.chars().any(char::is_control)
                })
            {
                *value = name.to_string();
            }
        }
        for (key, flag, value) in [
            ("skin", "--skin", &mut app.config.skin),
            ("dummy_skin", "--dummy-skin", &mut app.config.dummy_skin),
        ] {
            if !env::args().any(|a| a == flag)
                && let Some(skin) = v[key].as_str().filter(|s| super::skin::online::valid(s))
            {
                *value = skin.to_string();
            }
        }
    }

    fn collect(app: &App, v: &mut Value) {
        app.hud.save(v);
        app.options.save(v);
        v["logfile"] = app.console.logfile().into();
        #[cfg(target_os = "linux")]
        {
            v["cl_input_fifo"] = app.console.input_fifo().into();
        }
        v.as_object_mut().unwrap().remove("ddnet_news");
        v["rivive_news_revision"] = json!(super::ui::news::revision());
        v["cl_map_download_url"] = json!(app.config.map_download.base());
        app.packs.save(v);
        v["cl_menu_map"] = json!(app.menu_theme.name);
        v["fullscreen"] = json!(app.options.gfx_fullscreen != 0);
        v["cl_background_entities"] = json!(app.entity_background.name);
        v["gfx_gpu_name"] = json!(app.display.gpu_name);
        v["gfx_3d_texture_analysis_renderer"] = json!(app.display.analysis[0]);
        v["gfx_3d_texture_analysis_version"] = json!(app.display.analysis[1]);
        v["gfx_backend"] = json!(app.display.backend.name);
        v["window_size"] = json!(app.display.preferred);
        app.browser.filters.save(v);
        app.browser.groups.save(v);
        app.browser.save_pages(v);
        app.browser.save_order(v);
        app.demo_options.save(v);
        v["br_indicate_finished"] = json!(u8::from(app.browser.ranks.enabled));
        let join = &app.config.join;
        v["player_default_eyes"] = json!(join.eyes[0]);
        v["dummy_default_eyes"] = json!(join.eyes[1]);
        v["cl_eye_duration"] = json!(join.eye_duration);
        v["cl_eye_wheel"] = json!(join.eye_wheel);
        v["cl_run_on_join"] = json!(join.run_on_join);
        app.skin_settings.save(v);
        for (key, flag, skin) in [
            ("player7", "--skin7", &app.config.skin7),
            ("dummy7", "--dummy-skin7", &app.config.dummy_skin7),
        ] {
            if !env::args().any(|arg| arg == flag) {
                v[key] = skin.as_ref().map_or(Value::Null, rivive::Skin7::json);
            }
        }
        v["cl_skin_filter_string"] = json!(app.skin_filter);
        app.keys.chat.save(v);
        app.video.save(v);
        app.reports.save(v);
        app.keys.camera.save(v);
        v["inp_controller_guid"] = json!(app.keys.controller_guid);
        v["dummy_clan"] = json!(app.config.dummy_clan);
        for name in ["cl_port", "cl_dummy_port", "cl_contact_port"] {
            if name != "cl_port" || !env::args().any(|arg| arg == "--port") {
                v[name] = json!(app.socket_setting(name).port());
            }
        }
        v["dummy_country"] = json!(app.config.dummy_country);
        v["cl_dummy_resetonswitch"] = json!(app.dummy_settings.reset);
        v["cl_dummy_restore_weapon"] = json!(app.dummy_settings.restore);
        v["binds"] = app.keys.bindings.save();
        app.browser.favorites.save(v);
        v["friends"] = super::contacts::encoded(&app.browser.friends);
        v["foes"] = super::contacts::encoded(&app.config.foes);
        v["cl_friends_ignore_clan"] = json!(app.browser.friends.ignore_clan);
        for (prefix, colors) in [
            ("player", app.config.colors),
            ("dummy", app.config.dummy_colors),
        ] {
            v[format!("{prefix}_use_custom_color")] = json!(colors.enabled);
            v[format!("{prefix}_color_body")] = json!(colors.body);
            v[format!("{prefix}_color_feet")] = json!(colors.feet);
        }
        if !env::args().any(|a| a == "--clan") {
            v["clan"] = json!(app.config.clan);
        }
        if !env::args().any(|a| a == "--country") {
            v["country"] = json!(app.config.country);
        }
        v["snd_volume"] = json!(app.levels.master);
        v["snd_game_volume"] = json!(app.levels.game);
        v["snd_ambient_volume"] = json!(app.levels.ambient);
        v["snd_background_music_volume"] = json!(app.levels.music);
        v["snd_chat_volume"] = json!(app.levels.chat);
        v["ru"] = json!(app.locale.is_russian());
        v["cl_languagefile"] = json!(app.locale.entry().path);
        v["conn_timeout"] = json!(app.config.connection.field("conn_timeout").unwrap().0);
        v["cl_reconnect_timeout"] = json!(app.reconnect_timeout);
        v["cl_reconnect_full"] = json!(app.reconnect_full);
        v["favorite_skins"] = json!(app.favorite_skins);
        v["cl_race_ghost"] = json!(app.config.ghosts);
        v["cl_race_show_ghost"] = json!(app.show_ghost);
        v["cl_race_save_ghost"] = json!(app.save_ghost);
        v["cl_race_ghost_alpha"] = json!(app.ghost_alpha);
        v["cl_auto_race_record"] = json!(app.config.race_demo_dir.is_some());
        v["cl_race_record_server_control"] = json!(app.config.race_server_control);
        v["cl_demo_name"] = json!(app.config.demo_name);
        v["cl_auto_demo_record"] = json!(app.config.auto_demo_dir.is_some());
        v["cl_auto_demo_max"] = json!(app.config.auto_demo_max);
        v["cl_auto_demo_on_connect"] = json!(app.config.auto_demo_on_connect);
        v["cl_replays"] = json!(app.config.replays);
        v["cl_replay_length"] = json!(app.config.replay_length);
        for &name in rivive::PredictionOptions::NAMES {
            v[name] = json!(app.config.prediction_options.get(name));
        }
        v["cl_antiping_weapons"] = json!(app.config.predict_weapons);
        v["cl_antiping_preinput"] = json!(app.config.preinput);
        v["sensitivity"] = json!((app.keys.sensitivity as f64 * 100.).round() / 100.);
        v["zoom"] = json!(app.zoom);
        v.as_object_mut().unwrap().remove("entities");
        if !env::args().any(|a| a == "--mute") {
            v["muted"] = json!(app.muted);
        }
        v["steam_name"] = json!(app.config.steam_name);
        if !env::args().any(|a| a == "--name") {
            v["name"] = json!(app.config.name);
        }
        if !env::args().any(|a| a == "--skin") {
            v["skin"] = json!(app.config.skin);
        }
        if !env::args().any(|a| a == "--dummy-name") {
            v["dummy_name"] = json!(app.config.dummy_name);
        }
        if !env::args().any(|a| a == "--dummy-skin") {
            v["dummy_skin"] = json!(app.config.dummy_skin);
        }
    }
    pub(super) fn panel(app: &App) -> Value {
        let mut v = json!({});
        Self::collect(app, &mut v);
        v["cl_port"] = json!(app.config.bind.port());
        v["conn_resend_requests_per_second"] = json!(
            app.config
                .connection
                .field("conn_resend_requests_per_second")
                .unwrap()
                .0
        );
        v["zoom"] = json!(super::camera::level(app.zoom).round() as i32);
        v["snd_enable"] = json!(!app.muted);
        v["inp_mousesens"] = json!((app.keys.sensitivity * 100.).round() as i32);

        v
    }
    pub fn display(app: &App, name: &str) -> Result<String> {
        let mut current = json!({});
        Self::collect(app, &mut current);
        let value = match name {
            "cl_port" => json!(app.config.bind.port()),
            "conn_resend_requests_per_second" => {
                json!(app.config.connection.field(name).unwrap().0)
            }
            "snd_enable" => json!(!app.muted),
            "inp_mousesens" => json!((app.keys.sensitivity * 100.).round() as i32),
            "player_name" => json!(app.config.name),
            "player_skin" => json!(app.config.skin),
            "player_clan" => json!(app.config.clan),
            "player_country" => json!(app.config.country),
            _ => current[name].take(),
        };
        let text = match value {
            Value::String(s) => s,
            Value::Bool(v) => u8::from(v).to_string(),
            Value::Number(v) => v.to_string(),
            _ => anyhow::bail!("unknown setting {name}"),
        };
        Ok(format!("{name}  {text}"))
    }
    pub fn save(self, app: &App) -> Result<()> {
        let Some(path) = path() else { return Ok(()) };
        self.save_to(app, &path)
    }

    fn save_to(self, app: &App, path: &Path) -> Result<()> {
        if app.options.cl_save_settings == 0 {
            return Ok(());
        }
        self.snapshot(app)?.write_to(path)
    }

    fn snapshot(mut self, app: &App) -> Result<Self> {
        ensure!(
            self.0.is_object(),
            "Cannot overwrite unreadable settings.json"
        );
        let v = &mut self.0;
        Self::collect(app, v);
        v["cl_timeout_seed"] = json!(app.config.timeout_seed);
        if let Some(obj) = v.as_object_mut() {
            obj.remove("cl_save_settings");
            obj.remove("dbg_gfx");
            obj.remove("dbg_http");
            obj.remove("dbg_websockets");
            obj.remove("http_allow_insecure");
            if app.config.map_download.base().starts_with("http://") {
                obj.remove("cl_map_download_url");
            }
            for key in [
                "debug",
                "dbg_render_group_clips",
                "dbg_render_tile_clips",
                "dbg_render_quad_clips",
                "dbg_render_cluster_clips",
            ] {
                obj.remove(key);
            }
            obj.remove("password");
            obj.remove("ui_server_address");
        }
        // The community directory needs insertion order, but profile keys
        // should stay sorted across saves, including user-defined bindings.
        v.sort_all_objects();
        Ok(self)
    }

    fn write_to(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(&self.0)?;
        ensure!(
            bytes.len() as u64 <= PROFILE_LIMIT,
            "settings.json too large"
        );
        fs::create_dir_all(path.parent().unwrap())?;
        let temp = path.with_extension(uuid::Uuid::new_v4().to_string());
        let mut options = fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        use std::io::Write;
        if let Err(e) = file.write_all(&bytes).and_then(|_| fs::rename(&temp, path)) {
            let _ = fs::remove_file(temp);
            return Err(e.into());
        }
        Ok(())
    }

    pub(super) fn reimport(app: &App) -> Result<std::thread::JoinHandle<Result<Self>>> {
        let tr = super::language(app.locale);
        let source = super::ddnet::directory().ok_or_else(|| {
            anyhow::anyhow!(tr(
                "DDNet profile folder not found.",
                "Папка профиля DDNet не найдена."
            ))
        })?;
        let data =
            rivive::storage::data_dir().ok_or_else(|| anyhow::anyhow!("Missing data directory"))?;
        let file = path().ok_or_else(|| anyhow::anyhow!("Missing config directory"))?;
        let current = Self::load_from(&file).snapshot(app)?;
        Ok(std::thread::Builder::new()
            .name("ddnet-import".into())
            .spawn(move || current.prepare_import(&source, &data, file.parent().unwrap()))?)
    }

    fn prepare_import(mut self, source: &Path, data: &Path, config: &Path) -> Result<Self> {
        let (mut imported, complete) = super::ddnet::replacement(source, &self.0)?;
        let backup = super::ddnet::replace_files(source, data, config)?;
        self.write_to(&backup.join("current.json"))?;
        eprintln!("Rivive profile backup: {}", backup.display());
        if complete {
            // A full DDNet save omits all unchanged settings. Resolve those
            // against a fresh client, never against the previous player's values.
            let mut fresh = App::new(
                super::vec2(1024., 720.),
                super::Config {
                    cache: None,
                    ..Default::default()
                },
                None,
                false,
            );
            let mut prefs = Self(imported);
            prefs.apply(&mut fresh);
            Self::collect(&fresh, &mut prefs.0);
            imported = prefs.0;
            for key in [
                "cl_input_fifo",
                "cl_discord_presence",
                "cl_discord_show_name",
            ] {
                imported.as_object_mut().unwrap().remove(key);
            }
        } else if imported.get("cl_default_zoom").is_some() {
            self.0.as_object_mut().unwrap().remove("zoom");
        }
        let values = self.0.as_object_mut().unwrap();
        values.append(imported.as_object_mut().unwrap());
        for key in [
            "ui_server_address",
            "password",
            "cl_save_settings",
            "http_allow_insecure",
            "debug",
        ] {
            values.remove(key);
        }
        values.retain(|k, _| !k.starts_with("dbg_"));
        self.0.sort_all_objects();
        Ok(self)
    }

    pub(super) fn install(self, app: &mut App) -> Result<Self> {
        let path = path().ok_or_else(|| anyhow::anyhow!("Missing config directory"))?;
        self.write_to(&path)?;
        // These startup options normally overlay an empty client.
        app.keys.bindings = Default::default();
        app.config.auto_demo_dir = None;
        app.config.race_demo_dir = None;
        app.muted = env::args().any(|a| a == "--mute");
        self.apply(app);
        app.reload_skins = true;
        if let Err(e) = app.load_touch(false) {
            app.console.error(format!("touch_controls.json · {e:#}"));
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::*;
    #[test]
    fn ddnet_profile_does_not_replace_an_unreadable_local_profile() -> Result<()> {
        let root = env::temp_dir().join(format!("rivive-broken-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root)?;
        let file = root.join("settings.json");
        assert_eq!(Preferences::load_from(&file).0, json!({}));
        for content in [r#"{"name":"Local","#, "[]"] {
            fs::write(&file, content)?;
            let prefs = Preferences::load_from(&file);
            assert!(prefs.0.is_null());
            let mut app = App::new(vec2(1024., 720.), Config::default(), None, true);
            prefs.apply(&mut app);
            assert!(prefs.save_to(&app, &file).is_err());
            assert_eq!(fs::read_to_string(&file)?, content);
        }
        fs::write(&file, r#"{"name":"Local"}"#)?;
        assert_eq!(Preferences::load_from(&file).0["name"], "Local");
        fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn ddnet_profile_uses_typed_preferences_without_dispatching_scripts() -> Result<()> {
        let root = env::temp_dir().join(format!("rivive-prefs-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root)?;
        fs::write(
            root.join("settings_ddnet.cfg"),
            concat!(
                "\u{feff}",
                r#"player_name "A \"B\""
player_clan "Red #1"
player_skin "bluekitty"
player_country 643
dummy_name "Two"
dummy_clan "C"
dummy_country 12
dummy_skin "pinky"
player_use_custom_color 1
player_color_body 13579
player7_skin_body "bear"
player7_color_marking 4278190335
player7_color_body 1234567
player7_skin "fox"
dummy7_use_custom_color_feet 0
cl_languagefile "languages/russian.txt"
cl_dummy_resetonswitch 2
cl_dummy_restore_weapon 0
cl_antiping 1
cl_antiping_players 2
cl_antiping_weapons 0
cl_default_zoom 12
cl_showhud 0
cl_timeout_seed "copied-seed"
gfx_backend "OpenGL"
gfx_gpu_name "Test Device"
gfx_screen_width 1600
gfx_screen_height 900
gfx_fullscreen 0
snd_enable 0
snd_chat_volume 14
ui_color 0xfe11aa77
br_filter_string "Race;DM"
br_demo_sort 3
add_friend "Alice" "One"
add_friend "" "Club"
add_foe "Eve" ""
add_favorite_skin "bluekitty"
begin_favorite_group
add_favorite "127.0.0.1:8303" allow_ping
add_favorite tw-0.7+udp://127.0.0.1:8304
end_favorite_group
add_favorite_community "ddnet"
add_excluded_country "ddnet" "643"
add_excluded_type "ddnet" "Brutal"
unbindall
bind a "+left"
bind w "+toggle cl_dummy_hammer 1 0"
bind ctrl+j "say \"test; #1\""
bind t "+show_chat; chat all"
bind x "+jump"
bind y "exec other.cfg"
exec other.cfg
password "discard"
cl_input_fifo "untrusted"
cl_discord_presence 1
cl_discord_show_name 1
http_allow_insecure 1
cl_save_settings 0
quit
"#
            ),
        )?;
        fs::write(root.join("other.cfg"), "player_name \"Wrong\"")?;
        fs::write(
            root.join("autoexec_client.cfg"),
            "inp_mousesens 347; unbind x # comment\nsnd_chat_volume 18\n",
        )?;
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, false);
        let mut fields = json!({});
        Preferences::collect(&a, &mut fields);
        let mut profile = json!({});
        ddnet::import_settings(&root, &fields, &mut profile)?;
        fs::remove_dir_all(&root)?;
        for key in [
            "password",
            "http_allow_insecure",
            "cl_input_fifo",
            "cl_discord_presence",
            "cl_discord_show_name",
            "cl_save_settings",
            "exec",
            "quit",
        ] {
            assert!(profile.get(key).is_none(), "{key}");
        }
        let prefs = Preferences(profile);
        assert_eq!(prefs.backend().name, "OpenGL");
        assert_eq!(prefs.gpu_name(), "Test Device");
        prefs.apply(&mut a);
        assert!(a.locale.is_russian());
        assert_eq!(a.config.timeout_seed, "copied-seed");
        assert_eq!(a.config.name, "A \"B\"");
        assert_eq!(a.config.clan, "Red #1");
        assert_eq!(a.config.skin, "bluekitty");
        assert_eq!(a.config.country, 643);
        assert!(a.config.colors.enabled);
        assert_eq!(a.config.colors.body, 13579);
        assert_eq!(a.config.skin7.as_ref().unwrap().parts[0], "bear");
        assert_eq!(a.config.skin7.as_ref().unwrap().colors[0], 1234567);
        assert_eq!(
            a.config.skin7.as_ref().unwrap().colors[1] as u32,
            4278190335
        );
        assert!(!a.config.dummy_skin7.as_ref().unwrap().custom[4]);
        assert_eq!(a.config.dummy_name, "Two");
        assert!(a.browser.friends.contains("Alice", "One"));
        assert!(a.browser.friends.contains("Bob", "Club"));
        assert!(a.config.foes.contains("Eve", ""));
        assert!(a.favorite_skins.contains("bluekitty"));
        assert!(a.browser.favorites.contains(&"127.0.0.1:8304".parse()?));
        assert_eq!(a.keys.sensitivity, 3.47);
        assert!(a.muted && !a.config.predict_weapons);
        let mut saved = json!({});
        Preferences::collect(&a, &mut saved);
        assert_eq!(saved["binds"]["w"], "+toggle cl_dummy_hammer 1 0");
        assert_eq!(saved["binds"]["ctrl+j"], r#"say "test; #1""#);
        for key in ["d", "x", "y", "space"] {
            assert_eq!(saved["binds"][key], "", "{key}");
        }
        assert_eq!(saved["snd_chat_volume"], 18);
        assert_eq!(saved["br_filter_string"], "Race;DM");
        assert_eq!(saved["favorites"][0]["allow_ping"], true);
        assert_eq!(
            saved["favorites"][0]["addresses"].as_array().unwrap().len(),
            2
        );
        assert_eq!(
            saved["browser_groups"]["countries"]["ddnet"],
            json!(["643"])
        );
        assert_eq!(saved["browser_groups"]["types"]["ddnet"], json!(["Brutal"]));
        assert_eq!(saved["ui_color"], 0xfe11aa77u32);
        for key in [
            "cl_antiping",
            "cl_antiping_players",
            "cl_default_zoom",
            "cl_showhud",
            "cl_dummy_resetonswitch",
            "cl_dummy_restore_weapon",
            "dummy_clan",
            "dummy_country",
            "dummy_skin",
            "gfx_screen_width",
            "gfx_screen_height",
            "br_demo_sort",
            "player7",
            "dummy7",
            "cl_auto_demo_record",
            "cl_auto_race_record",
        ] {
            assert_eq!(saved[key], prefs.0[key], "{key}");
        }
        Ok(())
    }

    #[test]
    fn language_profile_and_console() -> Result<()> {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, true);
        Preferences(json!({"ru": true})).apply(&mut a);
        assert!(a.locale.is_russian());
        a.command("cl_languagefile uk")?;
        assert!(a.command("cl_languagefile unknown").is_err());
        let mut profile = json!({});
        Preferences::collect(&a, &mut profile);
        assert_eq!(profile["cl_languagefile"], "languages/ukrainian.txt");
        a.command("cl_languagefile \"\"")?;
        assert!(a.locale.is_english());
        Preferences(profile).apply(&mut a);
        assert_eq!(a.locale, Locale::parse("uk").unwrap());
        a.command("reset cl_languagefile")?;
        assert!(a.locale.is_english());
        Ok(())
    }

    #[test]
    fn empty_name_uses_cached_steam_profile_without_overwriting_it() -> Result<()> {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, true);
        a.command("steam_name Тест")?;
        assert_eq!(a.config.player_name(), "Rust tee");
        a.command("player_name \"\"")?;
        assert_eq!(a.config.player_name(), "Тест");
        let mut profile = json!({});
        Preferences::collect(&a, &mut profile);
        let mut b = App::new(vec2(1280., 800.), Config::default(), None, true);
        Preferences(profile).apply(&mut b);
        assert!(b.config.name.is_empty());
        assert_eq!(b.config.player_name(), "Тест");
        b.command("reset steam_name")?;
        assert_eq!(b.config.player_name(), "nameless tee");
        Ok(())
    }

    #[test]
    fn legacy_prediction_upgrade_is_applied_once() -> Result<()> {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, true);
        let mut profile = json!({"cl_config_version":0,"cl_antiping":0,"cl_antiping_players":0,
            "cl_antiping_grenade":0,"cl_antiping_weapons":false,"ru":true});
        Preferences(profile.clone()).apply(&mut a);
        assert_eq!(a.options.cl_config_version, 1);
        assert_eq!(a.options.cl_show_welcome, 0);
        assert_eq!(
            a.config.prediction_options.get("cl_antiping_players"),
            Some(1)
        );
        assert_eq!(
            a.config.prediction_options.get("cl_antiping_grenade"),
            Some(1)
        );
        assert!(a.config.predict_weapons);
        a.command("cl_antiping_players 0")?;
        a.command("cl_antiping_weapons 0")?;
        Preferences::collect(&a, &mut profile);
        Preferences(profile).apply(&mut a);
        assert_eq!(
            a.config.prediction_options.get("cl_antiping_players"),
            Some(0)
        );
        assert!(!a.config.predict_weapons);
        Ok(())
    }
    #[test]
    fn rivive_news_tracks_the_bundled_edition_instead_of_community_updates() {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, true);
        let mut profile = json!({"ddnet_news":"Old feed","ui_unread_news":0});
        Preferences(profile.clone()).apply(&mut a);
        assert_eq!(a.options.ui_unread_news, 1);
        a.options.ui_unread_news = 0;
        Preferences::collect(&a, &mut profile);
        assert!(profile.get("ddnet_news").is_none());
        Preferences(profile.clone()).apply(&mut a);
        assert_eq!(a.options.ui_unread_news, 0);
        profile["rivive_news_revision"] = json!(0);
        Preferences(profile).apply(&mut a);
        assert_eq!(a.options.ui_unread_news, 1);
    }
    #[test]
    fn wide_zoom_survives_restart_with_its_limit() -> Result<()> {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, true);
        a.command("cl_limit_max_zoom_level 0")?;
        a.command("zoom -40")?;
        let far = a.zoom;
        assert!(far > 1000.);
        let mut v = json!({});
        Preferences::collect(&a, &mut v);
        a.command("reset cl_limit_max_zoom_level")?;
        assert_eq!(a.zoom_target(), 240.);
        a.command("zoom")?;
        assert_eq!(a.zoom_target(), 1.);
        Preferences(v).apply(&mut a);
        assert_eq!(a.zoom_target(), far);
        Ok(())
    }
    #[test]
    fn timeout_seed_is_private_and_reset_rotates_it() -> Result<()> {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, false);
        Preferences(json!({"cl_timeout_seed":"saved"})).apply(&mut a);
        assert_eq!(a.config.timeout_seed, "saved");
        a.command("cl_timeout_seed local-test")?;
        assert!(
            a.command(&format!("cl_timeout_seed {}", "x".repeat(64)))
                .is_err()
        );
        assert_eq!(a.config.timeout_seed, "local-test");
        assert!(Preferences::panel(&a).get("cl_timeout_seed").is_none());
        a.command("reset cl_timeout_seed")?;
        assert_ne!(a.config.timeout_seed, "local-test");
        assert!(!a.config.timeout_seed.is_empty());
        Ok(())
    }
    #[test]
    fn backend_settings_roundtrip() -> Result<()> {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, true);
        for line in [
            "gfx_gl_major 4",
            "gfx_gl_minor 6",
            "gfx_gl_patch 1",
            "gfx_gl_texture_lod_bias -15000",
            "gfx_3d_texture_analysis_ran 1",
            "gfx_3d_texture_analysis_renderer \"Test GPU\"",
            "gfx_3d_texture_analysis_version 4.6.1",
            "gfx_driver_is_blocked 1",
            "gfx_asyncrender_old 0",
            "gfx_quad_as_triangle 1",
            "gfx_render_thread_count 0",
            "inp_ime_native_ui 1",
            "dbg_websockets 1",
        ] {
            a.command(line)?;
        }
        assert!(a.command("gfx_gl_major 0").is_err());
        assert!(a.command("gfx_gl_texture_lod_bias -15001").is_err());
        assert!(a.command("gfx_gl_texture_lod_bias 15001").is_err());
        assert!(
            a.command(&format!(
                "gfx_3d_texture_analysis_version {}",
                "x".repeat(128)
            ))
            .is_err()
        );
        let mut profile = json!({});
        Preferences::collect(&a, &mut profile);
        let mut b = App::new(vec2(1280., 800.), Config::default(), None, true);
        Preferences(profile).apply(&mut b);
        assert_eq!(b.display.analysis, ["Test GPU", "4.6.1"]);
        assert_eq!(b.options.gfx_gl_texture_lod_bias, -15000);
        assert_eq!(b.options.gfx_render_thread_count, 0);
        assert_eq!(b.options.inp_ime_native_ui, 1);
        assert_eq!(b.options.dbg_websockets, 0);
        b.command("reset gfx_3d_texture_analysis_renderer")?;
        assert!(b.display.analysis[0].is_empty());
        Ok(())
    }
    #[test]
    fn renderer_choice_survives_restart_and_reset() -> Result<()> {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, true);
        for backend in vulkan::Backend::ALL {
            a.command(&format!("gfx_backend \"{}\"", backend.name))?;
            assert_eq!(a.display.backend, *backend);
            assert!(a.command("gfx_backend missing").is_err());
            let mut value = json!({});
            Preferences::collect(&a, &mut value);
            a.command("reset gfx_backend")?;
            assert_eq!(a.display.backend, vulkan::Backend::default());
            Preferences(value).apply(&mut a);
            assert_eq!(a.display.backend, *backend);
        }
        assert_eq!(
            Preferences(json!({"gfx_backend":"unknown"})).backend(),
            vulkan::Backend::default()
        );
        Ok(())
    }
    #[test]
    fn menu_color_and_vote_policy_survive_restart_and_reset() -> Result<()> {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, true);
        a.command("ui_color 0x8000ff80")?;
        a.command("ui_close_window_after_changing_setting 0")?;
        let mut v = json!({});
        Preferences::collect(&a, &mut v);
        a.command("reset ui_color")?;
        a.command("reset ui_close_window_after_changing_setting")?;
        assert_eq!(a.hud.packed_colors[5], 0xe4a046af);
        assert_eq!(a.options.ui_close_window_after_changing_setting, 1);
        Preferences(v).apply(&mut a);
        assert_eq!(a.options.ui_close_window_after_changing_setting, 0);
        assert_eq!(a.hud.packed_colors[5], 0x8000ff80);
        assert_eq!(a.hud.backdrop_color().0, settings::color(0xff80).0);
        assert_eq!(a.hud.backdrop_color().0[3], 1.);
        assert_eq!(a.hud.menu_color(true).0[3], 128. / 255.);
        assert_eq!(a.hud.menu_color(false).0[3], 128. / 255. * 0.8);
        Ok(())
    }
    #[test]
    fn mirror_configuration_survives_restart_and_reset() -> Result<()> {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, true);
        a.command("cl_map_download_url https://example.org/maps/")?;
        a.command("cl_map_download_connect_timeout_ms 75")?;
        a.command("toggle cl_map_download_low_speed_limit 1234 4000")?;
        a.command("cl_map_download_low_speed_time 0")?;
        assert!(a.command("cl_map_download_url file:///tmp").is_err());
        assert!(a.command("cl_map_download_low_speed_limit 100001").is_err());
        let cfg = a.config.map_download.clone();
        assert_eq!(cfg.base(), "https://example.org/maps");
        assert_eq!(
            (cfg.connect_ms, cfg.low_speed_limit, cfg.low_speed_time),
            (75, 1234, 0)
        );
        let mut v = json!({});
        Preferences::collect(&a, &mut v);
        for name in [
            "url",
            "connect_timeout_ms",
            "low_speed_limit",
            "low_speed_time",
        ] {
            a.command(&format!("reset cl_map_download_{name}"))?;
        }
        assert_eq!(
            a.config.map_download,
            rivive::MapDownloadSettings::default()
        );
        Preferences(v).apply(&mut a);
        assert_eq!(a.config.map_download, cfg);
        Ok(())
    }
    #[test]
    fn only_timeout_survives_restart() -> Result<()> {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, false);
        a.command("conn_timeout 45")?;
        a.command("conn_resend_requests_per_second 7")?;
        let configured = a.config.connection;
        for cmd in [
            "conn_timeout 4",
            "conn_timeout 1001",
            "conn_resend_requests_per_second -1",
            "conn_resend_requests_per_second 1001",
        ] {
            assert!(a.command(cmd).is_err());
            assert_eq!(a.config.connection, configured);
        }
        let mut v = json!({});
        Preferences::collect(&a, &mut v);
        assert_eq!(v["conn_timeout"], 45);
        assert!(v.get("conn_resend_requests_per_second").is_none());
        a.command("reset conn_timeout")?;
        a.command("reset conn_resend_requests_per_second")?;
        assert_eq!(a.config.connection, rivive::ConnectionSettings::default());
        Preferences(v).apply(&mut a);
        assert_eq!(Preferences::panel(&a)["conn_timeout"], 45);
        assert_eq!(
            Preferences::panel(&a)["conn_resend_requests_per_second"],
            10
        );
        Ok(())
    }
    #[test]
    fn mouse_sensitivity_above_slider_survives_profile_and_reset() -> Result<()> {
        let mut a = App::new(vec2(1280., 800.), Config::default(), None, false);
        assert_eq!(a.keys.sensitivity, 2.);
        for n in [1, 4, 499, 500, 501, 678, 65536, 99999, 100000] {
            a.command(&format!("inp_mousesens {n}"))?;
            let mut v = json!({});
            Preferences::collect(&a, &mut v);
            a.command("reset inp_mousesens")?;
            assert_eq!(a.keys.sensitivity, 2.);
            Preferences(v).apply(&mut a);
            assert_eq!(Preferences::panel(&a)["inp_mousesens"], n);
        }
        a.command("toggle inp_mousesens 100000 3")?;
        assert_eq!(a.keys.sensitivity, 0.03);
        a.command("toggle inp_mousesens 100000 3")?;
        assert_eq!(a.keys.sensitivity, 1000.);
        Ok(())
    }
}
