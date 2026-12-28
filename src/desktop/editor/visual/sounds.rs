use super::*;
use SoundShape::*;

pub(super) struct Drag {
    resize: bool,
    start: Vec2,
    source: SoundSource,
}

fn position(s: SoundSource) -> Vec2 {
    vec2(s.x as f32, s.y as f32) / 1024.
}

fn handle(shape: SoundShape) -> Vec2 {
    match shape {
        Circle { radius } => vec2(radius as f32, 0.),
        Rectangle { width, height } => vec2(width as f32, height as f32) / 2048.,
    }
}

impl Drag {
    fn update(&mut self, original: SoundSource, at: Vec2) {
        let p = position(original);
        if self.resize {
            let delta = at - p;
            self.source.shape = match original.shape {
                Circle { .. } => Circle {
                    radius: (delta.length().round() as i32).max(1),
                },
                Rectangle { .. } => {
                    SoundShape::rect_px((delta.x.abs() * 2.).max(1.), (delta.y.abs() * 2.).max(1.))
                }
            };
        } else {
            let pos = (p + (at - self.start)) * 1024.;
            self.source.x = pos.x.round() as i32;
            self.source.y = pos.y.round() as i32;
        }
    }
}

impl Editor {
    pub(super) fn sound_input(
        &mut self,
        k: &Keys,
        m: Vec2,
        inside: bool,
        layer: usize,
    ) -> Result<()> {
        let at = self.world(m);
        let sources = &self.doc.sound_layers()[layer].sources;
        let i = self.visual.source;
        if let Some(drag) = self.visual.sound_drag.as_mut() {
            let Some(&original) = sources.get(i) else {
                self.visual.cancel();
                return Ok(());
            };
            if k.button_pressed(MouseButton::Right) {
                self.visual.cancel();
                return Ok(());
            }
            if drag.start != at {
                drag.update(original, at);
            } else {
                drag.source = original;
            }
            if !k.left_down() {
                let source = drag.source;
                self.visual.sound_drag = None;
                if source != original {
                    self.edit_art(|d| d.update_sound_source(layer, i, source))?;
                }
            }
            return Ok(());
        }
        if !inside || !(k.clicked() || k.button_pressed(MouseButton::Right)) {
            return Ok(());
        }
        let threshold = 10. / self.scale;
        let found = sources.iter().enumerate().rev().find_map(|(j, &s)| {
            let delta = at - position(s);
            let radius = handle(s.shape);
            let edge = match s.shape {
                Circle { .. } => (delta.length() - radius.x).abs(),
                Rectangle { .. } => (delta.abs() - radius).length(),
            };
            if delta.length() < threshold && delta.length() < edge {
                Some((j, false))
            } else if edge < threshold {
                Some((j, true))
            } else {
                None
            }
        });
        if let Some((j, resize)) = found {
            self.visual.source = j;
            if k.clicked() {
                self.visual.sound_drag = Some(Drag {
                    resize,
                    start: at,
                    source: sources[j],
                });
            } else {
                self.edit_art(|d| d.remove_sound_source(layer, j))?;
                self.visual.source = j.saturating_sub(1);
            }
        } else if k.clicked() {
            self.visual.source = self
                .edit_art(|d| d.add_sound_source(layer, SoundSource::circle_px(at.x, at.y, 128)))?;
        }
        Ok(())
    }

    pub(super) fn draw_sources(&self, c: &Canvas, layer: usize) {
        let v = self.view();
        c.menu_clip(Some(Rect::new(
            LEFT,
            TOP,
            self.width - LEFT,
            720. - TOP - BOTTOM,
        )));
        for (i, &s) in self.doc.sound_layers()[layer].sources.iter().enumerate() {
            let selected = i == self.visual.source;
            let s = if selected {
                self.visual.sound_drag.as_ref().map_or(s, |d| d.source)
            } else {
                s
            };
            let p = v.screen(position(s));
            let r = handle(s.shape) * v.scale;
            let color = if selected { MINT } else { WHITE };
            let line = |a: Vec2, b: Vec2| c.draw_line(a.x, a.y, b.x, b.y, 2., color);
            match s.shape {
                Circle { .. } => {
                    let mut a = p + r;
                    for j in 1..=64 {
                        let b = p + Vec2::from_angle(j as f32 * std::f32::consts::TAU / 64.) * r.x;
                        line(a, b);
                        a = b;
                    }
                }
                Rectangle { .. } => {
                    let d = vec2(r.x, -r.y);
                    line(p + r, p + d);
                    line(p + d, p - r);
                    line(p - r, p - d);
                    line(p - d, p + r);
                }
            }
            c.draw_circle(p.x, p.y, 8., INK);
            c.draw_circle(p.x, p.y, 6., color);
            c.draw_rectangle(p.x + r.x - 5., p.y + r.y - 5., 10., 10., PINK);
        }
        c.menu_clip(None);
    }

    pub(super) fn sound_controls(
        &mut self,
        c: &Canvas,
        k: &Keys,
        m: Vec2,
        locale: Locale,
        layer: usize,
    ) -> Result<()> {
        let tr = language(locale);
        let hit = |x, y, w, label: &str, on| button(k, c, Rect::new(x, y, w, 28.), label, m, on);
        let sounds = &self.doc.sound_layers()[layer];
        let tracks = self.doc.sound_tracks();
        let track = sounds.sound_track;
        let label = tracks
            .get(track as usize)
            .map_or(tr("No track", "Без дорожки"), |t| t.name.as_str());
        if hit(8., 431., 158., label, false) && !tracks.is_empty() {
            let next = if track < tracks.len() as i32 - 1 {
                track + 1
            } else {
                -1
            };
            self.edit_art(|d| d.set_sound_layer_track(layer, next))?;
            return Ok(());
        }
        if hit(8., 463., 158., "+ mapres/*.opus", false) {
            let mut names = vec![];
            for entry in fs::read_dir(directory()?.with_file_name("mapres"))? {
                let entry = entry?;
                let path = entry.path();
                if entry.file_type()?.is_file()
                    && path.extension().is_some_and(|e| e == "opus")
                    && let Some(name) = path.file_stem().and_then(|n| n.to_str())
                    && !tracks.iter().any(|t| t.name == name)
                {
                    names.push(name.to_owned());
                }
            }
            names.sort();
            let name = names.first().context("No new mapres/*.opus")?;
            self.edit_art(|d| {
                let id = d.add_external_sound(name)?;
                d.set_sound_layer_track(layer, id as i32)
            })?;
            return Ok(());
        }
        self.visual.source = self
            .visual
            .source
            .min(sounds.sources.len().saturating_sub(1));
        let i = self.visual.source;
        let Some(&original) = sounds.sources.get(i) else {
            return Ok(());
        };
        let mut s = original;
        let preview = self.visual.sound_drag.as_ref().map_or(s, |d| d.source);
        let label = match preview.shape {
            Circle { radius } => format!("R  {radius}"),
            Rectangle { width, height } => format!("{} × {}", width / 1024, height / 1024),
        };
        if hit(8., 495., 158., &label, false) {
            s.shape = match s.shape {
                Circle { radius } => SoundShape::rect_px(radius as f32 * 2., radius as f32 * 2.),
                Rectangle { width, .. } => Circle {
                    radius: (width / 2048).max(1),
                },
            };
        }
        if hit(8., 527., 77., tr("Loop", "Цикл"), s.repeat) {
            s.repeat ^= true;
        }
        if hit(89., 527., 77., tr("Pan", "Пан."), s.pan) {
            s.pan ^= true;
        }
        for (y, key, channels, idx) in [
            (559., "Vol", 1, &mut s.vol_env),
            (591., "XY", 3, &mut s.pos_env),
        ] {
            let label = format!(
                "{key}: {}",
                self.doc.envelopes().get(*idx as usize).map_or_else(
                    || "-".into(),
                    |e| format!("{} {}", idx.saturating_add(1), e.name)
                )
            );
            if hit(8., y, 158., &label, false) {
                *idx = self
                    .doc
                    .envelopes()
                    .iter()
                    .enumerate()
                    .find(|(j, e)| e.channels == channels && (*j as i32) > *idx)
                    .map_or(-1, |(j, _)| j as i32);
            }
        }
        if s != original {
            self.edit_art(|d| d.update_sound_source(layer, i, s))?;
        }
        Ok(())
    }
}
