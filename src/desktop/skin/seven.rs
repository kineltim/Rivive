use super::*;
use crate::wardrobe;
use anyhow::{Context, bail};
use rivive::Skin7;

pub(in crate::desktop) fn current(cfg: &Config, dummy: bool) -> Skin7 {
    if dummy {
        cfg.dummy_skin7
            .clone()
            .unwrap_or_else(|| Skin7::from_legacy(&cfg.dummy_skin, cfg.dummy_colors))
    } else {
        cfg.skin7
            .clone()
            .unwrap_or_else(|| Skin7::from_legacy(&cfg.skin, cfg.colors))
    }
}
pub(in crate::desktop) fn choices(app: &App, index: usize) -> impl Iterator<Item = &str> {
    matches!(index, 1 | 2)
        .then_some("")
        .into_iter()
        .chain(
            Skin7::TEXTURES[index]
                .iter()
                .copied()
                .filter(|s| !s.starts_with("x_")),
        )
        .chain(app.local_parts7[index].iter().map(String::as_str))
}

impl App {
    pub(in crate::desktop) fn apply_skin7(
        &mut self,
        dummy: bool,
        skin: Option<Skin7>,
    ) -> Result<()> {
        let mut next = self.config.clone();
        if dummy {
            next.dummy_skin7 = skin;
        } else {
            next.skin7 = skin;
        }
        if let Some(main) = &mut self.client {
            main.update_profile(&next)?;
        }
        if let Some(other) = &mut self.dummy {
            other.client.update_profile(&next)?;
        }
        self.config = next;
        self.settings.values = serde_json::Value::Null;
        Ok(())
    }
    pub(in crate::desktop) fn skin7_command(&mut self, key: &str, arg: &str) -> Result<String> {
        let (profile, field) = key.split_once('_').context("missing skin option")?;
        let dummy = profile == "dummy7";
        let mut skin = current(&self.config, dummy);
        let val = binds::unquote(arg);
        let set = !arg.is_empty();
        let result = if field == "skin" {
            if set {
                if val == "auto" {
                    self.apply_skin7(dummy, None)?;
                    return Ok("auto".to_string());
                }
                skin = wardrobe::named(val)?;
            } else if (if dummy {
                &self.config.dummy_skin7
            } else {
                &self.config.skin7
            })
            .is_none()
            {
                return Ok("auto".into());
            }
            skin.preset_name()
                .map(str::to_owned)
                .or_else(|| {
                    wardrobe::list()
                        .into_iter()
                        .find(|(_, s)| s == &skin)
                        .map(|(n, _)| n)
                })
                .unwrap_or_else(|| "custom".to_owned())
        } else {
            let (option, part) = field.rsplit_once('_').context("missing skin part")?;
            let index = Skin7::NAMES
                .iter()
                .position(|&k| k == part)
                .context("unknown skin part")?;
            match option {
                "skin" => {
                    if set {
                        ensure!(
                            choices(self, index).any(|name| name == val),
                            "unknown 0.7 {part} texture"
                        );
                        skin.parts[index] = val.to_string();
                    }
                    skin.parts[index].clone()
                }
                "use_custom_color" => {
                    if set {
                        skin.custom[index] = match val {
                            "0" => false,
                            "1" => true,
                            _ => bail!("expected 0 or 1"),
                        };
                    }
                    u8::from(skin.custom[index]).to_string()
                }
                "color" => {
                    if set {
                        let value = if let Some(hex) =
                            val.strip_prefix("0x").or_else(|| val.strip_prefix("0X"))
                        {
                            u32::from_str_radix(hex, 16)?
                        } else if val.starts_with('-') && index == 1 {
                            val.parse::<i32>()? as u32
                        } else {
                            val.parse::<u32>()?
                        };
                        ensure!(
                            index == 1 || value <= 0xffffff,
                            "only markings support alpha"
                        );
                        skin.colors[index] = value as i32;
                    }
                    (skin.colors[index] as u32).to_string()
                }
                _ => bail!("unknown skin option"),
            }
        };
        if set {
            self.apply_skin7(dummy, Some(skin))?;
        }
        Ok(result)
    }
}
