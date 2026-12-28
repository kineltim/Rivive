//! The layer tree occupies the brush column. Sound and envelope handles
//! preview changes locally until the mouse is released.
use super::*;
use rivive::map::{Decoration, GroupLayer};
use rivive::{EnvPoint, SoundShape, SoundSource};
mod graph;
mod sounds;
#[cfg(test)]
mod tests;
mod tiles;

pub(super) const TOGGLE: Rect = Rect::new(8., 641., 158., 30.);
const ROWS: usize = 10;
const GRAPH: f32 = 490.;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Row {
    group: usize,
    slot: Option<usize>,
}

#[derive(Default)]
pub(super) struct Tool {
    pub active: bool,
    selected: Row,
    scroll: usize,
    drag: Option<Row>,
    graph: bool,
    env: usize,
    channel: usize,
    point: usize,
    point_drag: Option<graph::Drag>,
    source: usize,
    sound_drag: Option<sounds::Drag>,
    tiles: tiles::Brush,
}

impl Tool {
    pub fn close(&mut self) {
        self.active = false;
        self.cancel();
    }

    pub fn cancel(&mut self) -> bool {
        self.drag.take().is_some()
            | self.point_drag.take().is_some()
            | self.sound_drag.take().is_some()
            | self.tiles.cancel()
    }

    pub fn on_graph(&self, mouse: Vec2) -> bool {
        self.active && self.graph && mouse.y >= GRAPH
    }

    pub fn hint(&self, locale: Locale) -> &'static str {
        let tr = language(locale);
        if self.graph {
            tr(
                "Click to add a point   Drag to change time and value   RMB to delete",
                "Клик: добавить точку   Перетаскивание: время и значение   ПКМ: удалить",
            )
        } else {
            tr(
                "Drag rows to reorder   Sounds: click to place, drag center or edge, RMB to delete",
                "Перетащите строку   Звук: клик для создания, тяните за центр или край, ПКМ для удаления",
            )
        }
    }
}

impl Editor {
    pub(super) fn toggle_tree(&mut self) {
        self.commit();
        self.drag = None;
        self.stamp = None;
        self.quads.clear();
        self.quads.active = false;
        self.status.clear();
        if self.visual.active {
            self.visual.close();
        } else {
            self.visual.active = true;
        }
    }

    fn tree_layer(&self) -> Option<GroupLayer> {
        let row = self.visual.selected;
        self.doc.group_layers(row.group).nth(row.slot?)
    }

    pub(super) fn visual_input(&mut self, k: &Keys, m: Vec2, inside: bool) {
        if k.clicked() {
            self.status.clear();
        }
        if k.pressed(KeyCode::Escape) || !k.focused {
            return;
        }
        let graph = self.visual.on_graph(m);
        let result = if self.visual.point_drag.is_some()
            || graph && inside && self.visual.sound_drag.is_none() && !self.visual.tiles.drawing()
        {
            self.graph_input(k, m)
        } else if let Some(GroupLayer::Sounds(layer)) = self.tree_layer() {
            self.sound_input(k, m, inside && !graph, layer)
        } else if let Some(GroupLayer::Tiles(layer)) = self.tree_layer() {
            self.decoration_input(k, m, inside && !graph, layer)
        } else {
            Ok(())
        };
        if let Err(e) = result {
            self.status = e.to_string();
        }
    }

    pub(super) fn draw_visual(&self, c: &Canvas, locale: Locale) {
        if let Some(GroupLayer::Sounds(layer)) = self.tree_layer() {
            self.draw_sources(c, layer);
        } else if let Some(GroupLayer::Tiles(layer)) = self.tree_layer() {
            self.draw_decoration(c, layer);
        }
        if self.visual.graph {
            self.draw_graph(c, locale);
        }
    }

    fn move_row(&mut self, from: Row, target: Row) -> Result<()> {
        if from == target {
            return Ok(());
        }
        let to = if let Some(slot) = from.slot {
            let dest = target.slot.unwrap_or_else(|| {
                self.doc
                    .group_layers(target.group)
                    .count()
                    .saturating_sub(usize::from(from.group == target.group))
            });
            if from.group == target.group && slot == dest {
                return Ok(());
            }
            self.edit_art(|d| d.move_group_layer((from.group, slot), (target.group, dest)))?;
            Row {
                group: target.group,
                slot: Some(dest),
            }
        } else {
            if from.group == target.group {
                return Ok(());
            }
            self.edit_art(|d| d.move_group(from.group, target.group))?;
            Row {
                group: target.group,
                slot: None,
            }
        };
        self.visual.selected = to;
        Ok(())
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows = vec![];
        for group in 0..self.doc.group_count() {
            rows.push(Row { group, slot: None });
            rows.extend(
                self.doc
                    .group_layers(group)
                    .enumerate()
                    .map(|(slot, _)| Row {
                        group,
                        slot: Some(slot),
                    }),
            );
        }
        rows
    }

    fn row_label(&self, row: Row, locale: Locale) -> String {
        let tr = language(locale);
        let Some(slot) = row.slot else {
            return format!(
                "{}: {}",
                row.group,
                self.doc.group_name(row.group).unwrap_or_default()
            );
        };
        let (kind, name) = match self.doc.group_layers(row.group).nth(slot) {
            Some(GroupLayer::Physics(p)) => ("P", layers::title(p, locale)),
            Some(GroupLayer::Tiles(i)) => ("T", self.doc.tile_layers()[i].name.as_str()),
            Some(GroupLayer::Quads(i)) => ("Q", self.doc.quad_layers()[i].name.as_str()),
            Some(GroupLayer::Sounds(i)) => ("S", self.doc.sound_layers()[i].name.as_str()),
            _ => ("?", tr("Unknown", "Неизвестно")),
        };
        format!("{kind}  {name}")
    }

    pub(super) fn tree_panel(
        &mut self,
        c: &Canvas,
        k: &Keys,
        m: Vec2,
        locale: Locale,
    ) -> Result<()> {
        let tr = language(locale);
        let rows = self.rows();
        let selected = self.visual.selected;
        if !rows.contains(&selected) {
            self.visual.selected = Row {
                group: selected.group.min(self.doc.group_count().saturating_sub(1)),
                slot: None,
            };
        }
        let selected = self.visual.selected;
        let group = selected.group;
        let hit = |x, y, w, label: &str, on| button(k, c, Rect::new(x, y, w, 28.), label, m, on);
        if button(
            k,
            c,
            Rect::new(8., 69., 115., 37.),
            tr("Envelopes", "Огибающие"),
            m,
            self.visual.graph,
        ) {
            self.visual.graph ^= true;
            self.visual.cancel();
        }
        let max = rows.len().saturating_sub(ROWS);
        if Rect::new(0., 110., LEFT, 250.).contains(m) && k.wheel != 0. {
            self.visual.scroll = self
                .visual
                .scroll
                .saturating_add_signed(-k.wheel.signum() as isize);
        }
        self.visual.scroll = self.visual.scroll.min(max);
        let mut hover = None;
        for (i, &row) in rows.iter().skip(self.visual.scroll).take(ROWS).enumerate() {
            let x = if row.slot.is_some() { 22. } else { 7. };
            let r = Rect::new(x, 110. + i as f32 * 25., 164. - x, 23.);
            let hot = r.contains(m);
            let bg = if hot && self.visual.drag.is_some() {
                Color::from_hex(0x456880)
            } else if row == selected {
                Color::from_hex(0x840000)
            } else {
                WHITE.with_alpha(if hot {
                    0.35
                } else if row.slot.is_none() {
                    0.22
                } else {
                    0.1
                })
            };
            c.rounded(r, 3., bg);
            c.outlined(
                &fit(c, &self.row_label(row, locale), r.w - 8., 14),
                x + 4.,
                r.y + 16.,
                14,
                WHITE,
            );
            if hot {
                hover = Some(row);
                if k.clicked() {
                    self.visual.selected = row;
                    self.visual.source = 0;
                    self.visual.drag = Some(row);
                }
            }
        }
        if max > 0 {
            let h = 250. * ROWS as f32 / rows.len() as f32;
            c.draw_rectangle(
                167.,
                110. + (250. - h) * self.visual.scroll as f32 / max as f32,
                4.,
                h,
                MUTED,
            );
        }
        if !k.left_down()
            && let Some(from) = self.visual.drag.take()
            && let Some(to) = hover
        {
            self.move_row(from, to)?;
            return Ok(());
        }
        if hit(8., 364., 103., tr("+ Group", "+ Группа"), false) {
            let name = format!("Group {}", self.doc.group_count());
            let group = self.edit_art(|d| d.add_group(&name))?;
            self.visual.selected = Row { group, slot: None };
            self.visual.scroll = rows.len().saturating_add(1).saturating_sub(ROWS);
            return Ok(());
        }
        if hit(115., 364., 51., tr("Del", "Уд."), false) {
            let layer = self.tree_layer();
            self.edit_art(|d| {
                match layer {
                    Some(GroupLayer::Tiles(i)) => {
                        d.remove_tile_layer(i)?;
                    }
                    Some(GroupLayer::Quads(i)) => {
                        d.remove_quad_layer(i)?;
                    }
                    Some(GroupLayer::Sounds(i)) => {
                        d.remove_sound_layer(i)?;
                    }
                    None => d.remove_empty_group(group)?,
                    _ => bail!("Protected layer"),
                }
                Ok(())
            })?;
            self.visual.selected.slot = None;
            return Ok(());
        }
        for (x, w, label, kind) in [
            (8., 49., "+ T", Decoration::Tiles),
            (62., 49., "+ Q", Decoration::Quads),
            (115., 51., "+ S", Decoration::Sounds),
        ] {
            if hit(x, 396., w, label, false) {
                let slot = self.edit_art(|d| d.add_group_layer(group, kind))?;
                self.visual.selected = Row {
                    group,
                    slot: Some(slot),
                };
                self.visual.source = 0;
                let index = rows.iter().take_while(|r| r.group <= group).count();
                self.visual.scroll = self.visual.scroll.max((index + 1).saturating_sub(ROWS));
                return Ok(());
            }
        }
        if self.visual.graph {
            return self.graph_controls(c, k, m, locale);
        }
        match self.tree_layer() {
            Some(GroupLayer::Sounds(i)) => self.sound_controls(c, k, m, locale, i)?,
            Some(GroupLayer::Tiles(i)) => self.decoration_controls(c, k, m, locale, i)?,
            Some(GroupLayer::Quads(i)) => {
                if hit(8., 433., 158., tr("Edit quads", "Править квады"), false) {
                    self.quads.layer = i;
                    self.quads.active = true;
                    self.visual.close();
                }
            }
            Some(GroupLayer::Physics(p)) => {
                if hit(8., 433., 158., tr("Edit tiles", "Править тайлы"), false) {
                    self.select_layer(p);
                    self.visual.close();
                }
            }
            _ => {
                for (i, label) in [
                    tr("T   Tiles", "T   Тайлы"),
                    tr("Q   Quads", "Q   Квады"),
                    tr("S   Sounds", "S   Звуки"),
                ]
                .iter()
                .enumerate()
                {
                    text(c, label, 14., 452. + i as f32 * 24., 15, MUTED);
                }
            }
        }
        Ok(())
    }
}
