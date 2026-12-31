use super::{UVec2, View};

// Each block stores the inclusive bounds of its non-empty cells. The GPU
// still draws a single rectangle per layer, but visits fewer empty tiles.
const SIDE: usize = 16;

pub(in crate::desktop) struct Coverage {
    pub(super) bounds: [i32; 4],
    blocks: Vec<[u8; 4]>,
    stride: usize,
}

impl Coverage {
    pub(in crate::desktop) fn new(size: UVec2) -> Self {
        let stride = (size.x as usize).div_ceil(SIDE);
        let count = stride * (size.y as usize).div_ceil(SIDE);
        Self {
            bounds: [size.x as i32, size.y as i32, -1, -1],
            blocks: vec![[SIDE as u8, SIDE as u8, 0, 0]; count],
            stride,
        }
    }

    pub(in crate::desktop) fn add(&mut self, x: usize, y: usize) {
        let b = &mut self.blocks[y / SIDE * self.stride + x / SIDE];
        let (u, v) = ((x % SIDE) as u8, (y % SIDE) as u8);
        *b = [b[0].min(u), b[1].min(v), b[2].max(u), b[3].max(v)];
        let [l, t, r, b] = self.bounds;
        self.bounds = [
            l.min(x as i32),
            t.min(y as i32),
            r.max(x as i32),
            b.max(y as i32),
        ];
    }

    pub(in crate::desktop) fn is_empty(&self) -> bool {
        self.bounds[2] < 0
    }

    pub(in crate::desktop) fn visible(&self, view: View, size: UVec2) -> Option<[i32; 4]> {
        let rect @ [x, y, w, h] = view.tile_rect(size, self.bounds)?;
        // The overview path uses a single quad with continuous coordinates.
        // Changing its bounds would change interpolation at cell edges.
        if !(256..=65_536).contains(&(i64::from(w) * i64::from(h))) {
            return Some(rect);
        }
        let blocks = |start: i32, span: i32, n: u32| {
            let block = |v: i32| v.clamp(0, n as i32 - 1) as usize / SIDE;
            block(start)..=block(start + (span - 1))
        };
        let columns = blocks(x, w, size.x);
        let mut bounds = [size.x as i32, size.y as i32, -1, -1];
        for row in blocks(y, h, size.y) {
            for col in columns.clone() {
                let [l, t, r, b] = self.blocks[row * self.stride + col];
                if l > r {
                    continue;
                }
                let left = (col * SIDE) as i32;
                let top = (row * SIDE) as i32;
                bounds[0] = bounds[0].min(left + i32::from(l));
                bounds[1] = bounds[1].min(top + i32::from(t));
                bounds[2] = bounds[2].max(left + i32::from(r));
                bounds[3] = bounds[3].max(top + i32::from(b));
            }
        }
        // Reuse the normal border rule, including views wholly outside the map.
        view.tile_rect(size, bounds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{uvec2, vec2};

    #[test]
    fn sparse_layers_preserve_every_visible_cell_including_repeated_edges() {
        let size = uvec2(67, 45);
        let cells = [(0, 4), (7, 0), (15, 16), (32, 24), (66, 44)];
        let mut layer = Coverage::new(size);
        for (x, y) in cells {
            layer.add(x, y);
        }
        let mut reduced = false;
        for x in (-30..100).step_by(5) {
            for y in (-30..80).step_by(5) {
                let view = View {
                    half: vec2(380., 300.),
                    center: vec2(x as f32, y as f32) * 32.,
                    scale: 1.,
                };
                let rect = layer.visible(view, size);
                let full = view.tile_rect(size, layer.bounds);
                reduced |= rect != full;
                let (xs, ys) = view.tiles();
                for j in ys {
                    for i in xs.clone() {
                        if cells.contains(&(i.clamp(0, 66) as usize, j.clamp(0, 44) as usize)) {
                            let [a, b, w, h] = rect.unwrap();
                            assert!((a..a + w).contains(&i) && (b..b + h).contains(&j));
                        }
                    }
                }
            }
        }
        assert!(reduced);
        let far = View {
            half: vec2(640., 400.),
            center: vec2(0., 0.),
            scale: 0.01,
        };
        assert_eq!(layer.visible(far, size), far.tile_rect(size, layer.bounds));
    }
}
