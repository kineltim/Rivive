use super::*;

// Keep one pending stroke, independent of the physics brush and its flags.
type TileStroke = BTreeMap<(usize, usize), [u8; 2]>;

#[derive(Default)]
pub(super) struct Brush {
    id: u8,
    stroke: Option<(MouseButton, TileStroke)>,
}

impl Brush {
    pub fn drawing(&self) -> bool {
        self.stroke.is_some()
    }

    pub fn cancel(&mut self) -> bool {
        self.stroke.take().is_some()
    }
}

impl Editor {
    pub(super) fn decoration_input(
        &mut self,
        k: &Keys,
        m: Vec2,
        inside: bool,
        layer: usize,
    ) -> Result<()> {
        let p = (self.world(m) / 32.).floor().as_ivec2();
        let cell = (p.x as usize, p.y as usize);
        let brush = &mut self.visual.tiles;
        if inside && brush.stroke.is_none() {
            if k.clicked() {
                brush.stroke = Some((MouseButton::Left, BTreeMap::new()));
            } else if k.button_pressed(MouseButton::Right) {
                brush.stroke = Some((MouseButton::Right, BTreeMap::new()));
            }
        }
        if let Some((button, tiles)) = &mut brush.stroke {
            if inside && let Some(old) = self.doc.tile_layer_tile(layer, cell.0, cell.1) {
                let id = if *button == MouseButton::Left {
                    brush.id.max(1)
                } else {
                    0
                };
                if old[0] != id {
                    tiles.insert(cell, [id, 0]);
                }
            }
            if !k.button_down(*button) {
                let (_, tiles) = brush.stroke.take().unwrap();
                if !tiles.is_empty() {
                    self.edit_art(|d| {
                        for ((x, y), tile) in tiles {
                            d.set_tile_layer_tile(layer, x, y, tile)?;
                        }
                        Ok(())
                    })?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn draw_decoration(&self, c: &Canvas, layer: usize) {
        let v = self.view();
        let l = &self.doc.tile_layers()[layer];
        let (cols, rows) = v.tiles();
        let size = 32. * v.scale;
        if size < 4. {
            return;
        }
        c.menu_clip(Some(Rect::new(
            LEFT,
            TOP,
            self.width - LEFT,
            720. - TOP - BOTTOM,
        )));
        for y in (*rows.start()).max(0)..=(*rows.end()).min(l.height as i32 - 1) {
            for x in (*cols.start()).max(0)..=(*cols.end()).min(l.width as i32 - 1) {
                let cell = (x as usize, y as usize);
                let tile = self
                    .visual
                    .tiles
                    .stroke
                    .as_ref()
                    .and_then(|(_, tiles)| tiles.get(&cell))
                    .unwrap_or(&l.tiles[cell.1 * l.width + cell.0]);
                if tile[0] == 0 {
                    continue;
                }
                let p = v.screen(vec2(x as f32, y as f32) * 32.);
                c.draw_rectangle(
                    p.x,
                    p.y,
                    size - 1.,
                    size - 1.,
                    Color(l.color.map(|n| f32::from(n) / 255.)).with_alpha(0.7),
                );
                if size >= 20. {
                    center(
                        c,
                        &tile[0].to_string(),
                        p.x + size / 2.,
                        p.y + size / 2. + 4.,
                        12,
                        INK,
                    );
                }
            }
        }
        c.menu_clip(None);
    }

    pub(super) fn decoration_controls(
        &mut self,
        c: &Canvas,
        k: &Keys,
        m: Vec2,
        locale: Locale,
        layer: usize,
    ) -> Result<()> {
        let tr = language(locale);
        let hit = |x, y, w, label: &str| button(k, c, Rect::new(x, y, w, 28.), label, m, false);
        let id = &mut self.visual.tiles.id;
        *id = (*id).max(1);
        if hit(8., 433., 35., "−") {
            *id = if *id == 1 { 255 } else { *id - 1 };
        }
        if hit(131., 433., 35., "+") {
            *id = id.wrapping_add(1).max(1);
        }
        center(c, &format!("ID {id}"), 87., 453., 15, WHITE);
        let l = &self.doc.tile_layers()[layer];
        let mut image = l.image;
        let mut env = l.color_env;
        let images = self.doc.images();
        let label = images
            .get(image as usize)
            .map_or(tr("No image", "Без рисунка"), |img| {
                img.name.as_str()
            });
        if hit(8., 468., 158., label) {
            image = if image < images.len() as i32 - 1 {
                image + 1
            } else {
                -1
            };
        }
        let label = format!("{}: {}", tr("Color", "Цвет"), env.saturating_add(1));
        if hit(8., 503., 158., &label) {
            env = self
                .doc
                .envelopes()
                .iter()
                .enumerate()
                .find(|(j, e)| e.channels == 4 && (*j as i32) > env)
                .map_or(-1, |(j, _)| j as i32);
        }
        if (image, env) != (l.image, l.color_env) {
            let (color, offset, detail) = (l.color, l.color_env_offset, l.detail);
            self.edit_art(|d| d.set_tile_layer_style(layer, color, image, env, offset, detail))?;
        }
        text(c, tr("LMB: paint", "ЛКМ: рисовать"), 12., 566., 14, MUTED);
        text(c, tr("RMB: erase", "ПКМ: стереть"), 12., 591., 14, MUTED);
        Ok(())
    }
}
