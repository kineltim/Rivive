//! Group-local layer slots refer to stable art IDs. The editor uses indices
//! into the typed arrays, which need not be in drawing order.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupLayer {
    Physics(PhysicsLayer),
    Tiles(usize),
    Quads(usize),
    Sounds(usize),
    Unknown,
}

#[derive(Debug, Clone, Copy)]
pub enum Decoration {
    Tiles,
    Quads,
    Sounds,
}

impl ArtState {
    pub(super) fn insert_at(
        &mut self,
        group: Option<usize>,
        placement: LayerPlacement,
        layer: LayerRef,
    ) {
        if let Some(g) = group {
            self.groups[g].layers.push(layer);
        } else {
            self.insert_layer_ref(placement, layer);
        }
    }

    fn resolve(&self, layer: &LayerRef) -> GroupLayer {
        match layer {
            LayerRef::Physics(p) => Some(GroupLayer::Physics(*p)),
            LayerRef::Tile(id) => self.tile_ids.binary_search(id).ok().map(GroupLayer::Tiles),
            LayerRef::Quad(id) => self.quad_ids.binary_search(id).ok().map(GroupLayer::Quads),
            LayerRef::Sound(id) => self
                .sound_ids
                .binary_search(id)
                .ok()
                .map(GroupLayer::Sounds),
            LayerRef::Raw(_) => None,
        }
        .unwrap_or(GroupLayer::Unknown)
    }

    fn refresh_placement(&mut self) {
        let mut placement = LayerPlacement::Background;
        for layer in self.groups.iter().flat_map(|g| &g.layers) {
            match self.resolve(layer) {
                GroupLayer::Physics(PhysicsLayer::Game) => placement = LayerPlacement::Foreground,
                GroupLayer::Tiles(i) => self.tile_layers[i].placement = placement,
                GroupLayer::Quads(i) => self.quad_layers[i].placement = placement,
                GroupLayer::Sounds(i) => self.sound_layers[i].placement = placement,
                _ => {}
            }
        }
    }
}

impl Document {
    // Physics strokes have their own history. An older art snapshot may
    // predate the first stroke that allocated a DDRace layer.
    pub(in crate::map::document) fn sync_group_physics(&mut self) {
        for &p in &self.allocated_layers {
            if self
                .art
                .groups
                .iter()
                .flat_map(|g| &g.layers)
                .any(|l| matches!(l, LayerRef::Physics(existing) if *existing == p))
            {
                continue;
            }
            if let Some(game) = self.art.groups.iter_mut().find(|g| g.is_game) {
                game.layers.push(LayerRef::Physics(p));
            }
        }
    }

    pub fn group_count(&self) -> usize {
        self.art.groups.len()
    }

    pub fn group_name(&self, group: usize) -> Option<String> {
        let g = self.art.groups.get(group)?;
        Some(if g.is_game {
            "Game".into()
        } else if g.meta[0] >= 3 {
            ints_to_str(&g.meta[12..])
        } else {
            String::new()
        })
    }

    pub fn group_layers(&self, group: usize) -> impl Iterator<Item = GroupLayer> + '_ {
        self.art
            .groups
            .get(group)
            .into_iter()
            .flat_map(|g| &g.layers)
            .map(|l| self.art.resolve(l))
    }

    pub fn add_group(&mut self, name: &str) -> Result<usize> {
        validate_name(name, 11)?;
        let index = self.group_count();
        ensure!(index < 1024, "too many groups");
        self.art.groups.push(GroupSlot {
            meta: default_group_meta(name),
            is_game: false,
            layers: vec![],
        });
        self.art_dirty = true;
        Ok(index)
    }

    pub fn remove_empty_group(&mut self, group: usize) -> Result<()> {
        let g = self.art.groups.get(group).context("invalid group")?;
        ensure!(!g.is_game && g.layers.is_empty(), "group is not empty");
        self.art.groups.remove(group);
        self.art_dirty = true;
        Ok(())
    }

    pub fn move_group(&mut self, from: usize, to: usize) -> Result<()> {
        ensure!(
            from < self.group_count() && to < self.group_count(),
            "invalid group"
        );
        let g = self.art.groups.remove(from);
        self.art.groups.insert(to, g);
        self.art.refresh_placement();
        self.art_dirty = true;
        Ok(())
    }

    pub fn add_group_layer(&mut self, group: usize, kind: Decoration) -> Result<usize> {
        let slot = self
            .art
            .groups
            .get(group)
            .context("invalid group")?
            .layers
            .len();
        ensure!(
            self.art
                .groups
                .iter()
                .map(|g| g.layers.len())
                .sum::<usize>()
                < 4096,
            "too many layers"
        );
        let placement = LayerPlacement::Foreground;
        match kind {
            Decoration::Tiles => self.add_tiles_at(
                "Tiles",
                self.map.width,
                self.map.height,
                placement,
                Some(group),
            )?,
            Decoration::Quads => self.add_quads_at("Quads", -1, placement, Some(group))?,
            Decoration::Sounds => self.add_sounds_at("Sounds", -1, placement, Some(group))?,
        };
        self.art.refresh_placement();
        Ok(slot)
    }

    /// `to` is the final (post-removal) group and slot.
    pub fn move_group_layer(&mut self, from: (usize, usize), to: (usize, usize)) -> Result<()> {
        let l = self
            .art
            .groups
            .get(from.0)
            .and_then(|g| g.layers.get(from.1))
            .context("invalid layer")?;
        ensure!(
            from.0 == to.0 || !matches!(l, LayerRef::Physics(_)),
            "physics layers stay in Game"
        );
        let len = self
            .art
            .groups
            .get(to.0)
            .context("invalid group")?
            .layers
            .len();
        ensure!(
            to.1 <= len - usize::from(from.0 == to.0),
            "invalid destination"
        );
        let layer = self.art.groups[from.0].layers.remove(from.1);
        self.art.groups[to.0].layers.insert(to.1, layer);
        self.art.refresh_placement();
        self.art_dirty = true;
        Ok(())
    }

    pub fn set_sound_layer_track(&mut self, layer: usize, track: i32) -> Result<()> {
        ensure!(
            track == -1 || (track as usize) < self.art.sound_tracks.len(),
            "invalid track"
        );
        self.art
            .sound_layers
            .get_mut(layer)
            .context("invalid sound layer")?
            .sound_track = track;
        self.art_dirty = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_physics_layer_survives_art_history_and_is_not_duplicated() -> Result<()> {
        let mut d = Document::new(36, 16)?;
        let before = d.art_snapshot();
        d.add_group("Empty")?;
        d.set_layer_cell(PhysicsLayer::Tele, 8, [26, 3, 0, 0, 0, 0])?;
        let after = d.swap_art_snapshot(before);
        assert_eq!(
            d.group_layers(0).last(),
            Some(GroupLayer::Physics(PhysicsLayer::Tele))
        );
        d.swap_art_snapshot(after);
        d.move_group_layer((0, 1), (0, 0))?;
        let reopened = Document::open(d.encode()?)?;
        assert_eq!(
            reopened.group_layers(0).collect::<Vec<_>>(),
            [
                GroupLayer::Physics(PhysicsLayer::Tele),
                GroupLayer::Physics(PhysicsLayer::Game)
            ]
        );
        assert_eq!(
            reopened.layer_cell(PhysicsLayer::Tele, 8),
            Some([26, 3, 0, 0, 0, 0])
        );
        Ok(())
    }

    #[test]
    fn group_order_and_layer_ids_survive_save() -> Result<()> {
        let mut d = Document::new(36, 16)?;
        let group = d.add_group("Scenery")?;
        d.add_group_layer(group, Decoration::Quads)?;
        d.add_group_layer(group, Decoration::Sounds)?;
        d.add_group_layer(group, Decoration::Tiles)?;
        d.move_group_layer((group, 1), (group, 0))?;
        d.move_group(group, 0)?;
        assert_eq!(d.sound_layers()[0].placement, LayerPlacement::Background);
        assert!(d.move_group_layer((1, 0), (0, 0)).is_err());
        assert!(d.move_group_layer((0, 0), (0, 3)).is_err());
        d.move_group_layer((0, 2), (1, 1))?;
        assert_eq!(d.tile_layers()[0].placement, LayerPlacement::Foreground);
        let d = Document::open(d.encode()?)?;
        assert_eq!(d.group_name(0).as_deref(), Some("Scenery"));
        assert_eq!(
            d.group_layers(0).collect::<Vec<_>>(),
            [GroupLayer::Sounds(0), GroupLayer::Quads(0)]
        );
        assert_eq!(d.group_layers(1).last(), Some(GroupLayer::Tiles(0)));
        Ok(())
    }
}
