//! DDNet CEditorMap::Append keeps the destination game group and map info.
use super::*;
use std::collections::BTreeSet;

fn shifted(index: i32, base: usize, count: usize) -> Result<i32> {
    if index < 0 {
        return Ok(-1);
    }
    ensure!((index as usize) < count, "invalid appended resource index");
    Ok(index + base as i32)
}

fn image_index(index: i32, indices: &[i32]) -> Result<i32> {
    if index < 0 {
        return Ok(-1);
    }
    indices
        .get(index as usize)
        .copied()
        .context("invalid image index")
}

impl ArtState {
    fn merge_images(&mut self, images: Vec<MapImage>) -> Result<Vec<i32>> {
        let mut indices = Vec::new();
        for mut image in images {
            if let Some(i) = self.images.iter().position(|v| v.name == image.name) {
                if self.images[i] == image {
                    indices.push(i as i32);
                    continue;
                }
                // External images are found by filename; renaming one would
                // break its lookup. Move the embedded image out of its way.
                let rename = if matches!(image.data, ImageData::External) {
                    ensure!(
                        matches!(self.images[i].data, ImageData::Embedded(_)),
                        "conflicting external image sizes"
                    );
                    &self.images[i].name
                } else {
                    &image.name
                };
                let mut n = 1;
                let name = loop {
                    let suffix = format!(" ({n})");
                    let name = format!(
                        "{}{suffix}",
                        &rename[..rename.floor_char_boundary(127 - suffix.len())]
                    );
                    if !self.images.iter().any(|v| v.name == name) {
                        break name;
                    }
                    n += 1;
                };
                if matches!(image.data, ImageData::External) {
                    self.images[i].name = name;
                } else {
                    image.name = name;
                }
            }
            ensure!(self.images.len() < 128, "too many images");
            indices.push(self.images.len() as i32);
            self.images.push(image);
        }
        Ok(indices)
    }

    fn sort_images(&mut self) -> Result<()> {
        let mut images: Vec<_> = std::mem::take(&mut self.images)
            .into_iter()
            .enumerate()
            .collect();
        images.sort_by(|a, b| a.1.name.cmp(&b.1.name));
        let mut indices = vec![0; images.len()];
        for (old, image) in images {
            indices[old] = self.images.len() as i32;
            self.images.push(image);
        }
        for layer in &mut self.tile_layers {
            layer.image = image_index(layer.image, &indices)?;
        }
        for layer in &mut self.quad_layers {
            layer.image = image_index(layer.image, &indices)?;
        }
        Ok(())
    }

    fn append(&mut self, mut src: ArtState) -> Result<()> {
        src.groups.retain(|group| !group.is_game);
        ensure!(
            self.groups.len() + src.groups.len() <= 1024,
            "too many groups"
        );
        ensure!(
            self.groups
                .iter()
                .chain(&src.groups)
                .map(|g| g.layers.len())
                .sum::<usize>()
                <= 4096,
            "too many layers"
        );
        let env_base = self.envelopes.len();
        let sound_base = self.sound_tracks.len();
        ensure!(env_base + src.envelopes.len() <= 4096, "too many envelopes");
        ensure!(
            sound_base + src.sound_tracks.len() <= 64,
            "too many sound tracks"
        );
        let env = |id| shifted(id, env_base, src.envelopes.len());
        let images = self.merge_images(src.images)?;

        // Transfer in drawing order, allocating fresh stable layer IDs. Layers
        // inside the excluded game group must not enter the typed arrays either.
        let mut tiles: BTreeMap<_, _> = src.tile_ids.into_iter().zip(src.tile_layers).collect();
        let mut quads: BTreeMap<_, _> = src.quad_ids.into_iter().zip(src.quad_layers).collect();
        let mut sounds: BTreeMap<_, _> = src.sound_ids.into_iter().zip(src.sound_layers).collect();
        for mut group in src.groups {
            for slot in &mut group.layers {
                let id = self.next_id;
                self.next_id += 1;
                *slot = match *slot {
                    LayerRef::Tile(old) => {
                        let mut layer = tiles.remove(&old).context("missing tile layer")?;
                        layer.placement = LayerPlacement::Foreground;
                        layer.image = image_index(layer.image, &images)?;
                        layer.color_env = env(layer.color_env)?;
                        self.tile_layers.push(layer);
                        self.tile_ids.push(id);
                        LayerRef::Tile(id)
                    }
                    LayerRef::Quad(old) => {
                        let mut layer = quads.remove(&old).context("missing quad layer")?;
                        layer.placement = LayerPlacement::Foreground;
                        layer.image = image_index(layer.image, &images)?;
                        for quad in &mut layer.quads {
                            quad.pos_env = env(quad.pos_env)?;
                            quad.color_env = env(quad.color_env)?;
                        }
                        self.quad_layers.push(layer);
                        self.quad_ids.push(id);
                        LayerRef::Quad(id)
                    }
                    LayerRef::Sound(old) => {
                        let mut layer = sounds.remove(&old).context("missing sound layer")?;
                        layer.placement = LayerPlacement::Foreground;
                        layer.sound_track =
                            shifted(layer.sound_track, sound_base, src.sound_tracks.len())?;
                        for source in &mut layer.sources {
                            source.pos_env = env(source.pos_env)?;
                            source.vol_env = env(source.vol_env)?;
                        }
                        self.sound_layers.push(layer);
                        self.sound_ids.push(id);
                        LayerRef::Sound(id)
                    }
                    LayerRef::Physics(_) | LayerRef::Raw(_) => {
                        anyhow::bail!("unsupported layer outside game group")
                    }
                };
            }
            self.groups.push(group);
        }
        self.envelopes.extend(src.envelopes);
        self.sound_tracks.extend(src.sound_tracks);
        let mut seen: BTreeSet<_> = self.other_settings.iter().cloned().collect();
        self.other_settings.extend(
            src.other_settings
                .into_iter()
                .filter(|s| seen.insert(s.clone())),
        );
        for (zone, params) in src.zone_tunings {
            self.zone_tunings.entry(zone).or_default().extend(params);
        }
        let settings = self.encode_settings_bytes();
        ensure!(
            settings.len() <= 1024 * 1024 && settings.iter().filter(|&&b| b == 0).count() <= 32768,
            "too many map settings"
        );
        self.sort_images()
    }
}

impl Document {
    /// Append the source's non-game groups and resources as one undoable edit.
    /// Build in a detached snapshot so errors leave this document unchanged.
    pub fn append_map(&mut self, source: Document) -> Result<MapArtSnapshot> {
        let mut merged = self.art_snapshot();
        merged.state.append(source.art)?;
        merged.dirty = true;
        Ok(self.swap_art_snapshot(merged))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use LayerPlacement::{Background, Foreground};

    #[test]
    fn append_remaps_resources_preserves_game_and_undo() -> Result<()> {
        let mut dst = Document::new(36, 16)?;
        dst.set_map_details(["Owner", "1", "", ""])?;
        dst.set_layer_cell(PhysicsLayer::Tele, 8, [26, 3, 0, 0, 0, 0])?;
        dst.add_external_image("zebra", 16, 16)?;
        dst.add_embedded_image("art", 1, 1, vec![1; 4])?;
        dst.add_quad_layer("Original", 0, Foreground)?;
        dst.add_quad(0, Quad::rect(10., 10., 12., 12.))?;
        dst.add_envelope("Existing", 3, false)?;
        dst.add_external_sound("bell")?;
        dst.art.other_settings.push("sv_show_others 1".into());
        dst.set_zone_tuning(2, "gravity", 0.1)?;
        let original = dst.encode()?;

        let mut src = Document::new(24, 12)?;
        src.set_map_details(["Other", "", "", ""])?;
        src.add_group_layer(0, Decoration::Quads)?;
        src.add_embedded_image("art", 1, 1, vec![2; 4])?;
        src.add_external_image("zebra", 16, 16)?;
        src.add_envelope("Position", 3, false)?;
        src.add_envelope("Volume", 1, true)?;
        src.add_envelope("Color", 4, true)?;
        src.add_tile_layer("Tiles", 24, 12, Background)?;
        src.set_tile_layer_style(0, [255; 4], 1, 2, 20, false)?;
        let layer = src.add_quad_layer("Copied", 0, Background)?;
        let mut quad = Quad::rect(100., 100., 10., 10.);
        quad.pos_env = 0;
        quad.color_env = 2;
        src.add_quad(layer, quad)?;
        src.add_external_sound("wind")?;
        src.add_sound_layer("Ambience", 0, Foreground)?;
        let mut sound = SoundSource::circle_px(80., 90., 100);
        sound.vol_env = 1;
        sound.pos_env = 0;
        src.add_sound_source(0, sound)?;
        src.art
            .other_settings
            .extend(["sv_show_others 1".into(), "sv_team 1".into()]);
        src.set_zone_tuning(2, "gravity", 0.25)?;
        let before = dst.append_map(Document::open(src.encode()?)?)?;
        assert_eq!(dst.zone_tuning_value(2, "gravity"), Some(0.25));
        let combined = dst.encode()?;
        let after = dst.swap_art_snapshot(before);
        assert_eq!(dst.encode()?, original);
        dst.swap_art_snapshot(after);
        assert_eq!(dst.encode()?, combined);
        let result = Document::open(combined)?;
        assert_eq!(result.map_details()[0], "Owner");
        assert_eq!(result.map().width, 36);
        assert_eq!(
            result.layer_cell(PhysicsLayer::Tele, 8),
            Some([26, 3, 0, 0, 0, 0])
        );
        assert_eq!(
            result
                .images()
                .iter()
                .map(|i| i.name.as_str())
                .collect::<Vec<_>>(),
            ["art", "art (1)", "zebra"]
        );
        assert_eq!(result.quad_layers().len(), 2);
        assert_eq!(result.quad_layers()[0].image, 2);
        assert_eq!(result.quad_layers()[1].image, 1);
        let quad = &result.quad_layers()[1].quads[0];
        assert_eq!((quad.pos_env, quad.color_env), (1, 3));
        let tiles = &result.tile_layers()[0];
        assert_eq!(
            (tiles.image, tiles.color_env, tiles.placement),
            (2, 3, Foreground)
        );
        let layer = &result.sound_layers()[0];
        assert_eq!(layer.sound_track, 1);
        assert_eq!((layer.sources[0].pos_env, layer.sources[0].vol_env), (1, 2));
        assert_eq!(result.art.other_settings, ["sv_show_others 1", "sv_team 1"]);
        Ok(())
    }

    #[test]
    fn append_failure_does_not_change_destination() -> Result<()> {
        let mut dst = Document::new(36, 16)?;
        let original = dst.encode()?;
        let mut source = Document::new(24, 12)?;
        source.add_external_image("grass", 16, 16)?;
        source.add_tile_layer("Bad", 24, 12, Foreground)?;
        source.art.tile_layers[0].image = 7;
        assert!(dst.append_map(source).is_err());
        assert!(dst.images().is_empty());
        assert_eq!(dst.encode()?, original);
        Ok(())
    }
}
