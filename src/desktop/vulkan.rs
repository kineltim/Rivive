//! Shared wgpu device, texture uploads and one ordered render pass per frame.
use anyhow::{Context, Result, bail, ensure};
use glam::Vec2;
use std::{ops::Range, sync::Arc};
use wgpu::{self as gpu, util::DeviceExt};
use winit::window::Window;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Backend {
    pub name: &'static str,
    api: gpu::Backends,
}

impl Backend {
    pub const ALL: &'static [Self] = &[
        #[cfg(target_os = "macos")]
        Self {
            name: "Metal",
            api: gpu::Backends::METAL,
        },
        #[cfg(not(target_os = "macos"))]
        Self {
            name: "Vulkan",
            api: gpu::Backends::VULKAN,
        },
        #[cfg(windows)]
        Self {
            name: "DirectX 11",
            api: gpu::Backends::GL,
        },
        #[cfg(windows)]
        Self {
            name: "DirectX 12",
            api: gpu::Backends::DX12,
        },
        #[cfg(not(target_os = "macos"))]
        Self {
            name: "OpenGL",
            api: gpu::Backends::GL,
        },
        #[cfg(target_os = "linux")]
        Self {
            name: "OpenGL ES",
            api: gpu::Backends::GL,
        },
    ];

    pub fn parse(name: &str) -> Option<Self> {
        let name = match name.trim().to_ascii_lowercase().as_str() {
            "auto" | "default" => return Some(Self::default()),
            "gl" => "OpenGL",
            "gles" | "opengles" => "OpenGL ES",
            "dx11" | "d3d11" | "directx11" => "DirectX 11",
            "dx12" | "d3d12" | "directx12" => "DirectX 12",
            "vk" => "Vulkan",
            _ => name.trim(),
        };
        Self::ALL
            .iter()
            .copied()
            .find(|b| b.name.eq_ignore_ascii_case(name))
    }
}
impl Default for Backend {
    fn default() -> Self {
        Self::ALL[0]
    }
}

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Vertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

pub struct Texture {
    texture: gpu::Texture,
    pub binding: gpu::BindGroup,
    pub size: Vec2,
}
impl Texture {
    pub fn width(&self) -> f32 {
        self.size.x
    }
    pub fn upload(&self, queue: &gpu::Queue, x: u32, y: u32, width: u32, height: u32, data: &[u8]) {
        queue.write_texture(
            gpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: gpu::Origin3d { x, y, z: 0 },
                aspect: gpu::TextureAspect::All,
            },
            data,
            gpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: None,
            },
            gpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }
}
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct TileInstance {
    pub bounds: [i32; 4],
    pub camera: [f32; 4],
    pub ndc: [f32; 4],
    pub color: [f32; 4],
}
pub struct Batch {
    pub tile: Option<u32>,
    pub binding: gpu::BindGroup,
    pub clip: [u32; 4],
    pub indices: Range<u32>,
}
#[derive(Default)]
pub struct Frame {
    pub vertices: Vec<Vertex>,
    pub batches: Vec<Batch>,
    pub tiles: Vec<TileInstance>,
}
struct Swapchain {
    instance: gpu::Instance,
    window: Arc<Window>,
    surface: gpu::Surface<'static>,
    config: gpu::SurfaceConfiguration,
    dirty: bool,
    fast: gpu::PresentMode,
}
pub struct Gpu {
    pub(super) backend: Backend,
    pub adapter_name: String,
    pub adapters: Vec<String>,
    pub device: gpu::Device,
    pub queue: gpu::Queue,
    surface: Option<Swapchain>,
    pub samples: u32,
    multisampled: Option<gpu::TextureView>,
    pipeline: gpu::RenderPipeline,
    tile_pipeline: gpu::RenderPipeline,
    tile_instances: gpu::Buffer,
    layout: gpu::BindGroupLayout,
    sampler: gpu::Sampler,
    repeat: gpu::Sampler,
    vertices: gpu::Buffer,
    indices: gpu::Buffer,
}

fn buffers(device: &gpu::Device, quads: u32) -> (gpu::Buffer, gpu::Buffer) {
    let vertices = device.create_buffer(&gpu::BufferDescriptor {
        label: Some("quad vertices"),
        size: u64::from(quads) * 4 * size_of::<Vertex>() as u64,
        usage: gpu::BufferUsages::VERTEX | gpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let data: Vec<_> = (0..quads)
        .flat_map(|i| [0, 1, 3, 0, 3, 2].map(|n| i * 4 + n))
        .collect();
    let indices = device.create_buffer_init(&gpu::util::BufferInitDescriptor {
        label: Some("quad indices"),
        contents: bytemuck::cast_slice(&data),
        usage: gpu::BufferUsages::INDEX,
    });
    (vertices, indices)
}
impl Gpu {
    #[cfg(test)]
    pub fn new(window: Option<Arc<Window>>) -> Result<Self> {
        Self::with_adapter(window, Backend::default(), "auto", 0)
    }
    pub(super) fn with_adapter(
        window: Option<Arc<Window>>,
        selected: Backend,
        preferred: &str,
        requested: u32,
    ) -> Result<Self> {
        let selected = match std::env::var("RIVIVE_BACKEND") {
            Ok(value) => Backend::parse(&value).context("invalid RIVIVE_BACKEND")?,
            Err(_) => selected,
        };
        let strict = std::env::var("RIVIVE_REQUIRE_BACKEND").as_deref() == Ok("1");
        let mut errors = Vec::new();
        for backend in std::iter::once(selected).chain(
            Backend::ALL
                .iter()
                .copied()
                .filter(|&b| !strict && b != selected),
        ) {
            let mut attempt = |name, samples| {
                Self::open(window.clone(), backend, name, samples).map_err(|e| {
                    let message = format!("{}: {e:#}", backend.name);
                    eprintln!("{message}");
                    errors.push(message);
                })
            };
            if let Ok(gpu) = attempt(preferred, requested) {
                return Ok(gpu);
            }
            if (preferred != "auto" || requested > 1)
                && let Ok(gpu) = attempt("auto", 0)
            {
                return Ok(gpu);
            }
        }
        bail!("No graphics backend available: {}", errors.join("; "))
    }
    fn open(
        window: Option<Arc<Window>>,
        backend: Backend,
        preferred: &str,
        requested: u32,
    ) -> Result<Self> {
        let api = backend.api;
        let label = backend.name;
        let mut descriptor = gpu::InstanceDescriptor {
            backends: api,
            ..window
                .as_ref()
                .map_or_else(gpu::InstanceDescriptor::new_without_display_handle, |w| {
                    gpu::InstanceDescriptor::new_with_display_handle(Box::new(w.clone()))
                })
        };
        if matches!(label, "OpenGL ES" | "DirectX 11") {
            descriptor.backend_options.gl.gles_minor_version = gpu::Gles3MinorVersion::Version0;
        }
        let instance = gpu::Instance::new(descriptor);
        let surface = window
            .as_ref()
            .map(|w| instance.create_surface(w.clone()))
            .transpose()
            .context("creating window surface")?;
        let available: Vec<_> = pollster::block_on(instance.enumerate_adapters(api))
            .into_iter()
            .filter(|a| surface.as_ref().is_none_or(|s| a.is_surface_supported(s)))
            .collect();
        let mut adapters = vec!["auto".to_owned()];
        for a in &available {
            let name = a.get_info().name;
            if !adapters.contains(&name) {
                adapters.push(name);
            }
        }
        let adapter = if let Some(selected) = available
            .into_iter()
            .find(|a| a.get_info().name == preferred)
        {
            selected
        } else {
            if preferred != "auto" {
                eprintln!("{label} device {preferred} unavailable, selecting automatically");
            }
            pollster::block_on(instance.request_adapter(&gpu::RequestAdapterOptions {
                compatible_surface: surface.as_ref(),
                power_preference: gpu::PowerPreference::HighPerformance,
                ..Default::default()
            }))
            .context("No compatible adapter. Check the driver and display server")?
        };
        let info = adapter.get_info();
        #[cfg(windows)]
        match label {
            "DirectX 11" => ensure!(
                info.backend == gpu::Backend::Gl && info.name.contains("Direct3D11"),
                "expected ANGLE Direct3D11, got {info:?}"
            ),
            "DirectX 12" => ensure!(
                info.backend == gpu::Backend::Dx12,
                "expected DX12, got {info:?}"
            ),
            _ => {}
        }
        #[cfg(target_os = "linux")]
        if api == gpu::Backends::GL {
            ensure!(
                info.driver_info.starts_with("OpenGL ES") == (label == "OpenGL ES"),
                "unexpected GL context: {}",
                info.driver_info
            );
        }
        eprintln!(
            "Rivive {label}: {} ({}, {})",
            info.name, info.driver, info.driver_info
        );
        let native_formats =
            adapter.features() & gpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES;
        let (device, queue) = pollster::block_on(
            adapter.request_device(&gpu::DeviceDescriptor {
                label: Some(label),
                required_limits: gpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits())
                    .using_alignment(adapter.limits()),
                required_features: if requested > 1 {
                    native_formats
                } else {
                    gpu::Features::empty()
                },
                ..Default::default()
            }),
        )
        .context("device initialization failed")?;
        let mut format = gpu::TextureFormat::Rgba8Unorm;
        let surface = if let Some((surface, window)) = surface.zip(window) {
            let size = window.inner_size();
            let caps = surface.get_capabilities(&adapter);
            let mut config = surface
                .get_default_config(&adapter, size.width.max(1), size.height.max(1))
                .context("presentation unavailable")?;
            format = caps
                .formats
                .iter()
                .copied()
                .find(|f| {
                    matches!(
                        f,
                        gpu::TextureFormat::Rgba8Unorm | gpu::TextureFormat::Bgra8Unorm
                    )
                })
                .unwrap_or(config.format);
            config.format = format;
            config.present_mode = if caps.present_modes.contains(&gpu::PresentMode::Immediate) {
                gpu::PresentMode::Immediate
            } else if caps.present_modes.contains(&gpu::PresentMode::Mailbox) {
                gpu::PresentMode::Mailbox
            } else {
                gpu::PresentMode::Fifo
            };
            Some(Swapchain {
                fast: config.present_mode,
                instance,
                window,
                surface,
                config,
                dirty: true,
            })
        } else {
            None
        };
        let support = adapter.get_texture_format_features(format).flags;
        let samples = [16, 8, 4, 2]
            .into_iter()
            .find(|&n| {
                n <= requested
                    && (n == 4 || !native_formats.is_empty())
                    && support.contains(gpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE)
                    && support.sample_count_supported(n)
            })
            .unwrap_or(1);
        if requested > 1 {
            eprintln!("{label} MSAA: requested {requested}, using {samples}");
        }
        let validation = device.push_error_scope(gpu::ErrorFilter::Validation);
        let compiler = device.push_error_scope(gpu::ErrorFilter::Internal);
        let shader = device.create_shader_module(gpu::include_wgsl!("canvas.wgsl"));
        let tile_attrs =
            gpu::vertex_attr_array![0=>Sint32x4,1=>Float32x4,2=>Float32x4,3=>Float32x4];
        let quad_attrs = gpu::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Unorm8x4];
        let make_pipeline = |tiles: bool| {
            device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
                label: Some("Rivive 2D"),
                layout: None,
                vertex: gpu::VertexState {
                    module: &shader,
                    entry_point: Some(if tiles { "tile_vertex" } else { "vertex" }),
                    compilation_options: Default::default(),
                    buffers: &[Some(if tiles {
                        gpu::VertexBufferLayout {
                            array_stride: size_of::<TileInstance>() as u64,
                            step_mode: gpu::VertexStepMode::Instance,
                            attributes: &tile_attrs,
                        }
                    } else {
                        gpu::VertexBufferLayout {
                            array_stride: size_of::<Vertex>() as u64,
                            step_mode: gpu::VertexStepMode::Vertex,
                            attributes: &quad_attrs,
                        }
                    })],
                },
                fragment: Some(gpu::FragmentState {
                    module: &shader,
                    entry_point: Some(match (tiles, format.is_srgb()) {
                        (true, true) => "tile_fragment_srgb",
                        (true, false) => "tile_fragment",
                        (false, true) => "fragment_srgb",
                        (false, false) => "fragment",
                    }),
                    compilation_options: Default::default(),
                    targets: &[Some(gpu::ColorTargetState {
                        format,
                        blend: Some(gpu::BlendState::ALPHA_BLENDING),
                        write_mask: gpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: gpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = make_pipeline(false);
        let tile_pipeline = make_pipeline(true);
        let internal = pollster::block_on(compiler.pop());
        if let Some(error) = internal.or(pollster::block_on(validation.pop())) {
            bail!("2D pipeline unavailable: {error}");
        }
        let tile_instances = device.create_buffer(&gpu::BufferDescriptor {
            label: Some("Tile layer transforms"),
            size: (8192 * size_of::<TileInstance>()) as u64,
            usage: gpu::BufferUsages::VERTEX | gpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = pipeline.get_bind_group_layout(0);
        let sampler = |mode| {
            device.create_sampler(&gpu::SamplerDescriptor {
                address_mode_u: mode,
                address_mode_v: mode,
                mag_filter: gpu::FilterMode::Linear,
                min_filter: gpu::FilterMode::Linear,
                ..Default::default()
            })
        };
        let repeat = sampler(gpu::AddressMode::Repeat);
        let sampler = sampler(gpu::AddressMode::ClampToEdge);
        let (vertices, indices) = buffers(&device, 4096);
        Ok(Self {
            backend,
            adapter_name: info.name,
            samples,
            multisampled: None,
            adapters,
            device,
            queue,
            surface,
            pipeline,
            tile_pipeline,
            tile_instances,
            layout,
            sampler,
            repeat,
            vertices,
            indices,
        })
    }

    pub fn texture(&self, width: u32, height: u32, data: Option<&[u8]>, repeat: bool) -> Texture {
        let texture = self.device.create_texture(&gpu::TextureDescriptor {
            label: Some("Rivive texture"),
            size: gpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            dimension: gpu::TextureDimension::D2,
            format: gpu::TextureFormat::Rgba8Unorm,
            mip_level_count: 1,
            sample_count: 1,
            usage: gpu::TextureUsages::COPY_DST | gpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let binding = self.device.create_bind_group(&gpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                gpu::BindGroupEntry {
                    binding: 0,
                    resource: gpu::BindingResource::TextureView(&view),
                },
                gpu::BindGroupEntry {
                    binding: 1,
                    resource: gpu::BindingResource::Sampler(if repeat {
                        &self.repeat
                    } else {
                        &self.sampler
                    }),
                },
            ],
        });
        let t = Texture {
            texture,
            binding,
            size: Vec2::new(width as f32, height as f32),
        };
        if let Some(bytes) = data {
            t.upload(&self.queue, 0, 0, width, height, bytes);
        }
        t
    }
    pub fn tile_map(
        &self,
        atlas: &Texture,
        size: glam::UVec2,
        tiles: &[[u8; 2]],
    ) -> Option<gpu::BindGroup> {
        if size.max_element() > self.device.limits().max_texture_dimension_2d {
            return None;
        }
        let grid = self.device.create_texture_with_data(
            &self.queue,
            &gpu::TextureDescriptor {
                label: Some("DDNet tile IDs and flags"),
                size: gpu::Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                },
                dimension: gpu::TextureDimension::D2,
                format: gpu::TextureFormat::Rg8Uint,
                sample_count: 1,
                mip_level_count: 1,
                usage: gpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            gpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(tiles),
        );
        let view = grid.create_view(&Default::default());
        let image = atlas.texture.create_view(&Default::default());
        Some(self.device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("Tile map and atlas"),
            layout: &self.tile_pipeline.get_bind_group_layout(0),
            entries: &[
                gpu::BindGroupEntry {
                    binding: 0,
                    resource: gpu::BindingResource::TextureView(&image),
                },
                gpu::BindGroupEntry {
                    binding: 1,
                    resource: gpu::BindingResource::Sampler(&self.repeat),
                },
                gpu::BindGroupEntry {
                    binding: 2,
                    resource: gpu::BindingResource::TextureView(&view),
                },
            ],
        }))
    }
    pub fn set_vsync(&mut self, vsync: bool) {
        if let Some(s) = &mut self.surface {
            let mode = if vsync {
                gpu::PresentMode::Fifo
            } else {
                s.fast
            };
            if mode != s.config.present_mode {
                s.config.present_mode = mode;
                s.dirty = true;
            }
        }
    }
    pub fn presentation(&self) -> &'static str {
        match self.surface.as_ref().map(|s| s.config.present_mode) {
            Some(gpu::PresentMode::Immediate) => "Immediate",
            Some(gpu::PresentMode::Mailbox) => "Mailbox",
            Some(_) => "FIFO",
            None => "Offscreen",
        }
    }
    pub fn present(&mut self, frame: &Frame, size: Vec2) -> Result<()> {
        use gpu::CurrentSurfaceTexture as Status;
        let surface = self.surface.as_mut().context("missing window")?;
        let (width, height) = (size.x as u32, size.y as u32);
        if surface.dirty || (surface.config.width, surface.config.height) != (width, height) {
            if surface.dirty {
                eprintln!(
                    "Rivive presentation: {:?}, {:?}",
                    surface.config.present_mode, surface.config.format
                );
            }
            surface.config.width = width;
            surface.config.height = height;
            surface.surface.configure(&self.device, &surface.config);
            surface.dirty = false;
        }
        let target = match surface.surface.get_current_texture() {
            Status::Success(t) => t,
            Status::Suboptimal(t) => {
                surface.dirty = true;
                t
            }
            Status::Timeout | Status::Occluded => return Ok(()),
            Status::Lost => {
                surface.surface = surface.instance.create_surface(surface.window.clone())?;
                surface.dirty = true;
                return Ok(());
            }
            Status::Outdated => {
                surface.dirty = true;
                return Ok(());
            }
            Status::Validation => bail!("{} surface validation failed", self.backend.name),
        };
        let view = target.texture.create_view(&Default::default());
        let notify = surface.config.present_mode == gpu::PresentMode::Fifo;
        self.render(&view, frame);
        if notify && let Some(surface) = &self.surface {
            surface.window.pre_present_notify();
        }
        self.queue.present(target);
        Ok(())
    }
    pub fn render(&mut self, view: &gpu::TextureView, frame: &Frame) {
        if self.samples > 1 {
            let size = view.texture().size();
            if self
                .multisampled
                .as_ref()
                .is_none_or(|v| v.texture().size() != size)
            {
                self.multisampled = None;
                let target = self.device.create_texture(&gpu::TextureDescriptor {
                    label: Some("MSAA color attachment"),
                    size,
                    mip_level_count: 1,
                    sample_count: self.samples,
                    dimension: gpu::TextureDimension::D2,
                    format: view.texture().format(),
                    usage: gpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                });
                self.multisampled = Some(target.create_view(&Default::default()));
            }
        }
        let bytes = bytemuck::cast_slice(&frame.vertices);
        if bytes.len() as u64 > self.vertices.size() {
            (self.vertices, self.indices) = buffers(
                &self.device,
                (frame.vertices.len() as u32 / 4).next_power_of_two(),
            );
        }
        if !bytes.is_empty() {
            self.queue.write_buffer(&self.vertices, 0, bytes);
        }
        if !frame.tiles.is_empty() {
            self.queue
                .write_buffer(&self.tile_instances, 0, bytemuck::cast_slice(&frame.tiles));
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: self.multisampled.as_ref().unwrap_or(view),
                    resolve_target: self.multisampled.as_ref().map(|_| view),
                    depth_slice: None,
                    ops: gpu::Operations {
                        load: gpu::LoadOp::Clear(gpu::Color::BLACK),
                        store: if self.multisampled.is_some() {
                            gpu::StoreOp::Discard
                        } else {
                            gpu::StoreOp::Store
                        },
                    },
                })],
                ..Default::default()
            });
            pass.set_index_buffer(self.indices.slice(..), gpu::IndexFormat::Uint32);
            let mut pipeline = None;
            let mut bound = None;
            let mut clip = None;
            for b in &frame.batches {
                let tile = b.tile.is_some();
                if pipeline != Some(tile) {
                    pass.set_pipeline(if tile {
                        &self.tile_pipeline
                    } else {
                        &self.pipeline
                    });
                    pass.set_vertex_buffer(
                        0,
                        if tile {
                            self.tile_instances.slice(..)
                        } else {
                            self.vertices.slice(..)
                        },
                    );
                    pipeline = Some(tile);
                    bound = None;
                }
                if clip != Some(b.clip) {
                    let [x, y, w, h] = b.clip;
                    pass.set_scissor_rect(x, y, w, h);
                    clip = Some(b.clip);
                }
                if bound != Some(&b.binding) {
                    pass.set_bind_group(0, &b.binding, &[]);
                    bound = Some(&b.binding);
                }
                if let Some(i) = b.tile {
                    pass.draw(b.indices.clone(), i..i + 1);
                } else {
                    pass.draw_indexed(b.indices.clone(), 0, 0..1);
                }
            }
        }
        self.queue.submit([encoder.finish()]);
    }
}

/// Reusable offscreen target. The surface itself needn't support COPY_SRC.
pub struct Capture {
    target: gpu::Texture,
    view: gpu::TextureView,
    pixels: gpu::Buffer,
    pitch: u32,
    bgra: bool,
}
impl Capture {
    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Result<Self> {
        use wgpu::TextureFormat::*;
        let format = gpu.surface.as_ref().map_or(Rgba8Unorm, |s| s.config.format);
        ensure!(
            matches!(
                format,
                Rgba8Unorm | Rgba8UnormSrgb | Bgra8Unorm | Bgra8UnormSrgb
            ),
            "unsupported capture format"
        );
        let limits = gpu.device.limits();
        ensure!(
            width.min(height) > 0 && width.max(height) <= limits.max_texture_dimension_2d,
            "invalid dimensions"
        );
        let pitch = (width * 4).next_multiple_of(gpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let size = u64::from(pitch) * u64::from(height);
        ensure!(
            size <= limits.max_buffer_size.min(256 << 20),
            "capture too large"
        );
        let target = gpu.device.create_texture(&gpu::TextureDescriptor {
            label: Some("capture"),
            size: gpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            format,
            dimension: gpu::TextureDimension::D2,
            usage: gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::COPY_SRC,
            sample_count: 1,
            mip_level_count: 1,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let pixels = gpu.device.create_buffer(&gpu::BufferDescriptor {
            label: Some("readback"),
            size,
            usage: gpu::BufferUsages::COPY_DST | gpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Ok(Self {
            target,
            view,
            pixels,
            pitch,
            bgra: matches!(format, Bgra8Unorm | Bgra8UnormSrgb),
        })
    }
    pub fn render(
        &self,
        gpu: &mut Gpu,
        frame: &Frame,
        out: &mut impl std::io::Write,
    ) -> Result<()> {
        gpu.render(&self.view, frame);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            gpu::TexelCopyBufferInfo {
                buffer: &self.pixels,
                layout: gpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.pitch),
                    rows_per_image: None,
                },
            },
            self.target.size(),
        );
        gpu.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        self.pixels.map_async(gpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        gpu.device.poll(gpu::PollType::wait_indefinitely())?;
        rx.recv()??;
        let result = (|| -> Result<()> {
            let data = self.pixels.get_mapped_range(..)?;
            let width = self.target.width() as usize * 4;
            if !self.bgra && width == self.pitch as usize {
                out.write_all(&data)?;
            } else {
                let mut row = vec![0; width];
                for src in data.chunks_exact(self.pitch as usize) {
                    row.copy_from_slice(&src[..width]);
                    if self.bgra {
                        for px in row.as_chunks_mut::<4>().0 {
                            px.swap(0, 2);
                        }
                    }
                    out.write_all(&row)?;
                }
            }
            Ok(())
        })();
        self.pixels.unmap();
        result
    }
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "requires Windows Direct3D and packaged ANGLE"]
fn windows_direct3d_frame() -> Result<()> {
    use super::{Canvas, canvas::Color};
    use winit::{event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows};
    let events = EventLoop::builder().with_any_thread(true).build()?;
    let size = Vec2::new(320., 200.);
    for api in ["dx11", "dx12"] {
        let backend = Backend::parse(api).unwrap();
        assert_eq!(Backend::parse(backend.name), Some(backend));
        #[allow(deprecated)]
        let window = events.create_window(
            Window::default_attributes()
                .with_visible(false)
                .with_inner_size(winit::dpi::PhysicalSize::new(320, 200)),
        )?;
        // Bypass automatic fallback so another API cannot pass this test.
        let gpu = Gpu::open(Some(Arc::new(window)), backend, "auto", 1)?;
        let mut canvas = Canvas::new(gpu, size)?;
        canvas.clear_background(Color::from_hex(0xff0000));
        let frame = canvas.frame.borrow();
        for vsync in [true, false] {
            canvas.gpu.set_vsync(vsync);
            canvas.gpu.present(&frame, size)?;
        }
        let mut pixels = Vec::new();
        Capture::new(&canvas.gpu, 320, 200)?.render(&mut canvas.gpu, &frame, &mut pixels)?;
        assert_eq!(pixels.len(), 320 * 200 * 4);
        let center = (100 * 320 + 160) * 4;
        assert_eq!(&pixels[center..center + 4], &[255, 0, 0, 255], "{api}");
    }
    Ok(())
}

/// Isolate frame construction and GPU completion from compositor throttling.
/// A custom demo may embed its map or keep it alongside the recording.
#[cfg(test)]
#[test]
#[ignore = "opt-in graphics performance test"]
fn benchmark_demo_frames() -> Result<()> {
    use super::{App, Canvas, Config, Renderer};
    use std::{
        path::Path,
        time::{Duration, Instant},
    };
    let path = std::env::var_os("RIVIVE_BENCH_DEMO")
        .unwrap_or_else(|| "tests/fixtures/ddnet7_81a2cb137.demo".into());
    let size = Vec2::new(1280., 800.);
    // The bundled 0.7 recording references the adjacent Tutorial.map.
    let config = Config {
        maps: Path::new(&path).parent().map(Path::to_owned),
        ..Config::default()
    };
    let mut app = App::new(size, config, None, true);
    let mut renderer = Renderer::new(Canvas::new(Gpu::new(None)?, size)?)?;
    if let Ok(api) = std::env::var("RIVIVE_BACKEND") {
        assert_eq!(Some(renderer.canvas.gpu.backend), Backend::parse(&api));
    }
    let target = Capture::new(&renderer.canvas.gpu, 1280, 800)?;
    app.open_demo(Path::new(&path))?;
    let c = app.client.as_mut().unwrap();
    c.pause_demo(true)?;
    c.seek_demo(1.)?;
    app.keys.camera.cl_smooth_zoom_time = 0;
    for zoom in [1., 2., 4.] {
        app.zoom = zoom;
        for count in [32, 600] {
            let start = Instant::now();
            let mut cpu = Duration::ZERO;
            for _ in 0..count {
                let t = Instant::now();
                renderer.canvas.begin(size);
                app.play(&mut renderer, None)?;
                cpu += t.elapsed();
                let c = &mut renderer.canvas;
                c.gpu.render(&target.view, c.frame.get_mut());
            }
            renderer
                .canvas
                .gpu
                .device
                .poll(gpu::PollType::wait_indefinitely())?;
            if count > 32 {
                let elapsed = start.elapsed().as_secs_f64();
                let f = renderer.canvas.frame.borrow();
                println!(
                    "zoom {zoom}x, {} dynamic quads, {} batches, CPU {:.1} µs, GPU completed {:.0} frames/s",
                    f.vertices.len() / 4,
                    f.batches.len(),
                    cpu.as_secs_f64() * 1e6 / count as f64,
                    count as f64 / elapsed
                );
            }
        }
    }
    Ok(())
}
