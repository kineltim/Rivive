//! Edit quad geometry in the layer's local coordinates. Keep the drag preview
//! separate from the document so cancel and autosave never see partial edits.
use super::*;
use rivive::{ImageData, LayerPlacement, MapImage, Quad};
use std::collections::BTreeSet;

pub(super) const TOGGLE: Rect = Rect::new(129., 69., 37., 37.);
const RED: Color = Color::from_hex(0xff4242);
const CYAN: Color = Color::from_hex(0x00ffff);

#[derive(Default)]
pub(super) struct Tool {
    pub active: bool,
    pub(super) layer: usize,
    selected: BTreeSet<usize>,
    drag: Option<Drag>,
    texture: Option<(i32, Option<Texture>)>,
}

fn texture(c: &Canvas, img: &MapImage) -> Option<Texture> {
    match &img.data {
        ImageData::Embedded(data)
            if (1..=8192).contains(&img.width)
                && (1..=8192).contains(&img.height)
                && data.len() == img.width as usize * img.height as usize * 4 =>
        {
            Some(c.gpu.texture(img.width, img.height, Some(data), true))
        }
        ImageData::External => {
            let (_, png) = assets::MAPRES.iter().find(|(key, _)| *key == img.name)?;
            let rgba = image::load_from_memory_with_format(png, image::ImageFormat::Png)
                .ok()?
                .into_rgba8();
            Some(
                c.gpu
                    .texture(rgba.width(), rgba.height(), Some(&rgba), true),
            )
        }
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Handle {
    Rotate(f64),
    All,
    Pivot,
    Corner(usize),
}

struct Drag {
    start: Vec2,
    index: usize,
    handle: Handle,
    shift: bool,
    moving: bool,
    delta: [i64; 2],
    guides: [Option<i32>; 2],
}

fn world(p: [i32; 2]) -> Vec2 {
    Vec2::from(p.map(|v| v as f32)) / 1024.
}

fn bounds(points: impl Iterator<Item = [i32; 2]>) -> [[i32; 2]; 3] {
    let mut lo = [i32::MAX; 2];
    let mut hi = [i32::MIN; 2];
    for p in points {
        for axis in 0..2 {
            lo[axis] = lo[axis].min(p[axis]);
            hi[axis] = hi[axis].max(p[axis]);
        }
    }
    [lo, hi, std::array::from_fn(|i| lo[i].midpoint(hi[i]))]
}

impl Drag {
    fn preview(&self, mut q: Quad) -> Quad {
        let shift = |p: &mut [i32; 2]| {
            for (v, d) in p.iter_mut().zip(self.delta) {
                *v = (i64::from(*v) + d).clamp(i32::MIN.into(), i32::MAX.into()) as i32;
            }
        };
        match self.handle {
            Handle::Rotate(angle) => {
                let (s, c) = angle.sin_cos();
                let [x, y] = q.pivot.map(f64::from);
                for p in &mut q.points {
                    let (dx, dy) = (f64::from(p[0]) - x, f64::from(p[1]) - y);
                    *p = [
                        (x + c * dx - s * dy).round() as i32,
                        (y + s * dx + c * dy).round() as i32,
                    ];
                }
            }
            Handle::All => {
                for p in &mut q.points {
                    shift(p)
                }
                shift(&mut q.pivot);
            }
            Handle::Pivot => shift(&mut q.pivot),
            Handle::Corner(i) => shift(&mut q.points[i]),
        }
        q
    }
    fn update(
        &mut self,
        offset: Vec2,
        scale: f32,
        quads: &[Quad],
        selection: &BTreeSet<usize>,
        align: bool,
    ) {
        self.delta = (offset * 1024.).round().to_array().map(|x| x as i64);
        self.guides = [None; 2];
        if !align {
            return;
        }
        let selected = selection.iter().map(|&i| &quads[i]);
        let anchors: Vec<_> = match self.handle {
            Handle::Rotate(_) => return,
            Handle::All => bounds(selected.flat_map(|q| q.points))
                .into_iter()
                .chain([quads[self.index].pivot])
                .collect(),
            Handle::Pivot => vec![quads[self.index].pivot],
            Handle::Corner(i) => vec![quads[self.index].points[i]],
        };
        let limit = (1024. * (10. / scale).max(5.)) as i64;
        let mut best = [limit + 1; 2];
        for (index, q) in quads.iter().enumerate() {
            let own = selection.contains(&index);
            if own && matches!(self.handle, Handle::All) {
                continue;
            }
            let center = bounds(q.points.into_iter())[2];
            for (j, p) in q.points.into_iter().chain([q.pivot, center]).enumerate() {
                if own
                    && (j == 5
                        || matches!(self.handle,Handle::Corner(i) if i==j)
                        || j == 4 && matches!(self.handle, Handle::Pivot))
                {
                    continue;
                }
                for a in &anchors {
                    for axis in 0..2 {
                        let d = i64::from(p[axis]) - i64::from(a[axis]) - self.delta[axis];
                        if d.abs() < best[axis].abs() {
                            best[axis] = d;
                            self.guides[axis] = Some(p[axis]);
                        }
                    }
                }
            }
        }
        for (axis, d) in best.into_iter().enumerate() {
            if self.guides[axis].is_some() {
                self.delta[axis] += d;
            }
        }
    }
}

impl Tool {
    pub fn clear(&mut self) {
        self.texture = None;
        self.selected.clear();
        self.cancel();
    }
    pub fn cancel(&mut self) -> bool {
        self.drag.take().is_some()
    }
}

impl Editor {
    fn new_quad(&mut self, at: Vec2) -> Result<()> {
        let layer = self.quads.layer;
        let index = self.edit_art(|doc| {
            if doc.quad_layers().is_empty() {
                doc.add_quad_layer("Quads", -1, LayerPlacement::Foreground)?;
            }
            doc.add_quad(layer, Quad::rect(at.x - 32., at.y - 32., 64., 64.))
        })?;
        self.quads.clear();
        self.quads.selected.insert(index);
        Ok(())
    }

    fn delete_quads(&mut self) -> Result<()> {
        if self.quads.selected.is_empty() {
            return Ok(());
        }
        let layer = self.quads.layer;
        let indices = self.quads.selected.clone();
        self.edit_art(|doc| {
            for i in indices.into_iter().rev() {
                doc.remove_quad(layer, i)?;
            }
            Ok(())
        })?;
        self.quads.clear();
        Ok(())
    }

    pub(super) fn quad_input(
        &mut self,
        k: &Keys,
        mouse: Vec2,
        inside: bool,
        opts: &settings::Options,
    ) -> Result<()> {
        let layers = self.doc.quad_layers();
        self.quads.layer = self.quads.layer.min(layers.len().saturating_sub(1));
        let layer = self.quads.layer;
        if self
            .quads
            .selected
            .last()
            .is_some_and(|&i| layers.get(layer).is_none_or(|l| i >= l.quads.len()))
        {
            self.quads.clear();
        }
        if k.pressed(KeyCode::Escape) || k.button_pressed(MouseButton::Right) || self.pan.is_some()
        {
            if !k.pressed(KeyCode::Escape) {
                self.quads.cancel();
            }
            return Ok(());
        }
        if self.quads.drag.is_none() {
            if k.pressed(KeyCode::Insert) {
                return self.new_quad(if inside {
                    self.world(mouse)
                } else {
                    self.center
                });
            }
            if k.pressed(KeyCode::Delete) {
                return self.delete_quads();
            }
            if k.pressed(KeyCode::Tab) && !layers.is_empty() {
                self.quads.layer = (layer
                    + if k.shift_pressed(KeyCode::Tab) {
                        layers.len() - 1
                    } else {
                        1
                    })
                    % layers.len();
                self.quads.clear();
                return Ok(());
            }
        }
        let Some(l) = layers.get(layer) else {
            return Ok(());
        };
        let quads = &l.quads;
        let v = self.view();
        if self.quads.drag.is_none()
            && k.pressed(KeyCode::KeyR)
            && let Some(&index) = self.quads.selected.first()
        {
            self.quads.drag = Some(Drag {
                start: mouse,
                index,
                shift: false,
                handle: Handle::Rotate(0.),
                moving: true,
                delta: [0; 2],
                guides: [None; 2],
            });
        }
        if inside && k.clicked() && self.quads.drag.is_none() {
            let shift = k.down(KeyCode::ShiftLeft) || k.down(KeyCode::ShiftRight);
            let mut nearest = 81.;
            let mut hit = None;
            for (index, q) in quads.iter().enumerate() {
                for (j, p) in q.points.into_iter().chain([q.pivot]).enumerate() {
                    let d = v.screen(world(p)).distance_squared(mouse);
                    if d <= nearest {
                        nearest = d;
                        hit = Some((index, j));
                    }
                }
            }
            let Some((index, j)) = hit else {
                self.quads.clear();
                return Ok(());
            };
            self.quads.drag = Some(Drag {
                start: mouse,
                index,
                shift,
                handle: if j < 4 {
                    Handle::Corner(j)
                } else if shift {
                    Handle::Pivot
                } else {
                    Handle::All
                },
                moving: false,
                delta: [0; 2],
                guides: [None; 2],
            });
        }
        let Some(drag) = &mut self.quads.drag else {
            return Ok(());
        };
        let selected = &mut self.quads.selected;
        let distance = mouse - drag.start;
        if !drag.moving && distance.length_squared() > 20. {
            drag.moving = true;
            if !selected.contains(&drag.index) {
                selected.clear();
                selected.insert(drag.index);
            }
        }
        let rotating = matches!(drag.handle, Handle::Rotate(_));
        if let Handle::Rotate(angle) = &mut drag.handle {
            let slow = k.down(KeyCode::ShiftLeft) || k.down(KeyCode::ShiftRight);
            *angle += f64::from(distance.x) * if slow { 0.0001 } else { 0.002 };
            drag.start = mouse;
        } else if drag.moving {
            drag.update(
                distance / v.scale,
                v.scale,
                quads,
                selected,
                opts.ed_align_quads != 0,
            );
        }
        let finished = if rotating {
            k.clicked()
        } else {
            !k.left_down()
        };
        if finished {
            let drag = self.quads.drag.take().unwrap();
            if !drag.moving {
                if !drag.shift {
                    selected.clear();
                }
                if !selected.insert(drag.index) {
                    selected.remove(&drag.index);
                }
            } else if drag.delta != [0; 2] || rotating {
                let edits: Vec<_> = selected
                    .iter()
                    .map(|&i| (i, drag.preview(quads[i])))
                    .filter(|(i, q)| *q != quads[*i])
                    .collect();
                if edits.is_empty() {
                    return Ok(());
                }
                self.edit_art(|doc| {
                    for (i, q) in edits {
                        doc.update_quad(layer, i, q)?;
                    }
                    Ok(())
                })?;
            }
        }
        Ok(())
    }

    pub(super) fn draw_quads(&mut self, c: &Canvas, opts: &settings::Options) {
        let Some(layer) = self.doc.quad_layers().get(self.quads.layer) else {
            return;
        };
        let v = self.view();
        if self
            .quads
            .texture
            .as_ref()
            .is_none_or(|(id, _)| *id != layer.image)
        {
            let tex = self
                .doc
                .images()
                .get(layer.image as usize)
                .and_then(|img| texture(c, img));
            self.quads.texture = Some((layer.image, tex));
        }
        let tex = self
            .quads
            .texture
            .as_ref()
            .and_then(|(_, tex)| tex.as_ref());
        let screen = |p| v.screen(world(p));
        let rect = Rect::new(LEFT, TOP, self.width - LEFT, 720. - TOP - BOTTOM);
        c.menu_clip(Some(rect));
        let mut corners = Vec::new();
        for (i, &q) in layer.quads.iter().enumerate() {
            let selected = self.quads.selected.contains(&i);
            let q = if selected {
                let preview = self.quads.drag.as_ref().map_or(q, |d| d.preview(q));
                if opts.ed_show_quads_rect != 0 {
                    corners.extend(preview.points);
                }
                preview
            } else {
                q
            };
            let p = q.points.map(screen);
            let pivot = screen(q.pivot);
            if !rect.contains(pivot)
                && (p.iter().all(|pt| pt.x < LEFT - 6.)
                    || p.iter().all(|pt| pt.x > self.width + 6.)
                    || p.iter().all(|pt| pt.y < TOP - 6.)
                    || p.iter().all(|pt| pt.y > 726. - BOTTOM))
            {
                continue;
            }
            let colors = q.colors.map(|rgba| {
                let mut tint = rgba.map(|v| v as f32 / 255.);
                if tex.is_none() {
                    tint[3] *= 0.45;
                }
                Color(tint)
            });
            c.quad(tex, p, q.uv.map(world), colors, None);
            for pt in p {
                c.draw_rectangle(
                    pt.x - 3.,
                    pt.y - 3.,
                    6.,
                    6.,
                    if selected { CYAN } else { RED },
                );
            }
            c.draw_rectangle(pivot.x - 5., pivot.y - 5., 10., 10., BLACK);
            c.draw_rectangle(
                pivot.x - 3.,
                pivot.y - 3.,
                6.,
                6.,
                if selected { CYAN } else { WHITE },
            );
        }
        if !corners.is_empty() {
            let [a, b, _] = bounds(corners.into_iter()).map(screen);
            for x in [a.x, b.x] {
                c.draw_line(x, a.y, x, b.y, 1., CYAN);
            }
            for y in [a.y, b.y] {
                c.draw_line(a.x, y, b.x, y, 1., CYAN);
            }
        }
        if let Some(d) = &self.quads.drag {
            if let Some(x) = d.guides[0] {
                let x = screen([x, 0]).x;
                c.draw_line(x, TOP, x, 720. - BOTTOM, 1., RED);
            }
            if let Some(y) = d.guides[1] {
                let y = screen([0, y]).y;
                c.draw_line(LEFT, y, self.width, y, 1., RED);
            }
        }
        c.menu_clip(None);
    }

    pub(super) fn quad_panel(
        &mut self,
        c: &Canvas,
        k: &Keys,
        m: Vec2,
        locale: crate::desktop::Locale,
        enabled: bool,
        opts: &mut settings::Options,
    ) {
        let tr = language(locale);
        let layer = self.quads.layer;
        let layers = self.doc.quad_layers();
        let title = layers
            .get(layer)
            .map_or(tr("Quads", "Квады"), |l| l.name.as_str());
        let next = button(
            k,
            c,
            Rect::new(8., 69., 115., 37.),
            &fit(c, title, 99., 16),
            m,
            false,
        );
        let label = format!(
            "{} {}/{}",
            tr("Layer", "Слой"),
            usize::from(!layers.is_empty()) + layer,
            layers.len()
        );
        text(c, &label, 12., 132., 16, MUTED);
        let row = |i: f32, label: &str, on| {
            button(k, c, Rect::new(8., 146. + i * 42., 158., 36.), label, m, on)
        };
        let add = row(0., tr("Add quad", "Добавить квад"), false);
        let remove = row(1., tr("Delete", "Удалить"), false);
        let align = row(2., tr("Align quads", "Привязка"), opts.ed_align_quads != 0);
        let bounds = row(
            3.,
            tr("Show bounds", "Границы"),
            opts.ed_show_quads_rect != 0,
        );
        let create = row(4., tr("New layer", "Новый слой"), false);
        for (i, on) in [(2, opts.ed_align_quads), (3, opts.ed_show_quads_rect)] {
            if on != 0 {
                c.draw_rectangle(11., 155. + 42. * i as f32, 3., 18., CYAN);
            }
        }
        let count = format!(
            "{}: {}",
            tr("Selected", "Выбрано"),
            self.quads.selected.len()
        );
        text(c, &count, 12., 383., 16, MUTED);
        let style = layers.get(layer).map(|l| (l.image, l.detail));
        let mut cycle = false;
        let mut detail = false;
        if let Some((id, on)) = style {
            text(c, tr("Image", "Изображение"), 12., 414., 16, MUTED);
            let name = self
                .doc
                .images()
                .get(id as usize)
                .map_or(tr("None", "Нет"), |img| img.name.as_str());
            cycle = button(
                k,
                c,
                Rect::new(8., 423., 158., 36.),
                &fit(c, name, 130., 18),
                m,
                false,
            );
            detail = button(
                k,
                c,
                Rect::new(8., 465., 158., 36.),
                tr("Detail", "Детали"),
                m,
                on,
            );
            text(c, tr("R  Rotate", "R  Поворот"), 12., 536., 16, MUTED);
            text(c, tr("Tab  Layer", "Tab  Слой"), 12., 563., 16, MUTED);
        }
        if !enabled || self.quads.drag.is_some() {
            return;
        }
        let result = if next && !layers.is_empty() {
            self.quads.layer = (layer + 1) % layers.len();
            self.quads.clear();
            Ok(())
        } else if (cycle || detail)
            && let Some((id, on)) = style
        {
            let next = if cycle {
                (id + 2).rem_euclid(self.doc.images().len() as i32 + 1) - 1
            } else {
                id
            };
            if next == id && !detail {
                return;
            }
            self.edit_art(|doc| doc.set_quad_layer_style(layer, next, on ^ detail))
        } else if create {
            self.edit_art(|doc| doc.add_quad_layer("Quads", -1, LayerPlacement::Foreground))
                .map(|i| {
                    self.quads.clear();
                    self.quads.layer = i;
                })
        } else if add {
            self.new_quad(self.center)
        } else if remove {
            self.delete_quads()
        } else {
            if align {
                opts.ed_align_quads ^= 1;
            }
            if bounds {
                opts.ed_show_quads_rect ^= 1;
            }
            Ok(())
        };
        if let Err(e) = result {
            self.status = e.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::event::{DeviceId, ElementState, WindowEvent};

    fn left(keys: &mut Keys, state: ElementState) {
        keys.event(&WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            button: MouseButton::Left,
            state,
        });
    }

    #[test]
    fn group_snap_is_one_edit_and_preserves_quad_data() -> Result<()> {
        let mut e = Editor::new(Document::new(36, 16)?, "Quad".into(), None);
        for x in [128., 256., 512.] {
            e.new_quad(vec2(x, 128.))?;
        }
        e.quads.selected = BTreeSet::from([0, 1]);
        let mut k = Keys::new(vec2(1024., 720.));
        k.focused = true;
        let options = settings::Options::default();
        let start = e.view().screen(vec2(128., 128.));
        let end = e.view().screen(vec2(317., 133.));
        let before = e.doc.quad_layers()[0].quads.clone();
        left(&mut k, ElementState::Pressed);
        e.quad_input(&k, start, true, &options)?;
        k.finish();
        e.quad_input(&k, end, true, &options)?;
        assert_eq!(e.doc.quad_layers()[0].quads, before);
        assert_eq!(
            e.quads.drag.as_ref().unwrap().guides,
            [Some(480 * 1024), Some(96 * 1024)]
        );
        left(&mut k, ElementState::Released);
        e.quad_input(&k, end, true, &options)?;
        let after = e.doc.quad_layers()[0].quads.clone();
        assert_eq!(after[0].pivot, [320 * 1024, 128 * 1024]);
        assert_eq!(after[1].points[1], after[2].points[0]);
        assert_eq!(after[2], before[2]);
        e.history(false);
        assert_eq!(e.doc.quad_layers()[0].quads, before);
        e.history(true);
        let reopened = Document::open(e.doc.encode()?)?;
        assert_eq!(reopened.quad_layers()[0].quads, after);
        e.quads.selected = BTreeSet::from([0, 2]);
        e.delete_quads()?;
        assert_eq!(e.doc.quad_layers()[0].quads, [after[1]]);
        e.history(false);
        assert_eq!(e.doc.quad_layers()[0].quads, after);
        Ok(())
    }

    #[test]
    fn independently_move_pivot_or_corner_without_snapping() {
        let mut q = Quad::rect(10., 20., 80., 90.);
        q.colors[2] = [12, 34, 56, 78];
        q.uv[3] = [1536, 256];
        let mut d = Drag {
            start: Vec2::ZERO,
            index: 0,
            handle: Handle::Pivot,
            shift: true,
            moving: true,
            delta: [0; 2],
            guides: [None; 2],
        };
        d.update(vec2(2., -3.), 1., &[q], &BTreeSet::from([0]), false);
        let moved = d.preview(q);
        assert_eq!(moved.pivot, [52 * 1024, 62 * 1024]);
        assert_eq!(moved.points, q.points);
        d.handle = Handle::Corner(3);
        let moved = d.preview(q);
        assert_eq!(moved.points[3], [92 * 1024, 107 * 1024]);
        assert_eq!(moved.pivot, q.pivot);
        assert_eq!(moved.colors, q.colors);
        assert_eq!(moved.uv, q.uv);
        d.handle = Handle::Rotate(std::f64::consts::FRAC_PI_2);
        let rotated = d.preview(q);
        assert_eq!(rotated.points[0], [95 * 1024, 25 * 1024]);
        assert_eq!(rotated.pivot, q.pivot);
        assert_eq!(rotated.uv, q.uv);
    }
}
