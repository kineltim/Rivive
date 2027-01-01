use super::*;
use crate::desktop::{App, Config, prefs::Preferences, vec2};
use serde_json::json;
use std::env;

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Result<Self> {
        let path = env::temp_dir().join(format!("rivive-import-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn copy_once_respects_both_destinations_and_never_touches_recordings() -> Result<()> {
    let temp = Scratch::new()?;
    let src = temp.0.join("ddnet");
    let data = temp.0.join("data");
    let cfg = temp.0.join("cfg");
    for path in [
        "assets/game/a/game.png",
        "assets/game/a/other.png",
        "demos/auto/a.demo",
        "demos/notes.txt",
        ".demo",
        "elsewhere/clip.DEMO",
        "elsewhere/report.txt",
        "run.demo",
        "presets/флай.cfg",
        "settings_ddnet.cfg",
        "touch_controls.json",
        "ddnet-saves.txt",
        "downloadedmaps/Tutorial_1.map",
        "screenshots/test.png",
        "settings.json",
    ] {
        let file = src.join(path);
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(file, path)?;
    }
    fs::create_dir_all(data.join("assets/game/a"))?;
    fs::write(data.join("assets/game/a/game.png"), b"keep")?;
    fs::create_dir(&cfg)?;
    fs::write(cfg.join("settings.json"), b"{}")?;
    copy_tree(&src, &data, &cfg)?;
    for file in [
        "settings_ddnet.cfg",
        "presets/флай.cfg",
        "touch_controls.json",
    ] {
        assert_eq!(fs::read_to_string(cfg.join(file))?, file);
    }
    for file in [
        "ddnet-saves.txt",
        "downloadedmaps/Tutorial_1.map",
        "screenshots/test.png",
        "assets/game/a/other.png",
        "elsewhere/report.txt",
    ] {
        assert_eq!(fs::read_to_string(data.join(file))?, file);
    }
    assert_eq!(fs::read(data.join("assets/game/a/game.png"))?, b"keep");
    assert_eq!(
        fs::read(data.join("ddnet-original/assets/game/a/game.png"))?,
        b"assets/game/a/game.png"
    );
    assert_eq!(fs::read(cfg.join("settings.json"))?, b"{}");
    assert_eq!(
        fs::read(data.join("ddnet-original/settings.json"))?,
        b"settings.json"
    );
    for root in [&cfg, &data] {
        for file in ["demos", ".demo", "run.demo", "elsewhere/clip.DEMO"] {
            assert!(!root.join(file).exists());
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            cfg.join("settings_ddnet.cfg")
                .metadata()?
                .permissions()
                .mode()
                & 0o077,
            0
        );
    }
    fs::remove_file(data.join("ddnet-saves.txt"))?;
    fs::write(cfg.join("settings_ddnet.cfg"), "local")?;
    copy_tree(&src, &data, &cfg)?;
    assert!(!data.join("ddnet-saves.txt").exists());
    assert_eq!(fs::read(cfg.join("settings_ddnet.cfg"))?, b"local");
    assert_eq!(
        fs::read(src.join("settings_ddnet.cfg"))?,
        b"settings_ddnet.cfg"
    );
    assert_eq!(
        fs::read(src.join("demos/auto/a.demo"))?,
        b"demos/auto/a.demo"
    );
    Ok(())
}

#[test]
fn confirmed_import_replaces_only_matching_files_and_keeps_each_backup() -> Result<()> {
    let temp = Scratch::new()?;
    let src = temp.0.join("DDNet");
    let dest = temp.0.join("rivive");
    for root in [&src, &dest] {
        fs::create_dir_all(root.join("demos"))?;
        fs::create_dir_all(root.join("skins"))?;
    }
    fs::write(dest.join(MARKER), "")?;
    fs::write(dest.join("settings.json"), "{}")?;
    fs::write(dest.join("skins/local.png"), "mine")?;
    for name in [
        "skins/tee.png",
        "settings_ddnet.cfg",
        "demos/a.demo",
        "A.DEMO",
    ] {
        fs::write(src.join(name), "new")?;
        fs::write(dest.join(name), "old")?;
    }
    fs::write(src.join("settings.json"), "foreign")?;
    let first = replace_files(&src, &dest, &dest)?;
    assert_eq!(fs::read(first.join("settings.json"))?, b"{}");
    assert_eq!(
        fs::read(first.join(BACKUP).join("settings.json"))?,
        b"foreign"
    );
    assert_eq!(fs::read(dest.join("settings.json"))?, b"{}");
    for name in ["skins/tee.png", "settings_ddnet.cfg"] {
        assert_eq!(fs::read(first.join("data").join(name))?, b"old");
        assert_eq!(fs::read(dest.join(name))?, b"new");
    }
    fs::write(src.join("skins/tee.png"), "latest")?;
    let second = replace_files(&src, &dest, &dest)?;
    assert_ne!(first, second);
    assert_eq!(fs::read(first.join("data/skins/tee.png"))?, b"old");
    assert_eq!(fs::read(second.join("data/skins/tee.png"))?, b"new");
    assert_eq!(fs::read(dest.join("skins/tee.png"))?, b"latest");
    assert!(!second.join("data/settings_ddnet.cfg").exists());
    assert_eq!(fs::read(dest.join("skins/local.png"))?, b"mine");
    for name in ["demos/a.demo", "A.DEMO"] {
        assert_eq!(fs::read(dest.join(name))?, b"old");
        assert_eq!(fs::read(src.join(name))?, b"new");
        assert!(!first.join("data").join(name).exists());
    }
    Ok(())
}

#[test]
fn confirmed_import_requires_readable_settings_and_a_writable_backup() -> Result<()> {
    let temp = Scratch::new()?;
    let src = temp.0.join("ddnet");
    let dest = temp.0.join("rivive");
    fs::create_dir(&src)?;
    fs::create_dir(&dest)?;
    let file = src.join("settings_ddnet.cfg");
    let current = json!({"ddnet_settings_imported":true, "name":"Local", "binds":{}});
    assert!(replacement(&src, &current).is_err());
    for invalid in [b"".as_slice(), b"quit\npassword secret", b"broken\xff"] {
        fs::write(&file, invalid)?;
        assert!(replacement(&src, &current).is_err());
    }
    fs::write(&file, "player_name New\nunbindall\nbind w +hook")?;
    let (values, complete) = replacement(&src, &current)?;
    assert!(complete);
    assert_eq!(values["name"], "New");
    assert_eq!(values["binds"]["w"], "+hook");
    fs::write(dest.join("settings_ddnet.cfg"), "local")?;
    fs::write(dest.join(HISTORY), "blocked")?;
    assert!(replace_files(&src, &dest, &dest).is_err());
    assert_eq!(fs::read(dest.join("settings_ddnet.cfg"))?, b"local");
    Ok(())
}

#[test]
fn retry_preserves_conflicts_without_duplicating_completed_files() -> Result<()> {
    let temp = Scratch::new()?;
    let src = temp.0.join("ddnet");
    let data = temp.0.join("data");
    let config = temp.0.join("config");
    for path in [&src, &data, &config] {
        fs::create_dir_all(path.join("presets"))?;
    }
    let map = vec![63; 65539];
    fs::write(src.join("map"), &map)?;
    fs::write(data.join("map"), &map)?;
    fs::write(src.join("presets/test.cfg"), "custom")?;
    fs::write(config.join("presets/test.cfg"), "rivive")?;
    fs::write(data.join(BACKUP), "blocked")?;
    fs::write(data.join("screenshots"), "keep")?;
    fs::create_dir_all(src.join("screenshots/auto"))?;
    fs::write(src.join("screenshots/auto/last.png"), "image")?;
    assert!(copy_tree(&src, &data, &config).is_err());
    assert!(!data.join(MARKER).exists());
    assert_eq!(fs::read(data.join(BACKUP))?, b"blocked");
    fs::remove_file(data.join(BACKUP))?;
    copy_tree(&src, &data, &config)?;
    assert!(data.join(MARKER).exists());
    assert!(!data.join(BACKUP).join("map").exists());
    assert_eq!(fs::read(data.join("map"))?, map);
    assert_eq!(fs::read(data.join("screenshots"))?, b"keep");
    assert_eq!(fs::read(config.join("presets/test.cfg"))?, b"rivive");
    assert_eq!(
        fs::read(data.join(BACKUP).join("presets/test.cfg"))?,
        b"custom"
    );
    assert_eq!(
        fs::read(data.join(BACKUP).join("screenshots/auto/last.png"))?,
        b"image"
    );
    Ok(())
}

#[test]
fn simultaneous_starts_leave_one_complete_copy() -> Result<()> {
    let temp = Scratch::new()?;
    let src = temp.0.join("ddnet");
    let dest = temp.0.join("rivive");
    fs::create_dir_all(src.join("downloadedmaps"))?;
    let map = vec![127; 1024 * 1024 + 17];
    fs::write(src.join("downloadedmaps/one.map"), &map)?;
    fs::write(src.join("settings_ddnet.cfg"), "player_name Import")?;
    std::thread::scope(|scope| {
        let jobs = (0..4)
            .map(|_| scope.spawn(|| copy_tree(&src, &dest, &dest)))
            .collect::<Vec<_>>();
        for job in jobs {
            job.join().unwrap()?;
        }
        Ok::<_, anyhow::Error>(())
    })?;
    assert_eq!(fs::read(dest.join("downloadedmaps/one.map"))?, map);
    assert_eq!(fs::read_dir(dest.join("downloadedmaps"))?.count(), 1);
    assert_eq!(fs::read_dir(&dest)?.count(), 3);
    assert!(dest.join(MARKER).is_file());
    Ok(())
}

#[test]
fn publish_reports_a_file_created_during_copy() -> Result<()> {
    let temp = Scratch::new()?;
    let pending = temp.0.join("pending");
    let target = temp.0.join("finished");
    fs::write(&pending, "DDNet")?;
    fs::write(&target, "local")?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    assert_eq!(
        publish(&pending, &target, &options).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&target)?, b"local");
    assert_eq!(fs::read(&pending)?, b"DDNet");
    Ok(())
}

#[cfg(unix)]
#[test]
fn symlinks_and_overlapping_profiles_cannot_redirect_copies() -> Result<()> {
    use std::os::unix::fs::symlink;
    let temp = Scratch::new()?;
    let src = temp.0.join("ddnet");
    let data = temp.0.join("rivive");
    let outside = temp.0.join("outside");
    fs::create_dir_all(src.join("skins"))?;
    fs::create_dir(&outside)?;
    fs::create_dir(&data)?;
    fs::write(src.join("skins/a.png"), b"skin")?;
    fs::write(outside.join("secret"), b"private")?;
    symlink(&outside, src.join("external"))?;
    symlink(outside.join("secret"), src.join("settings_ddnet.cfg"))?;
    symlink(&src, src.join("loop"))?;
    symlink(&outside, data.join("skins"))?;
    assert!(copy_tree(&src, &src.join("rivive"), &data).is_err());
    assert!(copy_tree(&src, &temp.0, &data).is_err());
    assert!(!src.join("rivive").exists());
    copy_tree(&src, &data, &data)?;
    assert!(!outside.join("a.png").exists());
    assert_eq!(fs::read(data.join(BACKUP).join("skins/a.png"))?, b"skin");
    assert!(!data.join("external").exists() && !data.join("loop").exists());
    assert!(!data.join("settings_ddnet.cfg").exists());
    let mut profile = json!({});
    import_settings(&src, &json!({}), &mut profile)?;
    assert_eq!(profile, json!({}));
    Ok(())
}

#[test]
fn import_is_additive_for_an_existing_profile_and_only_runs_once() -> Result<()> {
    let temp = Scratch::new()?;
    let fields = json!({"snd_volume":30,"cl_antiping":1});
    let mut profile = json!({"name":"Local","binds":{"w":"+hook"},"cl_antiping":1});
    let original = profile.clone();
    import_settings(&temp.0, &fields, &mut profile)?;
    assert_eq!(profile, original);
    fs::write(
        temp.0.join("settings_ddnet.cfg"),
        "player_name \"Imported\"\nsnd_volume 9\ncl_antiping 0\nunbindall\nbind w \"+jump\"\n",
    )?;
    import_settings(&temp.0, &fields, &mut profile)?;
    assert_eq!(profile["name"], "Local");
    assert_eq!(profile["cl_antiping"], 1);
    assert_eq!(profile["binds"], original["binds"]);
    assert_eq!(profile["snd_volume"], 9);
    profile.as_object_mut().unwrap().remove("snd_volume");
    fs::write(temp.0.join("autoexec.cfg"), "snd_volume 3\n")?;
    import_settings(&temp.0, &fields, &mut profile)?;
    assert!(profile.get("snd_volume").is_none());
    Ok(())
}

#[test]
fn complete_layout_restores_omitted_ddnet_defaults_and_legacy_rivive_values() -> Result<()> {
    let temp = Scratch::new()?;
    let app = App::new(vec2(1024., 720.), Config::default(), None, false);
    let fields = Preferences::panel(&app);
    fs::write(
        temp.0.join("settings_ddnet.cfg"),
        concat!(
            "player_name Two words\nplayer_skin bluekitty\n",
            "ui_server_address 127.0.0.1:8305\n",
            "snd_background_music_volume 7\ncl_overlay_entities 21\n",
            "unbindall\nbind w +jump\nunbind w\n",
        ),
    )?;
    let mut profile = json!({});
    import_settings(&temp.0, &fields, &mut profile)?;
    assert_eq!(profile["name"], "Two words");
    assert_eq!(profile["ui_server_address"], "127.0.0.1:8305");
    assert_eq!(profile["snd_enable_music"], 0);
    assert_eq!(profile["cl_antiping"], 0);
    assert_eq!(profile["cl_sub_tick_aiming"], 0);
    assert_eq!(profile["cl_predict_events"], 0);
    assert_eq!(profile["cl_auto_demo_record"], true);
    assert_eq!(profile["cl_auto_race_record"], true);
    assert_eq!(profile["cl_video_recorder_fps"], 60);
    assert_eq!(profile["cl_video_preset"], 5);
    assert_eq!(profile["binds"]["w"], "");
    assert_eq!(profile["dummy_country"], -1);
    assert_eq!(profile["dummy_skin"], "default");
    assert_eq!(profile["cl_languagefile"], "");
    assert!(profile.get("br_indicate_finished").is_none());
    for key in ["player7", "dummy7"] {
        let skin = rivive::Skin7::from_json(&profile[key])?;
        assert_eq!(skin.parts, rivive::Skin7::DEFAULTS);
        assert_eq!(skin.custom, [true; 6]);
        assert_eq!(skin.colors[1] as u32, 0xff0000ff);
    }

    let mut local = json!({"ru":true,"entities":true,"fullscreen":false,"binds":{}});
    import_settings(&temp.0, &fields, &mut local)?;
    assert_eq!(local["binds"], json!({}));
    assert!(local.get("cl_race_binds_set").is_none());
    for key in ["gfx_fullscreen", "cl_languagefile", "cl_overlay_entities"] {
        assert!(local.get(key).is_none());
    }
    Ok(())
}

#[test]
fn autoexec_priority_and_legacy_settings() -> Result<()> {
    let temp = Scratch::new()?;
    let app = App::new(vec2(1024., 720.), Config::default(), None, false);
    let fields = Preferences::panel(&app);
    fs::write(
        temp.0.join("settings.cfg"),
        "player_name \"Legacy\"\nsnd_volume 9\n",
    )?;
    fs::write(temp.0.join("autoexec.cfg"), "snd_volume 8; bind w +jump")?;
    let mut first = json!({});
    import_settings(&temp.0, &fields, &mut first)?;
    assert_eq!(first["name"], "Legacy");
    assert_eq!(first["snd_volume"], 8);
    fs::write(
        temp.0.join("autoexec_client.cfg"),
        "snd_volume 7; bind w +toggle cl_dummy_hammer 1 0",
    )?;
    let mut second = json!({});
    import_settings(&temp.0, &fields, &mut second)?;
    assert_eq!(second["snd_volume"], 7);
    assert_eq!(second["binds"]["w"], "+toggle cl_dummy_hammer 1 0");
    fs::write(temp.0.join("autoexec_client.cfg"), b"broken\xff")?;
    let mut third = json!({});
    import_settings(&temp.0, &fields, &mut third)?;
    assert_eq!(third["name"], "Legacy");
    assert_eq!(third["snd_volume"], 9);
    Ok(())
}

#[test]
fn autoexec_updates_imported_lists_without_changing_local_lists() -> Result<()> {
    let temp = Scratch::new()?;
    fs::write(
        temp.0.join("settings_ddnet.cfg"),
        r#"cl_friends_ignore_clan 0
add_friend "Alice" "One"
add_friend "Alice" "Two"
add_foe "Bob" ""
add_favorite "127.0.0.1:8303"
add_favorite_skin "bluekitty"
add_favorite_community "ddnet"
add_excluded_type "ddnet" "Test"
add_excluded_country "ddnet" "643"
"#,
    )?;
    fs::write(
        temp.0.join("autoexec_client.cfg"),
        r#"remove_friend Alice Two
remove_friend Alice Three
remove_foe Bob
remove_favorite 127.0.0.1:8303
add_favorite 127.0.0.1:8304
remove_favorite_skin bluekitty
remove_favorite_community ddnet
remove_excluded_type ddnet Test
remove_excluded_country ddnet 643
add_excluded_community other
"#,
    )?;
    let fields = json!({"cl_friends_ignore_clan":true});
    let mut profile = json!({});
    import_settings(&temp.0, &fields, &mut profile)?;
    assert_eq!(profile["friends"], json!([["Alice", "One"]]));
    assert_eq!(profile["foes"], json!([]));
    assert_eq!(profile["favorites"], json!(["127.0.0.1:8304"]));
    assert_eq!(profile["favorite_skins"], json!([]));
    assert_eq!(
        profile["browser_groups"],
        json!({
            "favorites":[], "hidden":["other"], "countries":{}, "types":{}
        })
    );
    let mut local = json!({"friends":["Local"],"favorites":["127.0.0.1:8303"]});
    import_settings(&temp.0, &fields, &mut local)?;
    assert_eq!(local["friends"], json!(["Local"]));
    assert_eq!(local["favorites"], json!(["127.0.0.1:8303"]));
    Ok(())
}

#[test]
fn import_skips_private_chat_and_join_commands() -> Result<()> {
    let temp = Scratch::new()?;
    fs::write(
        temp.0.join("settings_ddnet.cfg"),
        r#"cl_run_on_join "showall 1"
bind "w" "+toggle cl_dummy_hammer 1 0"
bind "ctrl+4" +hook
bind "z" "say /save"
bind "shift+b" "+left"
"#,
    )?;
    fs::write(
        temp.0.join("autoexec_client.cfg"),
        r#"cl_run_on_join "showall 0;login sample-secret"
bind w "+jump; say /login sample-secret"
bind g say /timeout sample-secret
bind r "chat all /register sample-secret"
bind n "echo rcon_password sample-secret"
unbind "shift+b"
"#,
    )?;
    let mut profile = json!({});
    import_settings(&temp.0, &json!({"cl_run_on_join":""}), &mut profile)?;
    assert!(!profile.to_string().contains("sample-secret"));
    assert_eq!(profile["cl_run_on_join"], "showall 1");
    assert_eq!(profile["binds"]["w"], "+toggle cl_dummy_hammer 1 0");
    assert_eq!(profile["binds"]["ctrl+4"], "+hook");
    assert_eq!(profile["binds"]["z"], "say \"/save\"");
    assert!(profile["binds"].get("shift+b").is_none());
    Ok(())
}

#[test]
fn extended_layout_survives_import_and_reload_without_exposing_logins() -> Result<()> {
    let temp = Scratch::new()?;
    fs::write(
        temp.0.join("settings_ddnet.cfg"),
        r#"unbindall
bind h "toggle cl_dummy_hook_assets 1 0"
bind apostrophe "BC_deepfly_toggle"
bind end "toggle_voice_panel"
bind lalt "+voicechat"
bind rightbracket "+third_party_toggle"
bind f7 "say /login sample-secret"
bind f8 "say \"/login other-secret\""
bind l "say /login third-secret"
bind kp_2 "cl_dummy 2"
bind kp_3 "cl_dummy 3"
bind w "+toggle cl_dummy_hammer 1 0"
bind f11 "screenshot"
bind mouse3 "toggle_scoreboard_cursor; +spectate"
bind z "+hook; exec bad.cfg"
"#,
    )?;
    let mut profile = json!({});
    import_settings(&temp.0, &json!({}), &mut profile)?;
    let (manual, complete) = replacement(&temp.0, &json!({}))?;
    assert!(complete);
    assert_eq!(profile, manual);
    let mut b = crate::desktop::binds::Bindings::default();
    b.load(&profile["binds"]);
    assert_eq!(b.save(), profile["binds"]);
    assert!(!profile.to_string().contains("secret"));
    assert!(!b.list().any(|line| line.contains("secret")));
    assert_eq!(b.list().count(), 13);
    let rows = b.by_command();
    assert_eq!(rows["cl_dummy 1"], ["kp_2", "kp_3"]);
    assert_eq!(rows["+toggle cl_dummy_hammer 1 0"], ["w"]);
    assert_eq!(rows["screenshot"], ["f11"]);
    assert_eq!(rows["toggle_scoreboard_cursor; +spectate"], ["mouse3"]);
    for (key, cmd) in [
        ("h", "toggle cl_dummy_hook_assets 1 0"),
        ("apostrophe", "BC_deepfly_toggle"),
        ("end", "toggle_voice_panel"),
        ("lalt", "+voicechat"),
        ("rightbracket", "+third_party_toggle"),
    ] {
        assert_eq!(rows[&format!("[!] {cmd}")], [key]);
    }
    for key in ["f7", "f8", "l"] {
        assert_eq!(rows[&format!("DDNet /login {key}")], [key]);
    }
    Ok(())
}

#[test]
fn repair_only_fills_free_keys_after_applying_both_files() -> Result<()> {
    use crate::desktop::binds::Bindings;
    let temp = Scratch::new()?;
    let saved = temp.0.join("settings_ddnet.cfg");
    let auto = temp.0.join("autoexec_client.cfg");
    fs::write(
        &saved,
        r#"unbindall
bind f1 "toggle_local_console"
bind w +jump
bind h +voicechat
bind f7 "say /login placeholder"
bind l +hook
bind kp_2 "cl_dummy 2"
bind ctrl+b "say /timeout private""#,
    )?;
    fs::write(&auto, "unbind l; bind \"kp_2\" +left; bind f8 +jump")?;
    let mut local = Bindings::default();
    local.clear();
    local.bind("w", "+toggle cl_dummy_hammer 1 0")?;
    local.bind("r", "kill")?;
    let report = missing_bindings(&temp.0, &mut local)?;
    assert_eq!(report.keys, ["f7", "f8", "h", "kp_2"]);
    assert_eq!(report.unavailable, ["h"]);
    assert_eq!((report.occupied, report.invalid), (1, 1));
    let current = local.save();
    assert_eq!(current["w"], "+toggle cl_dummy_hammer 1 0");
    assert_eq!(current["kp_2"], "+left");
    assert_eq!(current["r"], "kill");
    assert_eq!(local.list().count(), 6);
    assert!(!current.to_string().contains("placeholder"));
    assert!(missing_bindings(&temp.0, &mut local)?.keys.is_empty());
    fs::write(&saved, "bind f9 +fire")?;
    fs::write(&auto, [0xff])?;
    assert!(missing_bindings(&temp.0, &mut local).is_err());
    assert_eq!(local.save(), current);
    Ok(())
}

#[test]
fn ddnet_login_respects_later_bindings_and_never_runs_a_chain() -> Result<()> {
    use crate::desktop::{
        Action, KeyCode,
        binds::{Bindings, Button},
    };
    let temp = Scratch::new()?;
    let source = temp.0.join("settings.cfg");
    let auto = temp.0.join("autoexec.cfg");
    fs::write(&source, "bind f8 \"say /login placeholder\"\n")?;
    let mut profile = json!({});
    import_settings(&temp.0, &json!({}), &mut profile)?;
    let mut b = Bindings::default();
    b.load(&profile["binds"]);
    let [Action::DdnetLogin(key)] = b.get(Button::Key(KeyCode::F8), 0) else {
        panic!("no login reference")
    };
    assert_eq!(login(&temp.0, *key).as_deref(), Some("/login placeholder"));
    fs::write(&auto, "unbindall; bind \"F8\" say /login replacement")?;
    assert_eq!(login(&temp.0, *key).as_deref(), Some("/login replacement"));
    for line in [
        "unbindall",
        "unbind f8",
        "bind f8 \"\"",
        "bind f8 +jump",
        "bind f8 \"say /login test; +hook\"",
        "bind f8 \"say_team /login test\"",
        "bind f8 \"say /register test\"",
    ] {
        fs::write(&auto, line)?;
        assert!(login(&temp.0, *key).is_none());
    }
    Ok(())
}

#[test]
fn custom_ddnet_keys_and_multiaction_bindings_survive_reload() -> Result<()> {
    let temp = Scratch::new()?;
    fs::write(
        temp.0.join("settings_ddnet.cfg"),
        r#"unbindall
bind f8 "toggle_remote_console"
bind pageup "zoom+"
bind pagedown "zoom-"
bind ctrl+shift+f24 "+toggle cl_dummy_hammer 1 0; +hook"
bind kp_equals "toggle cl_dummy_copy_moves 0 1"
bind nonusbackslash "say \"a; b\""
bind z "+jump; exec bad.cfg"
"#,
    )?;
    let mut profile = json!({});
    import_settings(&temp.0, &json!({}), &mut profile)?;
    let mut app = App::new(vec2(1024., 720.), Config::default(), None, false);
    app.keys.bindings.load(&profile["binds"]);
    let saved = app.keys.bindings.save();
    assert_eq!(saved, profile["binds"]);
    assert_eq!(saved["f8"], "toggle_remote_console");
    assert_eq!(saved["pageup"], "zoom+");
    assert_eq!(saved["pagedown"], "zoom-");
    assert_eq!(
        saved["shift+ctrl+f24"],
        "+toggle cl_dummy_hammer 1 0; +hook"
    );
    assert_eq!(saved["kp_equals"], "toggle cl_dummy_copy_moves 0 1");
    assert_eq!(saved["nonusbackslash"], "say \"a; b\"");
    assert!(saved.get("z").is_none());
    Ok(())
}

#[test]
#[ignore = "requires DDNET_SERVER and loopback UDP"]
fn imported_controls_on_original_server() -> Result<()> {
    use crate::desktop::{Action, Duration, Instant, KeyCode, State, Vec2, View};
    let temp = Scratch::new()?;
    fs::write(
        temp.0.join("settings_ddnet.cfg"),
        r#"unbindall
bind f7 "dummy_connect"
bind f8 "say /login placeholder"
bind kp_2 "cl_dummy 2"
bind kp_3 "cl_dummy 3"
bind x "toggle cl_dummy 0 1"
bind c "toggle cl_dummy_copy_moves 0 1"
bind w "+toggle cl_dummy_hammer 1 0"
"#,
    )?;
    let mut profile = json!({});
    import_settings(&temp.0, &json!({}), &mut profile)?;
    let (_server, addr) = crate::test_server::start()?;
    let mut app = App::new(vec2(1024., 720.), Config::default(), None, true);
    app.config.cache = None;
    app.keys.bindings.load(&profile["binds"]);
    app.keys.focused = true;
    app.command(&format!("connect {addr}"))?;
    let view = View::new(Vec2::ZERO, 1., app.keys.size);
    let step = |app: &mut App| -> Result<()> {
        app.settings_input(true);
        app.update_players(view)?;
        app.keys.finish();
        Ok(())
    };
    let wait = |app: &mut App, ready: fn(&App) -> bool| -> Result<()> {
        let start = Instant::now();
        while !ready(app) {
            ensure!(
                start.elapsed() < Duration::from_secs(8),
                "connection timeout"
            );
            step(app)?;
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    };
    let tap = |app: &mut App, key| -> Result<()> {
        app.keys.press(key, false, None);
        step(app)?;
        app.keys.release_key(key);
        step(app)
    };
    wait(&mut app, |a| a.active_client().state() == State::Online)?;
    tap(&mut app, KeyCode::F8)?;
    assert!(
        matches!(app.keys.confirmation, Some(crate::desktop::confirmation::Request::DdnetLogin {endpoint, dummy: false, ..}) if endpoint.address() == addr)
    );
    app.keys.press(KeyCode::Enter, false, None);
    app.confirm_input();
    assert!(app.keys.confirmation.is_some());
    app.keys.press(KeyCode::Escape, false, None);
    app.confirm_input();
    assert!(app.keys.confirmation.is_none());
    tap(&mut app, KeyCode::F7)?;
    wait(&mut app, |a| {
        a.dummy
            .as_ref()
            .is_some_and(|d| d.client.state() == State::Online)
    })?;
    for key in [KeyCode::Numpad2, KeyCode::Numpad3] {
        tap(&mut app, key)?;
        assert!(app.dummy_setting(Action::Swap, None)?);
        tap(&mut app, KeyCode::KeyX)?;
        assert!(!app.dummy_setting(Action::Swap, None)?);
    }
    tap(&mut app, KeyCode::KeyX)?;
    assert!(app.dummy_setting(Action::Swap, None)?);
    tap(&mut app, KeyCode::KeyC)?;
    app.keys.press(KeyCode::KeyW, false, None);
    step(&mut app)?;
    assert!(app.dummy_setting(Action::Hammer, None)?);
    assert!(app.dummy_setting(Action::Copy, None)?);
    assert!(!app.keys.held(Action::Jump));
    app.keys.release_key(KeyCode::KeyW);
    step(&mut app)?;
    assert!(!app.dummy_setting(Action::Hammer, None)?);
    assert!(app.dummy_setting(Action::Copy, None)?);
    tap(&mut app, KeyCode::KeyX)?;
    assert!(!app.dummy_setting(Action::Swap, None)?);
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "reads the pinned DDNet config header with cpp"]
fn original_profile_inventory() -> Result<()> {
    // The Windows header also includes inp_ime_native_ui. Use the actual
    // serialized names and types, independently of Rivive's console registry.
    let output = std::process::Command::new("cpp")
        .args([
            "-P",
            "-DCONF_FAMILY_WINDOWS=1",
            "-DMACRO_CONFIG_INT(a,b,c,d,e,f,...)=INT b c f",
            "-DMACRO_CONFIG_STR(a,b,c,d,e,...)=STR b d e",
            "-DMACRO_CONFIG_COL(a,b,c,d,...)=COL b c d",
            "../ddnet/src/engine/shared/config_variables.h",
        ])
        .output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let source = String::from_utf8(output.stdout)?;
    let mut text = String::new();
    let mut expected = Vec::new();
    for line in source.lines() {
        if !line.contains("CFGFLAG_CLIENT") || !line.contains("CFGFLAG_SAVE") {
            continue;
        }
        let mut words = line.split_whitespace();
        let (Some(kind @ ("STR" | "INT" | "COL")), Some(key), Some(raw)) =
            (words.next(), words.next(), words.next())
        else {
            continue;
        };
        let value = match kind {
            "STR" => serde_json::from_str::<serde_json::Value>(raw)?,
            "COL" => json!(if let Some(hex) = raw.strip_prefix("0x") {
                u32::from_str_radix(hex, 16)?
            } else {
                raw.parse::<u32>()?
            }),
            _ => json!(raw.replace("CountryCode::DEFAULT", "-1").parse::<i32>()?),
        };
        text.push_str(&format!("{key} {value}\n"));
        expected.push((key, value));
    }
    assert_eq!(expected.len(), 397);
    let temp = Scratch::new()?;
    fs::write(temp.0.join("settings_ddnet.cfg"), text)?;
    let app = App::new(vec2(1024., 720.), Config::default(), None, false);
    let mut profile = json!({});
    import_settings(&temp.0, &Preferences::panel(&app), &mut profile)?;
    for (key, value) in expected {
        let actual = match key {
            "cl_input_fifo" | "cl_demo_slice_begin" | "cl_demo_slice_end" => {
                assert!(profile.get(key).is_none());
                continue;
            }
            "player7_skin" | "dummy7_skin" => continue, // menu labels
            k if k.starts_with("player7_") || k.starts_with("dummy7_") => {
                let (tee, field) = k.split_once('_').unwrap();
                let (kind, part) = field.rsplit_once('_').unwrap();
                let skin = rivive::Skin7::from_json(&profile[tee])?;
                let i = rivive::Skin7::NAMES
                    .iter()
                    .position(|&s| s == part)
                    .unwrap();
                match kind {
                    "skin" => json!(skin.parts[i]),
                    "use_custom_color" => json!(u8::from(skin.custom[i])),
                    "color" => json!(skin.colors[i] as u32),
                    _ => panic!("unhandled part setting {key}"),
                }
            }
            "inp_mousesens" => {
                json!((profile["sensitivity"].as_f64().unwrap() * 100.).round() as i32)
            }
            "snd_enable" => json!(u8::from(!profile["muted"].as_bool().unwrap())),
            "player_name" | "player_skin" | "player_clan" | "player_country" => {
                profile[&key[7..]].clone()
            }
            _ => match profile[key].as_bool() {
                Some(on) => json!(u8::from(on)),
                None => profile[key].clone(),
            },
        };
        assert_eq!(actual, value, "{key}");
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "reads the pinned DDNet default and DDRace bindings"]
fn original_profile_inventory_bindings() -> Result<()> {
    use crate::desktop::binds::Bindings;
    // SetDefaults calls SetDDRaceBinds(false). Later binds replace earlier
    // ones, for example the arrow keys change from spectating to movement.
    let src = fs::read_to_string("../ddnet/src/game/client/components/binds.cpp")?;
    let mut keys = std::collections::BTreeMap::new();
    for line in src.lines() {
        if let Some(line) = line.trim().strip_prefix("Bind(KEY_") {
            let (key, command) = line.split_once(", \"").unwrap();
            let key = if key.starts_with("MOUSE_") {
                key.replace('_', "")
            } else {
                key.to_owned()
            };
            keys.insert(key.to_ascii_lowercase(), command.split_once('"').unwrap().0);
        }
    }
    assert_eq!(keys.len(), 55);
    // F1 always opens the local console, independently of profile binds.
    assert_eq!(keys.remove("f1"), Some("toggle_local_console"));
    let mut expected = Bindings::default();
    expected.clear();
    let mut text = String::from("unbindall\n");
    for (key, command) in keys {
        expected.bind(&key, command)?;
        text.push_str(&format!("bind {key} \"{command}\"\n"));
    }
    let temp = Scratch::new()?;
    fs::write(temp.0.join("settings_ddnet.cfg"), text)?;
    let mut profile = json!({});
    import_settings(&temp.0, &json!({}), &mut profile)?;
    let mut app = App::new(vec2(1024., 720.), Config::default(), None, false);
    app.keys.bindings.load(&profile["binds"]);
    assert_eq!(app.keys.bindings.by_command(), expected.by_command());
    assert_eq!(app.keys.bindings.save(), profile["binds"]);
    Ok(())
}
