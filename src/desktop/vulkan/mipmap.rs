use wgpu as gpu;

pub(super) fn upload(gpu: &super::Gpu, texture: &gpu::Texture, bytes: &[u8]) {
    let (mut width, mut height) = (texture.width(), texture.height());
    let mut previous = std::borrow::Cow::Borrowed(bytes);
    for mip_level in 1..texture.mip_level_count() {
        let next = reduce(&previous, width, height);
        width = (width / 2).max(1);
        height = (height / 2).max(1);
        let _guard = gpu.submit_lock.lock().unwrap();
        gpu.queue.write_texture(
            gpu::TexelCopyTextureInfo {
                mip_level,
                ..texture.as_image_copy()
            },
            &next,
            gpu::TexelCopyBufferLayout {
                bytes_per_row: Some(width * 4),
                ..Default::default()
            },
            gpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        previous = std::borrow::Cow::Owned(next);
    }
}

// Partition odd dimensions without dropping the final row or column.
// Average in premultiplied space, then restore the canvas's straight alpha.
fn reduce(src: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let mut dst = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let rows = y * height / h..(y + 1) * height / h;
        for x in 0..w {
            let cols = x * width / w..(x + 1) * width / w;
            let count = (rows.len() * cols.len()) as u32;
            let mut rgb = [0u32; 3];
            let mut alpha = 0;
            for row in rows.clone() {
                let offset = ((row * width + cols.start) * 4) as usize;
                for pixel in src[offset..offset + cols.len() * 4].as_chunks::<4>().0 {
                    let a = u32::from(pixel[3]);
                    alpha += a;
                    for i in 0..3 {
                        rgb[i] += u32::from(pixel[i]) * a;
                    }
                }
            }
            dst.extend(rgb.map(|c| ((c + alpha / 2) / alpha.max(1)) as u8));
            dst.push(((alpha + count / 2) / count) as u8);
        }
    }
    dst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_pixels_do_not_tint_opaque_neighbors() {
        let pixels = [[255, 0, 0, 255], [0, 255, 0, 0], [0; 4], [0; 4]];
        assert_eq!(reduce(pixels.as_flattened(), 2, 2), [255, 0, 0, 64]);
        assert_eq!(reduce(&[0; 16], 2, 2), [0; 4]);
    }

    #[test]
    fn odd_dimensions_and_single_axis_reach_one_texel() {
        let mut pixels = [0; 5 * 3 * 4];
        pixels[59] = 255;
        let row = reduce(&pixels, 5, 3);
        assert_eq!(row, [0, 0, 0, 0, 0, 0, 0, 28]);
        assert_eq!(reduce(&row, 2, 1), [0, 0, 0, 14]);
        assert_eq!(reduce(&row, 1, 2), [0, 0, 0, 14]);
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn bias_changes_full_image_but_does_not_bleed_across_sprites() -> anyhow::Result<()> {
        use super::super::{Backend, Batch, Capture, Frame, Gpu, Options, Vertex};
        let pixels = [[255, 0, 0, 255], [0, 0, 255, 255]].repeat(2);
        for (bias, triangles) in [(-15000, 0), (15000, 0), (15000, 1)] {
            let mut options = Options {
                gfx_gl_texture_lod_bias: bias,
                gfx_quad_as_triangle: triangles,
                ..Default::default()
            };
            let mut gpu = Gpu::with_adapter(
                None,
                Backend::default(),
                "auto",
                &mut options,
                &mut Default::default(),
            )?;
            let image = gpu.texture(2, 2, Some(pixels.as_flattened()), false);
            assert_eq!(image.texture.mip_level_count(), 2);
            assert_eq!(
                gpu.texture(32, 32, None, false).texture.mip_level_count(),
                1
            );
            let target = Capture::new(&gpu, 8, 8)?;
            for width in [1., 0.5] {
                let mut frame = Frame::default();
                for [x, y] in [[0., 0.], [1., 0.], [0., 1.], [1., 1.]] {
                    frame.vertices.push(Vertex {
                        position: [x * 2. - 1., 1. - y * 2.],
                        uv: [x * width, y],
                        color: [255; 4],
                    });
                }
                frame.batches.push(Batch {
                    tile: None,
                    binding: image.binding.clone(),
                    clip: [0, 0, 8, 8],
                    indices: 0..6,
                });
                let mut out = Vec::new();
                target.render(&mut gpu, &frame, &mut out)?;
                if width < 1. {
                    assert!(
                        out.as_chunks::<4>()
                            .0
                            .iter()
                            .all(|p| *p == [255, 0, 0, 255])
                    );
                } else if bias > 0 {
                    assert_eq!(&out[..4], &[128, 0, 128, 255]);
                } else {
                    assert_eq!(&out[..4], &[255, 0, 0, 255]);
                }
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn tile_and_overview_stop_at_one_texel_per_cell() -> anyhow::Result<()> {
        use super::super::{Backend, Batch, Capture, Frame, Gpu, Options, TileInstance};
        let mut options = Options {
            gfx_gl_texture_lod_bias: 15000,
            ..Default::default()
        };
        let mut gpu = Gpu::with_adapter(
            None,
            Backend::default(),
            "auto",
            &mut options,
            &mut Default::default(),
        )?;
        let mut pixels = [[0, 255, 0, 255]; 32 * 32];
        for row in pixels.as_chunks_mut::<32>().0.iter_mut().take(2) {
            row[2] = [255, 0, 0, 255];
            row[3] = [0, 0, 255, 255];
        }
        let image = gpu.texture(32, 32, Some(pixels.as_flattened()), true);
        let grid = gpu.tile_map(&image, glam::UVec2::ONE, &[[1, 8]]).unwrap();
        let target = Capture::new(&gpu, 8, 8)?;
        for edge in [8., 0.] {
            let mut frame = Frame::default();
            frame.tiles.push(TileInstance {
                fill: 0,
                bounds: [0, 0, 1, 1],
                camera: [0., 0., 0.25, edge],
                ndc: [0.25, -0.25, -1., 1.],
                color: [1.; 4],
            });
            frame.batches.push(Batch {
                tile: Some(0),
                binding: grid.clone(),
                clip: [0, 0, 8, 8],
                indices: 0..6,
            });
            let mut out = Vec::new();
            target.render(&mut gpu, &frame, &mut out)?;
            assert!(
                out.as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| *p == [128, 0, 128, 255])
            );
        }
        Ok(())
    }
}
