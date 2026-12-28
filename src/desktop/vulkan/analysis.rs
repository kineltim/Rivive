//! Offscreen equivalent of DDNet 20.4's IsTileMapAnalysisSucceeded.
use anyhow::{Result, ensure};
use wgpu as gpu;

pub(super) fn blocked(info: &gpu::AdapterInfo) -> bool {
    cfg!(windows) && blocked_gl_driver(info.backend, info.vendor, &info.driver_info)
}

fn blocked_gl_driver(backend: gpu::Backend, vendor: u32, version: &str) -> bool {
    // wgpu GLES reports GL_VENDOR as a PCI ID and GL_VERSION in driver_info.
    // blocklist_driver.cpp uses a vendor rule: the min/max fields are ignored.
    backend == gpu::Backend::Gl
        && vendor == 0x8086
        && version
            .to_ascii_lowercase()
            .split_once("build ")
            .is_some_and(|(_, build)| build.split('.').filter(|s| !s.is_empty()).nth(3).is_some())
}

const SIDE: u32 = 64;
const CHECKS: u32 = 125;
const FORMAT: gpu::TextureFormat = gpu::TextureFormat::Rgba8Unorm;
const IMAGE_BYTES: usize = (SIDE * SIDE * 4) as usize;

fn color(layer: u32) -> [u8; 4] {
    let channel = |digit: u32| 25 + 50 * (digit % 5) as u8;
    [channel(layer / 25), channel(layer / 5), channel(layer), 255]
}

fn check_pixels(pixels: &[u8]) -> Result<()> {
    ensure!(pixels.len() == IMAGE_BYTES, "invalid tile readback size");
    let step = SIDE / 16;
    for layer in 0..CHECKS {
        let x = layer % 16 * step + step / 2;
        let y = layer / 16 * step + step / 2;
        let offset = ((y * SIDE + x) * 4) as usize;
        let rgb = &pixels[offset..offset + 3];
        let expected = color(layer);
        ensure!(
            rgb.iter().zip(expected).all(|(&a, b)| a.abs_diff(b) <= 25),
            "texture array layer {layer}: got {rgb:?}, expected {:?}",
            &expected[..3]
        );
    }
    Ok(())
}

const SHADER: &str = r#"
struct Tile {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) layer: u32,
}

@vertex
fn vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) layer: u32) -> Tile {
    let uv = vec2f(f32(v & 1u), f32(v >> 1u));
    let cell = vec2f(f32(layer % 16u), f32(layer / 16u));
    let pos = (cell + uv) * vec2f(0.125, -0.125) + vec2f(-1, 1);
    return Tile(vec4f(pos, 0, 1), uv, layer);
}

@group(0) @binding(0) var tiles: texture_2d_array<f32>;
@group(0) @binding(1) var filtering: sampler;

@fragment
fn fragment(tile: Tile) -> @location(0) vec4f {
    return textureSample(tiles, filtering, tile.uv, i32(tile.layer));
}
"#;

pub(super) fn analyze(device: &gpu::Device, queue: &gpu::Queue) -> Result<()> {
    ensure!(
        device.limits().max_texture_array_layers >= 256,
        "tile analysis requires 256 texture layers"
    );
    let validation = device.push_error_scope(gpu::ErrorFilter::Validation);
    let compiler = device.push_error_scope(gpu::ErrorFilter::Internal);
    let memory = device.push_error_scope(gpu::ErrorFilter::OutOfMemory);
    let result = render(device, queue);
    for scope in [memory, compiler, validation] {
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(error.into());
        }
    }
    result
}

fn render(device: &gpu::Device, queue: &gpu::Queue) -> Result<()> {
    let shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
        label: Some("tile analysis"),
        source: gpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let pipeline = device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
        label: Some("tile analysis"),
        layout: None,
        vertex: gpu::VertexState {
            module: &shader,
            entry_point: None,
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: gpu::PrimitiveState {
            topology: gpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        fragment: Some(gpu::FragmentState {
            module: &shader,
            entry_point: None,
            compilation_options: Default::default(),
            targets: &[Some(FORMAT.into())],
        }),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let texture = |depth_or_array_layers, usage| {
        device.create_texture(&gpu::TextureDescriptor {
            label: Some("tile analysis"),
            size: gpu::Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format: FORMAT,
            usage,
            view_formats: &[],
        })
    };
    let array = texture(
        256,
        gpu::TextureUsages::TEXTURE_BINDING | gpu::TextureUsages::COPY_DST,
    );
    let target = texture(
        1,
        gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::COPY_SRC,
    );
    let layout = gpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(SIDE * 4),
        rows_per_image: Some(SIDE),
    };
    let mut data = vec![0; IMAGE_BYTES * CHECKS as usize];
    for (layer, image) in data.as_chunks_mut::<IMAGE_BYTES>().0.iter_mut().enumerate() {
        bytemuck::cast_slice_mut(image).fill(color(layer as u32));
    }
    queue.write_texture(
        array.as_image_copy(),
        &data,
        layout,
        gpu::Extent3d {
            depth_or_array_layers: CHECKS,
            ..array.size()
        },
    );
    let sampler = device.create_sampler(&gpu::SamplerDescriptor {
        min_filter: gpu::FilterMode::Linear,
        mag_filter: gpu::FilterMode::Linear,
        ..Default::default()
    });
    let binding = device.create_bind_group(&gpu::BindGroupDescriptor {
        label: Some("tile analysis"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            gpu::BindGroupEntry {
                binding: 0,
                resource: gpu::BindingResource::TextureView(
                    &array.create_view(&Default::default()),
                ),
            },
            gpu::BindGroupEntry {
                binding: 1,
                resource: gpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    let pixels = device.create_buffer(&gpu::BufferDescriptor {
        label: Some("tile readback"),
        size: IMAGE_BYTES as u64,
        usage: gpu::BufferUsages::COPY_DST | gpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
            color_attachments: &[Some(gpu::RenderPassColorAttachment {
                view: &target.create_view(&Default::default()),
                resolve_target: None,
                depth_slice: None,
                ops: gpu::Operations {
                    load: gpu::LoadOp::Clear(gpu::Color::BLACK),
                    store: gpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &binding, &[]);
        pass.draw(0..4, 0..CHECKS);
    }
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        gpu::TexelCopyBufferInfo {
            buffer: &pixels,
            layout,
        },
        target.size(),
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    pixels.map_async(gpu::MapMode::Read, .., move |result| {
        let _ = tx.send(result);
    });
    device.poll(gpu::PollType::Wait {
        submission_index: None,
        timeout: Some(std::time::Duration::from_secs(10)),
    })?;
    rx.try_recv()??;
    let mapped = pixels.get_mapped_range(..)?;
    check_pixels(&mapped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_rule_requires_intel_gl_and_four_build_parts() {
        let gl = gpu::Backend::Gl;
        let version = "4.6.0 - bUiLd 31.0.101.1234";
        assert!(blocked_gl_driver(gl, 0x8086, version));
        assert!(!blocked_gl_driver(gl, 0x1002, version));
        assert!(!blocked_gl_driver(gpu::Backend::Vulkan, 0x8086, version));
        assert!(!blocked_gl_driver(gl, 0x8086, "Build 27.20.100"));
        assert!(!blocked_gl_driver(gl, 0x8086, "27.20.100.8000"));
    }

    #[test]
    fn centers_allow_25_rgb_steps_and_ignore_alpha() {
        let mut pixels = vec![0; IMAGE_BYTES];
        for i in 0..125 {
            let offset = ((i / 16 * 4 + 2) * 64 + i % 16 * 4 + 2) * 4;
            pixels[offset..offset + 3].copy_from_slice(&color(i as u32)[..3]);
        }
        let last = (30 * 64 + 50) * 4;
        assert_eq!(&pixels[last..last + 3], &[225; 3]);
        pixels[last] = 200;
        pixels[last + 2] = 250;
        check_pixels(&pixels).unwrap();
        pixels[last + 2] = 251;
        assert!(check_pixels(&pixels).is_err());
        pixels[last + 2] = 199;
        assert!(check_pixels(&pixels).is_err());
    }

    #[test]
    #[ignore = "requires an OpenGL adapter"]
    fn sample_array_on_gpu() -> Result<()> {
        let instance = gpu::Instance::new(gpu::InstanceDescriptor {
            backends: gpu::Backends::GL,
            ..gpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
        analyze(&device, &queue)
    }
}
