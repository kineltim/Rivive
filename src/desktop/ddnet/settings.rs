//! Read declarations as data. Never pass an imported line to the command
//! dispatcher, even when it came from autoexec_client.cfg.
use super::{Result, ordinary};
use crate::desktop::{binds, browser, console, contacts, skin};
use rivive::{Contacts, Skin7};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, io, path::Path};

const SETTINGS: &[&str] = &["settings_ddnet.cfg", "settings.cfg"];
const AUTOEXEC: &[&str] = &["autoexec_client.cfg", "autoexec.cfg"];

pub(in crate::desktop) fn login(root: &Path, key: binds::Chord) -> Option<String> {
    let files = [read(root, SETTINGS).ok()?, read(root, AUTOEXEC).ok()?];
    binds::login_from_files(key, files.iter().flatten())
}

pub(in crate::desktop) fn missing_bindings(
    root: &Path,
    local: &mut binds::Bindings,
) -> Result<binds::BindSync> {
    // Start with no defaults, even for a hand-written partial layout.
    // Apply unbind/autoexec only to the source before filling free slots.
    let mut import = Import::default();
    import.bindings.clear();
    for names in [SETTINGS, AUTOEXEC] {
        if let Some(text) = read(root, names)? {
            import.parse(&text, None);
        }
    }
    anyhow::ensure!(import.layout, "No DDNet bindings");
    let mut report = local.add_missing(import.bindings);
    report.invalid = import.skipped;
    Ok(report)
}

fn read(root: &Path, names: &[&str]) -> Result<Option<String>> {
    for name in names {
        let path = root.join(name);
        match path.symlink_metadata() {
            Ok(meta) if ordinary(&meta) && meta.is_file() => {
                return Ok(Some(binds::read_settings(fs::File::open(path)?)?));
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(None)
}

pub(in crate::desktop) fn import_settings(
    root: &Path,
    fields: &Value,
    profile: &mut Value,
) -> Result<()> {
    if profile["ddnet_settings_imported"] == true {
        return Ok(());
    }
    if let Some(import) = parse_files(root, fields, false)? {
        import.merge(profile);
        profile["ddnet_settings_imported"] = true.into();
    }
    Ok(())
}

pub(in crate::desktop) fn replacement(root: &Path, fields: &Value) -> Result<(Value, bool)> {
    let import = parse_files(root, fields, true)?
        .ok_or_else(|| anyhow::anyhow!("No DDNet settings file"))?;
    let complete = import.complete;
    let lists = import.lists;
    let mut profile = json!({});
    import.merge(&mut profile);
    if !complete && !lists {
        for key in [
            "friends",
            "foes",
            "favorites",
            "favorite_skins",
            "browser_groups",
        ] {
            profile.as_object_mut().unwrap().remove(key);
        }
    }
    profile["ddnet_settings_imported"] = true.into();
    Ok((profile, complete))
}

fn parse_files(root: &Path, fields: &Value, manual: bool) -> Result<Option<Import>> {
    let saved = read(root, SETTINGS)?;
    let auto = match read(root, AUTOEXEC) {
        Err(e) if saved.is_some() && !manual => {
            // A broken optional script must not discard the saved layout.
            eprintln!("DDNet autoexec: {e:#}");
            None
        }
        result => result?,
    };
    if saved.is_none() && auto.is_none() {
        return Ok(None);
    }
    let mut import = Import::default();
    if let Some(text) = saved {
        // ConfigSaveCallback always writes unbindall, even for an empty
        // layout. DDNet omits settings equal to its own defaults.
        if text
            .trim_start_matches('\u{feff}')
            .lines()
            .any(|s| s.trim().eq_ignore_ascii_case("unbindall"))
        {
            import.complete = true;
            // Rivive derives the 0.7 appearance from 0.6 when no profile is
            // present. DDNet saves six independent parts for each tee.
            import.skins = [Some(default_skin()), Some(default_skin())];
            // A missing br_indicate_finished must not opt a player into
            // sending their name to the rank service.
            import.values = json!({
                "cl_antiping":0, "cl_predict_events":0, "cl_sub_tick_aiming":0,
                "gfx_fullscreen":i32::from(!cfg!(target_os = "macos")),
                "gfx_borderless":i32::from(cfg!(target_os = "macos")),
                "cl_auto_demo_record":true, "cl_auto_race_record":true,
                "cl_video_recorder_fps":60, "cl_video_preset":5,
                "cl_languagefile":"", "snd_enable_music":0,
                "name":"", "dummy_name":"", "dummy_skin":"default",
                "dummy_clan":"", "dummy_country":-1
            });
        }
        import.parse(&text, Some(fields));
    }
    if let Some(text) = auto {
        import.parse(&text, Some(fields));
    }
    if manual
        && !import.layout
        && import.values.is_null()
        && !import.lists
        && import.skins.iter().all(Option::is_none)
    {
        anyhow::bail!("No supported settings in DDNet profile");
    }
    Ok(Some(import))
}

#[derive(Default)]
struct Import {
    skipped: usize,
    complete: bool,
    lists: bool,
    values: Value,
    bindings: binds::Bindings,
    layout: bool,
    browser: browser::Browser,
    foes: Contacts,
    favorites: BTreeSet<String>,
    skins: [Option<Skin7>; 2],
}

impl Import {
    fn parse(&mut self, text: &str, fields: Option<&Value>) {
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Ok(parts) = console::statements(line) else {
                continue;
            };
            for part in parts {
                let (cmd, args) = console::split(part);
                let cmd = cmd.to_ascii_lowercase();
                if matches!(cmd.as_str(), "bind" | "unbind" | "unbindall") {
                    if self.bindings.profile_binding(&cmd, args).is_ok() {
                        self.layout = true;
                    } else if cmd == "bind"
                        && !args.eq_ignore_ascii_case("f1 \"toggle_local_console\"")
                    {
                        self.skipped += 1;
                    }
                    continue;
                }
                let Some(fields) = fields else { continue };
                let words = contacts::fields(args);
                let words = words.as_deref().unwrap_or_default();
                match cmd.as_str() {
                    "begin_favorite_group"
                    | "end_favorite_group"
                    | "add_favorite"
                    | "remove_favorite" => {
                        self.lists |= self.browser.favorites.command(&cmd, words).is_ok();
                    }
                    key if key.starts_with("add_") || key.starts_with("remove_") => {
                        self.list_item(key, words);
                    }
                    key => {
                        // DDNet string variables accept the rest of the line,
                        // also without quotes. Contacts above use separate fields.
                        let value = match words {
                            [word] => word,
                            _ if !args.is_empty() && !args.contains('"') => args,
                            _ => continue,
                        };
                        if !value.chars().any(char::is_control) {
                            self.setting(fields, key, value);
                        }
                    }
                }
            }
        }
    }

    // autoexec can undo earlier declarations. Only modify the imported lists;
    // merge() preserves each list already saved in Rivive.
    fn list_item(&mut self, command: &str, words: &[String]) {
        let Some((verb, kind)) = command.split_once('_') else {
            return;
        };
        let Some(name) = words.first() else { return };
        let add = verb == "add";
        match kind {
            "friend" | "foe" => {
                let clan = words.get(1).map_or("", String::as_str);
                let list = if kind == "friend" {
                    &mut self.browser.friends
                } else {
                    &mut self.foes
                };
                list.ignore_clan = self.values["cl_friends_ignore_clan"]
                    .as_bool()
                    .unwrap_or(true);
                if add {
                    self.lists |= list.add(name, clan).is_ok();
                } else {
                    list.remove(name, clan);
                }
            }
            "favorite_skin" if words.len() == 1 && skin::online::valid(name) => {
                if !add {
                    self.favorites.remove(name);
                } else if self.favorites.len() < 256 {
                    self.favorites.insert(name.clone());
                    self.lists = true;
                }
            }
            "favorite_community" | "excluded_community" | "excluded_type" | "excluded_country" => {
                self.lists |= self
                    .browser
                    .groups
                    .change(add, kind, name.clone(), words.get(1).cloned())
                    .is_ok();
            }
            _ => {}
        }
    }

    fn setting(&mut self, fields: &Value, key: &str, raw: &str) {
        if let Some(part) = key
            .strip_prefix("player7_")
            .or_else(|| key.strip_prefix("dummy7_"))
        {
            skin_part(
                &mut self.skins[usize::from(key.starts_with("dummy"))],
                part,
                raw,
            );
            return;
        }
        // The serialized profile provides the type for ordinary settings.
        // The same validation and range checks then run in Preferences::apply.
        let flag = || number(raw).filter(|n| matches!(n, 0 | 1)).map(|n| n == 1);
        let (key, value) = match key {
            "player_name" => ("name", Some(json!(raw))),
            "player_clan" => ("clan", Some(json!(raw))),
            "player_skin" => ("skin", Some(json!(raw))),
            "player_country" => ("country", number(raw).map(Value::from)),
            "dummy_name" | "dummy_skin" | "dummy_clan" | "cl_timeout_seed" => {
                (key, Some(json!(raw)))
            }
            "dummy_country" | "cl_port" => (key, number(raw).map(Value::from)),
            "inp_mousesens" => ("sensitivity", number(raw).map(|n| json!(n as f64 / 100.))),
            "snd_enable" => ("muted", flag().map(|on| json!(!on))),
            "cl_run_on_join" if console::private_command(raw) => return,
            "ui_server_address" => (
                key,
                (raw.len() <= 2048
                    && !raw.contains(['@', '?', '#'])
                    && !crate::desktop::websockets::contains_url(raw))
                .then(|| json!(raw)),
            ),
            "cl_input_fifo"
            | "cl_save_settings"
            | "cl_discord_presence"
            | "cl_discord_show_name"
            | "debug"
            | "http_allow_insecure"
            | "rivive_news_revision"
            | "ru"
            | "fullscreen"
            | "zoom"
            | "muted"
            | "sensitivity"
            | "name"
            | "clan"
            | "skin"
            | "country" => return,
            _ if key.starts_with("dbg_") => return,
            _ => (
                key,
                match &fields[key] {
                    Value::Number(_) => number(raw).map(Value::from),
                    Value::Bool(_) => flag().map(Value::from),
                    Value::String(_) => Some(json!(raw)),
                    _ => None,
                },
            ),
        };
        if let Some(value) = value {
            self.values[key] = value;
        }
    }

    fn merge(mut self, profile: &mut Value) {
        if self.layout {
            self.values["binds"] = self.bindings.save();
            // Respect deliberately unbound keys even in older configs.
            self.values["cl_race_binds_set"] = 3.into();
        }
        for (key, skin) in ["player7", "dummy7"].into_iter().zip(self.skins) {
            if let Some(skin) = skin {
                self.values[key] = skin.json();
            }
        }
        self.values["favorite_skins"] = json!(self.favorites);
        self.values["friends"] = contacts::encoded(&self.browser.friends);
        self.values["foes"] = contacts::encoded(&self.foes);
        self.browser.favorites.save(&mut self.values);
        self.browser.groups.save(&mut self.values);
        // A saved Rivive layout is a diff against Rivive defaults. Even an
        // empty object is a complete layout and must stay intact.
        let existing_layout = profile.get("binds").is_some();
        let existing_prediction = profile.get("cl_antiping").is_some();
        for (key, value) in self.values.as_object_mut().unwrap() {
            let legacy = match key.as_str() {
                "gfx_fullscreen" => profile.get("fullscreen").is_some(),
                "cl_languagefile" => profile.get("ru").is_some(),
                "cl_overlay_entities" => profile.get("entities").is_some(),
                "cl_race_binds_set" => existing_layout,
                "cl_config_version" => existing_prediction,
                _ => false,
            };
            if !legacy && profile.get(key).is_none() {
                profile[key] = value.take();
            }
        }
    }
}

fn number(raw: &str) -> Option<i64> {
    raw.strip_prefix("0x")
        .or_else(|| raw.strip_prefix("0X"))
        .map_or_else(|| raw.parse(), |hex| i64::from_str_radix(hex, 16))
        .ok()
}

fn default_skin() -> Skin7 {
    Skin7 {
        parts: Skin7::DEFAULTS.map(str::to_owned),
        custom: [true; 6],
        colors: Skin7::DEFAULT_COLORS.map(|c| c as i32),
    }
}

fn skin_part(slot: &mut Option<Skin7>, key: &str, raw: &str) {
    if key == "skin" {
        // The name is a menu label in a full profile. It is serialized
        // *after* the custom flags and colours, so must not reset them.
        if slot.is_none()
            && let Ok(preset) = crate::wardrobe::named(raw)
        {
            *slot = Some(preset);
        }
        return;
    }
    let Some((field, part)) = key.rsplit_once('_') else {
        return;
    };
    let Some(i) = Skin7::NAMES.iter().position(|&s| s == part) else {
        return;
    };
    let skin = slot.get_or_insert_with(default_skin);
    match field {
        "skin" if Skin7::valid_part_name(raw) => raw.clone_into(&mut skin.parts[i]),
        "use_custom_color" if matches!(raw, "0" | "1") => skin.custom[i] = raw == "1",
        "color" => {
            if let Some(n) = number(raw)
                && ((0..=0xffffff).contains(&n)
                    || i == 1 && (i32::MIN as i64..=u32::MAX as i64).contains(&n))
            {
                skin.colors[i] = n as i32;
            }
        }
        _ => {}
    }
}
