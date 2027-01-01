//! Draw solid tiles before the sky. Their actual triangles write depth,
//! so the GPU rejects hidden background samples even along subpixel edges.
//! Uncovered samples still get the map's original opaque sky and all layers.
use super::{Frame, gpu};
use glam::UVec2;

#[derive(Clone)]
pub(super) struct Pipelines {
    pub background: rivive_background::Background,
    pub tiles: gpu::RenderPipeline,
    pub quads: gpu::RenderPipeline,
}

pub(super) fn layout(device: &gpu::Device, tiles: bool) -> gpu::PipelineLayout {
    use gpu::{BindingType, ShaderStages, TextureSampleType};
    let texture = |sample_type| BindingType::Texture {
        sample_type,
        view_dimension: gpu::TextureViewDimension::D2,
        multisampled: false,
    };
    let entry = |binding, visibility, ty| gpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    };
    let last = if tiles {
        entry(
            2,
            ShaderStages::VERTEX_FRAGMENT,
            texture(TextureSampleType::Uint),
        )
    } else {
        entry(
            3,
            ShaderStages::FRAGMENT,
            BindingType::Buffer {
                ty: gpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: gpu::BufferSize::new(4),
            },
        )
    };
    let group = device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
        label: Some("Canvas textures"),
        entries: &[
            entry(
                0,
                ShaderStages::FRAGMENT,
                texture(TextureSampleType::Float { filterable: true }),
            ),
            entry(
                1,
                ShaderStages::FRAGMENT,
                BindingType::Sampler(gpu::SamplerBindingType::Filtering),
            ),
            last,
        ],
    });
    device.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&group)],
        immediate_size: 0,
    })
}

pub(super) fn depth(device: &gpu::Device, size: gpu::Extent3d) -> gpu::TextureView {
    device
        .create_texture(&gpu::TextureDescriptor {
            label: Some("Tile coverage"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format: gpu::TextureFormat::Depth16Unorm,
            usage: gpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

pub(in crate::desktop) struct Atlas {
    solid: [Option<[u8; 3]>; 256],
}

impl Atlas {
    pub(in crate::desktop) fn new(w: u32, h: u32, rgba: &[u8]) -> Option<Box<Self>> {
        if w.min(h) < 16 || !w.is_power_of_two() || !h.is_power_of_two() {
            return None;
        }
        let mut a = Box::new(Self { solid: [None; 256] });
        let stride = w as usize * 4;
        let width = stride / 16;
        let height = h as usize / 16;
        for (id, solid) in a.solid.iter_mut().enumerate().skip(1) {
            let first = id / 16 * height * stride + id % 16 * width;
            let pixel = &rgba[first..first + 4];
            if pixel[3] == 255
                && (0..height).all(|row| {
                    let i = first + row * stride;
                    rgba[i..i + width]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|p| p == pixel)
                })
            {
                *solid = Some([pixel[0], pixel[1], pixel[2]]);
            }
        }
        a.solid.iter().any(Option::is_some).then_some(a)
    }
}

pub(in crate::desktop) struct Cover {
    pub(super) batch: usize,
}

impl Frame {
    pub(in crate::desktop) fn consider_cover(
        &mut self,
        atlas: &Atlas,
        size: UVec2,
        tiles: &[[u8; 2]],
        white: &gpu::BindGroup,
    ) {
        let Some(screen) = self.viewport else {
            return;
        };
        let Some(batch) = self.batches.last() else {
            return;
        };
        let Some(index) = batch.tile else {
            return;
        };
        let inst = self.tiles[index as usize];
        let edge = inst.camera[3];
        let [x, y, w, h] = inst.bounds;
        if self.cover.is_some()
            || self.background_quads == 0
            || inst.color[3] != 1.
            || !(12.0..=512.0).contains(&edge)
            || w * h > 8192 // tile_depth reserves this many distinct depths
            || screen.x * screen.y < 1_000_000.
            || screen.max_element() > 8192.
            || batch.clip != [0, 0, screen.x as u32, screen.y as u32]
            || inst.ndc[..2] != [2. / screen.x, -2. / screen.y]
        {
            return;
        }
        let first = &self.batches[0];
        let bg = self.background_quads;
        if first.tile.is_some()
            || &first.binding != white
            || first.clip != batch.clip
            || first.indices.end <= bg as u32 * 6
        {
            return;
        }
        // Only replace the clear when the very next quad is an opaque sky.
        // Keep these bounds in sync with sky_vertex.
        let sky = &self.vertices[bg * 4..bg * 4 + 4];
        if !sky
            .iter()
            .zip([[-1., 1.], [1., 1.], [-1., -1.], [1., -1.]])
            .all(|(v, s)| {
                v.color[3] == 255
                    && (1.01..=16.).contains(&(v.position[0] * s[0]))
                    && (1.01..=16.).contains(&(v.position[1] * s[1]))
            })
        {
            return;
        }
        // Only spend time counting IDs on layers large enough to pay for
        // an additional draw and a depth attachment.
        let minimum = screen.x * screen.y * 0.36 / (edge * edge);
        if ((w * h) as f32) < minimum {
            return;
        }
        let mut counts = [0u32; 256];
        for j in y..y + h {
            let row = j.clamp(0, size.y as i32 - 1) as usize * size.x as usize;
            for i in x..x + w {
                let id = tiles[row + i.clamp(0, size.x as i32 - 1) as usize][0] as usize;
                counts[id] += 1;
            }
        }
        let Some((id, rgb, count)) = atlas
            .solid
            .iter()
            .enumerate()
            .filter_map(|(id, rgb)| Some((id, (*rgb)?, counts[id])))
            .max_by_key(|&(_, _, n)| n)
        else {
            return;
        };
        if (count as f32) < minimum {
            return;
        }
        // Avoid half-way cases where the texture unit and UNORM conversion
        // may round differently from the packed color.
        let mut color = [0; 3];
        for i in 0..3 {
            let c = rgb[i] as f32 * inst.color[i];
            if !(-0.001..=255.001).contains(&c) || (c - c.round()).abs() > 0.49 {
                return;
            }
            color[i] = c.round() as u8;
        }
        // Low byte selects cells in both tile passes. The upper bytes
        // carry the final opaque color for mask_vertex.
        self.tiles[index as usize].fill =
            u32::from_le_bytes([id as u8, color[0], color[1], color[2]]);
        self.cover = Some(Cover {
            batch: self.batches.len() - 1,
        });
    }
}

#[test]
fn only_solid_opaque_cells_can_replace_the_clear() {
    let mut image = [[0, 0, 0, 0]; 32 * 32];
    for row in [0, 32] {
        image[row..row + 8].fill([186, 186, 186, 255]);
    }
    image[36][0] = 42;
    image[39][3] = 254;
    assert!(Atlas::new(31, 32, image.as_flattened()).is_none());
    let atlas = Atlas::new(32, 32, image.as_flattened()).unwrap();
    assert_eq!(atlas.solid[0], None);
    assert_eq!(atlas.solid[1], Some([186; 3]));
    assert_eq!(atlas.solid[2], None);
    assert_eq!(atlas.solid[3], None);
}

#[test]
#[ignore = "requires a Vulkan adapter and Tutorial.map"]
fn covered_background_matches_full_draw() -> anyhow::Result<()> {
    use super::{Capture, Gpu};
    use crate::desktop::{
        Canvas,
        scene::{Scene, View},
    };
    use glam::Vec2;
    let screen = Vec2::new(3440., 1440.);
    let mut c = Canvas::new(Gpu::new(None)?, screen)?;
    let target = Capture::new(&c.gpu, 3440, 1440)?;
    let scene = Scene::load(&c, include_bytes!("../../../tests/fixtures/Tutorial.map"))?;
    let mut reference = Vec::new();
    let mut result = Vec::new();
    let mut optimized = 0;
    for i in 0..96 {
        let zoom = crate::desktop::camera::STEP.powi(if i < 64 { -4 } else { i % 9 - 6 });
        // Frame 59 crosses a half-pixel tile boundary where rectangle
        // clipping used to erase an entire column of background samples.
        let center = Vec2::new(305. + i as f32 * 12.1, 2150.25 + (i * 37 % 200) as f32);
        let view = View::new(center, zoom, screen);
        c.begin(screen);
        for front in [false, true] {
            scene.draw(&c, view, zoom, 1500, front);
        }
        let f = c.frame.get_mut();
        if c.gpu.mask.is_none() {
            assert!(f.cover.is_none());
            assert!(f.tiles.iter().all(|tile| tile.fill == 0));
            target.render(&mut c.gpu, f, &mut result)?;
            assert_eq!(result.len(), 3440 * 1440 * 4);
            return Ok(());
        }
        if i == 59 {
            assert!(f.cover.is_some());
        }
        let Some(cover) = f.cover.take() else {
            continue;
        };
        optimized += 1;
        reference.clear();
        result.clear();
        target.render(&mut c.gpu, f, &mut reference)?;
        f.cover = Some(cover);
        target.render(&mut c.gpu, f, &mut result)?;
        assert_eq!(result.len(), reference.len());
        assert_eq!(
            reference.iter().zip(&result).position(|(a, b)| a != b),
            None,
            "changed channel at {center}"
        );
        if i == 59 {
            // Exercise the full-write guarantee independently of the CPU
            // eligibility check. Even invalid uploaded positions must leave
            // the entire sky covered before a blended draw can read it.
            let first = f.background_quads * 4;
            let cover = f.cover.take();
            for (v, corner) in f.vertices[first..first + 4].iter_mut().zip([
                [-1.01, 1.01],
                [1.01, 1.01],
                [-1.01, -1.01],
                [1.01, -1.01],
            ]) {
                v.position = corner;
                v.color = [217, 67, 151, 255];
            }
            reference.clear();
            target.render(&mut c.gpu, f, &mut reference)?;
            f.cover = cover;
            for v in &mut f.vertices[first..first + 4] {
                v.position = [0., f32::NAN];
            }
            result.clear();
            target.render(&mut c.gpu, f, &mut result)?;
            assert!(reference == result, "incomplete sky write at {center}");
        }
    }
    assert!(optimized >= 64, "only {optimized} covered frames");
    Ok(())
}
