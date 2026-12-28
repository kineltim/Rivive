use super::super::skin::online::valid;
use rivive::{Skin7, server_info};
use serde_json::Value;

#[derive(Debug)]
pub struct Player {
    pub name: String,
    pub clan: String,
    pub country: i32,
    pub score: i32,
    pub playing: bool,
    pub afk: bool,
    pub skin: Option<PlayerSkin>,
}

// UDP rosters have neither appearance nor AFK metadata.
impl From<server_info::Player> for Player {
    fn from(p: server_info::Player) -> Self {
        Self {
            name: p.name,
            clan: p.clan,
            country: p.country,
            score: p.score,
            playing: p.playing,
            afk: false,
            skin: None,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum PlayerSkin {
    Legacy(String, Option<[i32; 2]>),
    Seven(Box<Skin7>),
}

fn color(value: &Value) -> Option<i32> {
    // Marking alpha can set the high bit of the packed color.
    let n = value.as_i64()?;
    (i32::MIN as i64..=u32::MAX as i64)
        .contains(&n)
        .then_some(n as i32)
}

impl PlayerSkin {
    pub(super) fn parse(value: &Value) -> Option<Self> {
        if let Some(raw) = value["name"].as_str() {
            let skin = if raw.is_empty() { "default" } else { raw };
            if !valid(skin) {
                return None;
            }
            let colors = color(&value["color_body"])
                .zip(color(&value["color_feet"]))
                .map(|(body, feet)| [body, feet]);
            return Some(Self::Legacy(skin.to_owned(), colors));
        }
        let mut skin = Skin7 {
            parts: Skin7::DEFAULTS.map(str::to_owned),
            custom: [false; 6],
            colors: [0; 6],
        };
        for (i, key) in Skin7::NAMES.iter().enumerate() {
            let part = &value[*key];
            let name = part["name"]
                .as_str()
                .filter(|s| Skin7::valid_part_name(s))?;
            if !name.is_empty() {
                name.clone_into(&mut skin.parts[i]);
            }
            if let Some(color) = color(&part["color"]) {
                skin.custom[i] = true;
                skin.colors[i] = color;
            }
        }
        Some(Self::Seven(Box::new(skin)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn master_skins_follow_players_after_sorting() {
        // Skin objects sampled from /ddnet/15/servers.json.
        let list = super::super::parse(
            br#"{"servers":[{
            "addresses":["tw-0.6+udp://127.0.0.1:8303"],
            "info":{"name":"Room","clients":[
                {"name":"Watcher","is_player":false,"afk":true,
                 "skin":{"name":"santa_glow_mermyfox","color_body":12976004,"color_feet":13172735}},
                {"name":"Runner","skin":{
                    "body":{"name":"standard","color":1798004},"marking":{"name":""},
                    "decoration":{"name":""},"hands":{"name":"standard","color":1799582},
                    "feet":{"name":"standard","color":1869630},"eyes":{"name":"standard"}}}
            ]}
        }]}"#,
        )
        .unwrap();
        let players = &list[0].clients;
        assert_eq!(players[0].name, "Runner");
        assert!(!players[0].afk);
        let Some(PlayerSkin::Seven(skin)) = &players[0].skin else {
            panic!("missing native skin");
        };
        assert_eq!(skin.parts, Skin7::DEFAULTS);
        assert_eq!(skin.custom, [true, false, false, true, true, false]);
        assert_eq!(skin.colors, [1798004, 0, 0, 1799582, 1869630, 0]);
        assert!(players[1].afk);
        assert_eq!(
            players[1].skin,
            Some(PlayerSkin::Legacy(
                "santa_glow_mermyfox".into(),
                Some([12976004, 13172735])
            ))
        );
    }

    #[test]
    fn empty_names_use_defaults_and_bad_data_skips_the_preview() {
        for value in [
            Value::Null,
            json!({"name":"../foo"}),
            json!({"name":"bad\n"}),
            json!({"body":{"name":"kitty"}}),
        ] {
            assert_eq!(PlayerSkin::parse(&value), None);
        }
        assert_eq!(
            PlayerSkin::parse(&json!({"name":"", "color_body":1})),
            Some(PlayerSkin::Legacy("default".into(), None))
        );
        let mut parts = json!({});
        for key in Skin7::NAMES {
            parts[key] = json!({"name":""});
        }
        parts["marking"] = json!({"name":"whisker", "color":4294967295u32});
        let Some(PlayerSkin::Seven(skin)) = PlayerSkin::parse(&parts) else {
            panic!("missing native skin");
        };
        assert_eq!(
            skin.parts,
            [
                "standard", "whisker", "", "standard", "standard", "standard"
            ]
        );
        assert_eq!(skin.colors[1], -1);
        parts["body"]["name"] = json!("ДлинноеИмяДетали");
        assert!(PlayerSkin::parse(&parts).is_some());
        parts["eyes"]["name"] = json!("../bad");
        assert!(PlayerSkin::parse(&parts).is_none());
    }
}
