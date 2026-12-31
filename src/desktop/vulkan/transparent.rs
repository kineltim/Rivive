use glam::{Vec2, Vec4};

/// A tile's mip chain stays within the cell down to the last level sampled
/// by tile_color on power-of-two atlases. Transparent RGB is immaterial.
pub(super) fn empty_cells(width: u32, height: u32, rgba: &[u8]) -> [u64; 4] {
    let mut mask = [0; 4];
    if width.min(height) < 16 || !width.is_power_of_two() || !height.is_power_of_two() {
        return mask;
    }
    let stride = width as usize * 4;
    let w = stride / 16;
    let h = height as usize / 16;
    for cell in 1..256 {
        let offset = cell / 16 * h * stride + cell % 16 * w;
        if (0..h).all(|y| {
            let start = offset + y * stride;
            rgba[start..start + w]
                .as_chunks::<4>()
                .0
                .iter()
                .all(|px| px[3] == 0)
        }) {
            mask[cell / 64] |= 1 << (cell % 64);
        }
    }
    mask
}

pub(super) fn without_empty_cells(
    tiles: &[[u8; 2]],
    mask: [u64; 4],
) -> std::borrow::Cow<'_, [[u8; 2]]> {
    let empty = |[id, _]: &[u8; 2]| mask[usize::from(*id) / 64] & (1 << (*id % 64)) != 0;
    if mask == [0; 4] || !tiles.iter().any(empty) {
        return std::borrow::Cow::Borrowed(tiles);
    }
    std::borrow::Cow::Owned(
        tiles
            .iter()
            .map(|t| if empty(t) { [0, 0] } else { *t })
            .collect(),
    )
}

/// Count full rows with zero alpha at the start of a map image.
pub(super) fn empty_rows(width: u32, rgba: &[u8]) -> u32 {
    rgba.chunks_exact(width as usize * 4)
        .take_while(|row| row.as_chunks::<4>().0.iter().all(|px| px[3] == 0))
        .count() as u32
}

/// Trim a transparent top margin on large repeating backgrounds. Leave the
/// vertices untouched so interpolation and derivatives in both triangles
/// are identical to the full draw.
pub(in crate::desktop) fn trim(
    mut clip: Vec4,
    p: [Vec2; 4],
    uv: [Vec2; 4],
    size: Vec2,
    rows: u32,
) -> Vec4 {
    let span = p[3] - p[0];
    if span.x < 256.
        || span.y < 256.
        || span.max_element() > 32768.
        || p[1] != Vec2::new(p[3].x, p[0].y)
        || p[2] != Vec2::new(p[0].x, p[3].y)
        || uv[3].x.max(uv[0].x) <= 1.0001
    {
        return clip;
    }
    let texels = uv.map(|v| v * size);
    // Both triangles must magnify in both axes. With a non-positive
    // sampler bias only level zero contributes, even near a mip transition.
    let magnified = |i: usize, j: usize, length: f32| {
        (texels[i] - texels[j]).length_squared() <= (0.75 * length).powi(2)
    };
    if !magnified(0, 1, span.x)
        || !magnified(2, 3, span.x)
        || !magnified(0, 2, span.y)
        || !magnified(1, 3, span.y)
    {
        return clip;
    }
    // Bound the interpolated V by the extremes on each horizontal edge.
    // Allow room for bilinear taps, including Repeat across V = 0.
    let top = texels[0].y.max(texels[1].y);
    let bottom = texels[2].y.max(texels[3].y);
    if texels[0].y.min(texels[1].y) < 0.875
        || texels[2].y.min(texels[3].y) <= top
        || top >= rows as f32 - 2.
    {
        return clip;
    }
    let fraction = ((rows as f32 - 2. - top) / (bottom - top)).min(1.);
    let start = (p[0].y + fraction * span.y - 2.).floor();
    if start > clip.y.max(p[0].y) + 32. {
        clip.y = start.min(clip.w);
    }
    clip
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{vec2, vec4};

    #[test]
    fn transparent_tiles_preserve_ids_and_flags_of_visible_neighbors() {
        let mut pixels = [[37, 89, 190, 0]; 64 * 32];
        for id in [1, 63, 64, 159, 255] {
            let last = (id / 16 * 2 + 1) * 64 + (id % 16 * 4 + 3);
            pixels[last][3] = 1;
        }
        let mask = empty_cells(64, 32, pixels.as_flattened());
        let input: Vec<_> = (0..=u8::MAX).map(|id| [id, 11]).collect();
        let grid = without_empty_cells(&input, mask);
        for (src, dst) in input.iter().zip(grid.iter()) {
            if matches!(src[0], 0 | 1 | 63 | 64 | 159 | 255) {
                assert_eq!(dst, src);
            } else {
                assert_eq!(*dst, [0; 2]);
            }
        }
        for (w, h) in [(16, 8), (31, 32), (32, 48)] {
            assert_eq!(empty_cells(w, h, pixels.as_flattened()), [0; 4]);
        }
        let visible = [[1, 2], [64, 8], [255, 0]];
        assert!(matches!(
            without_empty_cells(&visible, mask),
            std::borrow::Cow::Borrowed(_)
        ));
    }

    #[test]
    fn trimming_excludes_wrapped_edges_minification_and_rotation() {
        let clip = vec4(0., 0., 512., 512.);
        let p = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE].map(|v| v * 512.);
        let size = vec2(128., 128.);
        let uv = [vec2(0., 0.01), vec2(2., 0.02), Vec2::Y, vec2(2., 1.)];
        let cut = trim(clip, p, uv, size, 64);
        assert!(cut.y > 200. && cut.y < 256.);
        assert_eq!(trim(clip, p, uv, size * 2., 64), clip);
        assert_eq!(trim(clip, p, uv, size, 3), clip);
        let mut skew = p;
        skew[1].y += 1.;
        assert_eq!(trim(clip, skew, uv, size, 64), clip);
        let mut wrap = uv;
        wrap[0].y = 0.;
        assert_eq!(trim(clip, p, wrap, size, 64), clip);
        assert_eq!(trim(clip, p, [uv[2], uv[3], uv[0], uv[1]], size, 64), clip);
        let clipped = vec4(25., 300., 487., 486.);
        assert_eq!(trim(clipped, p, uv, size, 64), clipped);
        let clipped = vec4(0., 0., 512., 64.);
        assert_eq!(trim(clipped, p, uv, size, 64).y, clipped.w);
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn transparent_draws_match_untrimmed_pixels() -> anyhow::Result<()> {
        use super::super::{Capture, Gpu};
        use crate::desktop::{Canvas, canvas::WHITE, scene::View};
        let size = Vec2::splat(512.);
        let mut c = Canvas::new(Gpu::new(None)?, size)?;
        let target = Capture::new(&c.gpu, 512, 512)?;
        let mut rgba = [[103, 13, 184, 0]; 128 * 128];
        for (i, p) in rgba.iter_mut().enumerate().skip(128 * 64) {
            p[3] = (i % 251 + 1) as u8;
        }
        let mut texture = c.gpu.texture(128, 128, Some(rgba.as_flattened()), true);
        assert_eq!(texture.empty_rows, 64);
        let p = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE].map(|v| v * size);
        let uv = [vec2(0., 0.01), vec2(2., 0.02), Vec2::Y, vec2(2., 1.)];
        let clip = vec4(0., 0., size.x, size.y);
        for (bounds, scale) in [
            ([0, 0, 2, 2], 8.),
            ([-59, -59, 120, 120], 0.14),
            ([-150, -150, 302, 302], 0.06),
        ] {
            let view = View {
                half: size * 0.5,
                center: Vec2::splat(32.),
                scale,
            };
            let mut reference = Vec::new();
            let mask = texture.empty_cells;
            for fast in [false, true] {
                texture.empty_rows = if fast { 64 } else { 0 };
                texture.empty_cells = if fast { mask } else { [0; 4] };
                c.begin(size);
                c.quad(Some(&texture), p, uv, [WHITE; 4], Some(clip));
                assert_eq!(c.frame.get_mut().batches[1].clip[1] > 200, fast);
                let tiles = [[1, 8], [172, 2], [228, 11], [88, 1]];
                let grid = c.gpu.tile_map(&texture, glam::uvec2(2, 2), &tiles).unwrap();
                c.tile_layer(&grid, view, clip, WHITE, bounds);
                let mut out = Vec::new();
                target.render(&mut c.gpu, c.frame.get_mut(), &mut out)?;
                if fast {
                    assert!(out == reference, "tile bounds {bounds:?}");
                } else {
                    reference = out;
                }
            }
        }
        Ok(())
    }
}
