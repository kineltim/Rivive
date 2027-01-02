//! Shared wgpu device, texture uploads and one ordered render pass per frame.
use super::settings::Options;
use anyhow::{Context, Result, bail, ensure};
use glam::Vec2;
use std::{ops::Range, sync::Arc};
use wgpu::{self as gpu, util::DeviceExt};
use winit::window::Window;
mod analysis;
mod gl;
mod mipmap;
pub(super) mod transparent;

fn gl_version(driver: &str) -> Option<[i32; 3]> {
    let mut parts = driver
        .split_whitespace()
        .find(|s| s.starts_with(|c: char| c.is_ascii_digit()))?
        .split('.');
    Some([
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
    ])
}

fn identifier(text: &str) -> String {
    text[..text.floor_char_boundary(127)].to_owned()
}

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
    pub(super) solids: Option<Box<occlusion::Atlas>>,
    texture: gpu::Texture,
    pub binding: gpu::BindGroup,
    pub(super) repeating: Option<gpu::BindGroup>,
    pub(super) empty_rows: u32,
    empty_cells: [u64; 4],
    pub size: Vec2,
}
impl Texture {
    pub fn width(&self) -> f32 {
        self.size.x
    }
    pub fn upload(&self, gpu: &Gpu, x: u32, y: u32, width: u32, height: u32, data: &[u8]) {
        let _guard = gpu.submit_lock.lock().unwrap();
        gpu.queue.write_texture(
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
    pub fill: u32,
    pub bounds: [i32; 4],
    pub camera: [f32; 4],
    pub ndc: [f32; 4],
    pub color: [f32; 4],
}
const _: () = {
    assert!(size_of::<Vertex>() as u64 == rivive_background::VERTEX_BYTES);
    assert!(size_of::<TileInstance>() as u64 == rivive_background::TILE_BYTES);
};
#[derive(Clone, PartialEq)]
pub struct Batch {
    pub tile: Option<u32>,
    pub binding: gpu::BindGroup,
    pub clip: [u32; 4],
    pub indices: Range<u32>,
}
#[derive(Default)]
struct DrawCache {
    first_index: u32,
    triangles: bool,
    batches: Vec<Batch>,
    bundle: Option<gpu::RenderBundle>,
}
#[derive(Default)]
pub struct Frame {
    pub(super) cover: Option<occlusion::Cover>,
    // Travel with the queued geometry, even if the window resizes again.
    pub viewport: Option<Vec2>,
    pub background_quads: usize,
    pub vertices: Vec<Vertex>,
    pub batches: Vec<Batch>,
    pub tiles: Vec<TileInstance>,
}
impl Frame {
    pub(super) const MAX_TILE_LAYERS: usize = 8192;

    fn background(&self, target: &gpu::Texture) -> (gpu::Color, u32) {
        let size = Vec2::new(target.width() as f32, target.height() as f32);
        if self.background_quads == 0 || target.format().is_srgb() || self.viewport != Some(size) {
            return (gpu::Color::BLACK, 0);
        }
        let [r, g, b, a] = self.vertices[self.background_quads * 4 - 1]
            .color
            .map(|v| f64::from(v) / 255.);
        (gpu::Color { r, g, b, a }, self.background_quads as u32 * 6)
    }
}
struct Swapchain {
    instance: gpu::Instance,
    window: Arc<Window>,
    surface: gpu::Surface<'static>,
    config: gpu::SurfaceConfiguration,
    dirty: bool,
}
pub struct Gpu {
    render_threads: usize,
    quad_as_triangle: bool,
    format: gpu::TextureFormat,
    fast: Option<gpu::PresentMode>,
    mode: Option<gpu::PresentMode>,
    pub(super) backend: Backend,
    pub adapter_name: String,
    pub adapters: Vec<String>,
    pub device: gpu::Device,
    queue: gpu::Queue,
    // Keep texture writes (including incremental glyphs) out of a concurrent
    // submit so the pending transfers and image layout transitions stay together.
    // Reconfiguring the surface also requires exclusive access to submission.
    submit_lock: Arc<std::sync::Mutex<()>>,
    surface: Option<Swapchain>,
    pub samples: u32,
    base_level_magnification: bool,
    multisampled: Option<gpu::TextureView>,
    pipeline: gpu::RenderPipeline,
    tile_pipeline: gpu::RenderPipeline,
    mask: Option<occlusion::Pipelines>,
    depth: Option<gpu::TextureView>,
    quad_offset: u64,
    uploads: gpu::util::StagingBelt,
    draws: DrawCache,
    layout: gpu::BindGroupLayout,
    sampler: gpu::Sampler,
    repeat: gpu::Sampler,
    vertices: gpu::Buffer,
    indices: gpu::Buffer,
}

pub(super) mod occlusion;
mod prepare;

mod presenter;
pub(super) use presenter::Presenter;

fn vertex_buffer(device: &gpu::Device, size: u64) -> gpu::Buffer {
    device.create_buffer(&gpu::BufferDescriptor {
        label: Some("Tile transforms and quad vertices"),
        size: size + (Frame::MAX_TILE_LAYERS * size_of::<TileInstance>()) as u64,
        usage: gpu::BufferUsages::VERTEX | gpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn buffers(device: &gpu::Device, quads: u32) -> (gpu::Buffer, gpu::Buffer) {
    let vertices = vertex_buffer(device, prepare::bytes(quads as usize, false));
    let data: Vec<_> = (0..quads)
        .flat_map(|i| prepare::CORNERS.map(|n| i * 4 + n as u32))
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
        Self::with_adapter(
            window,
            Backend::default(),
            "auto",
            &mut Options::default(),
            &mut Default::default(),
        )
    }
    pub(super) fn with_adapter(
        window: Option<Arc<Window>>,
        configured: Backend,
        preferred: &str,
        options: &mut Options,
        cache: &mut [String; 2],
    ) -> Result<Self> {
        let requested = options.gfx_fsaa_samples as u32;
        let selected = match std::env::var("RIVIVE_BACKEND") {
            Ok(value) => Backend::parse(&value).context("invalid RIVIVE_BACKEND")?,
            Err(_) => configured,
        };
        let strict = std::env::var("RIVIVE_REQUIRE_BACKEND").as_deref() == Ok("1");
        let mut errors = Vec::new();
        for backend in std::iter::once(selected).chain(
            Backend::ALL
                .iter()
                .copied()
                .filter(|&b| !strict && b != selected),
        ) {
            let configured_version = gl::version(options);
            if let Ok(gpu) = gl::try_versions(backend, options, |options| {
                let mut attempt = |name, samples| {
                    Self::open(window.clone(), backend, name, samples, options, cache).inspect_err(
                        |e| {
                            let message = format!("{}: {e:#}", backend.name);
                            eprintln!("{message}");
                            errors.push(message);
                        },
                    )
                };
                match attempt(preferred, requested) {
                    Err(e)
                        if !e.is::<gl::RejectDriver>()
                            && (preferred != "auto" || requested > 1) =>
                    {
                        attempt("auto", 0)
                    }
                    result => result,
                }
            }) {
                // A temporary GLES fallback or environment override must not
                // replace the requested desktop GL version on the next launch.
                if backend != configured {
                    gl::set_version(options, configured_version);
                }
                if backend != selected {
                    eprintln!(
                        "Rivive: {} unavailable, using {}",
                        selected.name, backend.name
                    );
                }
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
        options: &mut Options,
        cache: &mut [String; 2],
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
        let version = gl::version(options);
        if matches!(label, "OpenGL ES" | "DirectX 11") {
            descriptor.backend_options.gl.gles_minor_version = match (label, version) {
                ("OpenGL ES", [3, 1, _]) => gpu::Gles3MinorVersion::Version1,
                ("OpenGL ES", [3, 2, _]) => gpu::Gles3MinorVersion::Version2,
                _ => gpu::Gles3MinorVersion::Version0,
            };
        }
        let strict = descriptor
            .flags
            .contains(gpu::InstanceFlags::STRICT_WEBGPU_COMPLIANCE);
        let instance = gl::instance(label, version, descriptor);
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
        let gl = matches!(label, "OpenGL" | "OpenGL ES");
        if gl {
            gl::check_driver(options, analysis::blocked(&info), &info.driver_info)?;
            let actual = gl_version(&info.driver_info)
                .with_context(|| format!("unrecognized GL version: {}", info.driver_info))?;
            ensure!(
                actual >= version,
                "requested GL {version:?}, available {actual:?}"
            );
        }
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
        let mut features = gpu::Features::empty();
        if requested > 1 {
            features |= native_formats;
        }
        if api == gpu::Backends::VULKAN && !strict && requested <= 1 {
            features |= adapter.features() & gpu::Features::MAPPABLE_PRIMARY_BUFFERS;
        }
        let (device, queue) = pollster::block_on(
            adapter.request_device(&gpu::DeviceDescriptor {
                label: Some(label),
                required_limits: gpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits())
                    .using_alignment(adapter.limits()),
                required_features: features,
                ..Default::default()
            }),
        )
        .context("device initialization failed")?;
        if gl {
            let key = [identifier(&info.name), identifier(&info.driver_info)];
            gl::verify_sampling(options, cache, key, || analysis::analyze(&device, &queue))?;
        }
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
        let lod_bias = options.gfx_gl_texture_lod_bias.clamp(-15000, 15000);
        let triangles = options.gfx_quad_as_triangle != 0;
        let tile_attrs =
            gpu::vertex_attr_array![4=>Uint32,0=>Sint32x4,1=>Float32x4,2=>Float32x4,3=>Float32x4];
        let quad_attrs = gpu::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Unorm8x4];
        // Software rasterizers can change derivative rounding with early
        // depth tests. Keep their original color-only pass.
        let depth = samples == 1
            && !strict
            && api == gpu::Backends::VULKAN
            && info.device_type != gpu::DeviceType::Cpu
            && matches!(
                format,
                gpu::TextureFormat::Rgba8Unorm | gpu::TextureFormat::Bgra8Unorm
            );
        let tile_layout = depth.then(|| occlusion::layout(&device, true));
        let quad_layout = depth.then(|| occlusion::layout(&device, false));
        let make_pipeline = |tiles: bool, with_depth: bool| {
            device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
                label: Some("Rivive 2D"),
                layout: if tiles {
                    tile_layout.as_ref()
                } else {
                    quad_layout.as_ref()
                },
                vertex: gpu::VertexState {
                    module: &shader,
                    entry_point: Some(if tiles { "tile_vertex" } else { "vertex" }),
                    compilation_options: gpu::PipelineCompilationOptions {
                        constants: &[
                            ("triangles", f64::from(triangles)),
                            ("masked", f64::from(with_depth)),
                        ],
                        ..Default::default()
                    },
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
                    compilation_options: gpu::PipelineCompilationOptions {
                        constants: &[("lod_bias", f64::from(lod_bias) / 1000.)],
                        ..Default::default()
                    },
                    targets: &[Some(gpu::ColorTargetState {
                        format,
                        blend: Some(gpu::BlendState::ALPHA_BLENDING),
                        write_mask: gpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: with_depth.then(|| gpu::DepthStencilState {
                    format: gpu::TextureFormat::Depth16Unorm,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(gpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: gpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = make_pipeline(false, false);
        let tile_pipeline = make_pipeline(true, false);
        let mask = tile_layout.as_ref().map(|layout| occlusion::Pipelines {
            background: rivive_background::Background::new(&device, format, layout, triangles),
            quads: make_pipeline(false, true),
            tiles: make_pipeline(true, true),
        });
        let internal = pollster::block_on(compiler.pop());
        if let Some(error) = internal.or(pollster::block_on(validation.pop())) {
            bail!("2D pipeline unavailable: {error}");
        }
        let layout = pipeline.get_bind_group_layout(0);
        let sampler = |mode| {
            device.create_sampler(&gpu::SamplerDescriptor {
                address_mode_u: mode,
                address_mode_v: mode,
                mag_filter: gpu::FilterMode::Linear,
                min_filter: gpu::FilterMode::Linear,
                mipmap_filter: gpu::MipmapFilterMode::Linear,
                ..Default::default()
            })
        };
        let repeat = sampler(gpu::AddressMode::Repeat);
        let sampler = sampler(gpu::AddressMode::ClampToEdge);
        let (vertices, indices) = buffers(&device, 4096);
        Ok(Self {
            render_threads: (options.gfx_render_thread_count as usize).clamp(
                1,
                std::thread::available_parallelism().map_or(1, usize::from),
            ),
            quad_as_triangle: options.gfx_quad_as_triangle != 0,
            format,
            fast: surface.as_ref().map(|s| s.config.present_mode),
            mode: surface.as_ref().map(|s| s.config.present_mode),
            backend,
            adapter_name: info.name,
            samples,
            base_level_magnification: samples == 1 && lod_bias <= 0,
            multisampled: None,
            adapters,
            uploads: prepare::uploads(&device),
            draws: DrawCache::default(),
            device,
            queue,
            submit_lock: Default::default(),
            surface,
            pipeline,
            tile_pipeline,
            mask,
            depth: None,
            quad_offset: 0,
            layout,
            sampler,
            repeat,
            vertices,
            indices,
        })
    }

    pub fn texture(&self, width: u32, height: u32, data: Option<&[u8]>, repeat: bool) -> Texture {
        self.make_texture(width, height, data, repeat, false)
    }
    pub(super) fn white(&self) -> Texture {
        self.make_texture(1, 1, Some(&[255; 4]), false, true)
    }
    fn make_texture(
        &self,
        width: u32,
        height: u32,
        data: Option<&[u8]>,
        repeat: bool,
        solid: bool,
    ) -> Texture {
        // Incremental glyph uploads only update level zero.
        let mip_level_count = if data.is_some() {
            width.max(height).ilog2() + 1
        } else {
            1
        };
        let texture = self.device.create_texture(&gpu::TextureDescriptor {
            label: Some("Rivive texture"),
            size: gpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            dimension: gpu::TextureDimension::D2,
            format: gpu::TextureFormat::Rgba8Unorm,
            mip_level_count,
            sample_count: 1,
            usage: gpu::TextureUsages::COPY_DST | gpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let bind = |mode: u32| {
            let sampling = self
                .device
                .create_buffer_init(&gpu::util::BufferInitDescriptor {
                    label: Some("Canvas sampling mode"),
                    contents: bytemuck::bytes_of(&mode),
                    usage: gpu::BufferUsages::UNIFORM,
                });
            self.device.create_bind_group(&gpu::BindGroupDescriptor {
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
                    gpu::BindGroupEntry {
                        binding: 3,
                        resource: sampling.as_entire_binding(),
                    },
                ],
            })
        };
        // See quad_color: hardware filtering, atlas filtering, solid color.
        let binding = bind(if solid {
            2
        } else {
            u32::from(mip_level_count > 1)
        });
        let repeating = (repeat && mip_level_count > 1).then(|| bind(0));
        let t = Texture {
            solids: if repeat && self.mask.is_some() {
                data.and_then(|rgba| occlusion::Atlas::new(width, height, rgba))
            } else {
                None
            },
            texture,
            binding,
            repeating,
            empty_rows: if repeat && height >= 64 && self.base_level_magnification {
                data.map_or(0, |bytes| transparent::empty_rows(width, bytes))
            } else {
                0
            },
            empty_cells: if repeat && self.samples == 1 {
                data.map_or([0; 4], |bytes| {
                    transparent::empty_cells(width, height, bytes)
                })
            } else {
                [0; 4]
            },
            size: Vec2::new(width as f32, height as f32),
        };
        if let Some(bytes) = data {
            t.upload(self, 0, 0, width, height, bytes);
            mipmap::upload(self, &t.texture, bytes);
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
        // Preserve the original IDs for editor, debug, and CPU drawing.
        let visible = transparent::without_empty_cells(tiles, atlas.empty_cells);
        let _guard = self.submit_lock.lock().unwrap();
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
            bytemuck::cast_slice(&visible),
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
        self.mode = self
            .fast
            .map(|fast| if vsync { gpu::PresentMode::Fifo } else { fast });
        if let (Some(s), Some(mode)) = (&mut self.surface, self.mode)
            && mode != s.config.present_mode
        {
            s.config.present_mode = mode;
            s.dirty = true;
        }
    }
    pub fn presentation(&self) -> &'static str {
        match self.mode {
            Some(gpu::PresentMode::Immediate) => "Immediate",
            Some(gpu::PresentMode::Mailbox) => "Mailbox",
            Some(_) => "FIFO",
            None => "Offscreen",
        }
    }
    pub(super) fn present(&mut self, frame: &Frame, size: Vec2) -> Result<bool> {
        self.present_with(frame, size, || {})
    }
    fn present_with(&mut self, frame: &Frame, size: Vec2, ready: impl FnOnce()) -> Result<bool> {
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
            let _guard = self.submit_lock.lock().unwrap();
            surface.surface.configure(&self.device, &surface.config);
            surface.dirty = false;
        }
        let target = match surface.surface.get_current_texture() {
            Status::Success(t) => t,
            Status::Suboptimal(t) => {
                surface.dirty = true;
                t
            }
            Status::Timeout | Status::Occluded => return Ok(false),
            Status::Lost => {
                surface.surface = surface.instance.create_surface(surface.window.clone())?;
                surface.dirty = true;
                return Ok(false);
            }
            Status::Outdated => {
                surface.dirty = true;
                return Ok(false);
            }
            Status::Validation => bail!("{} surface validation failed", self.backend.name),
        };
        let view = target.texture.create_view(&Default::default());
        let mode = surface.config.present_mode;
        let immediate =
            mode == gpu::PresentMode::Immediate && self.backend.api == gpu::Backends::VULKAN;
        if immediate && frame.batches.len() >= 96 {
            // Crowds switch textures frequently. After acquisition, overlap
            // encoding with the next CPU frame. Keep texture updates from
            // that frame behind this submission, just as in the small path.
            let lock = self.submit_lock.clone();
            let _guard = lock.lock().unwrap();
            ready();
            let commands = self.encode(&view, frame);
            self.queue.submit([commands]);
        } else {
            let commands = self.encode(&view, frame);
            if immediate {
                let _guard = self.submit_lock.lock().unwrap();
                ready();
                self.queue.submit([commands]);
            } else {
                self.submit(commands);
                if mode == gpu::PresentMode::Fifo {
                    if let Some(surface) = &self.surface {
                        surface.window.pre_present_notify();
                    }
                } else {
                    ready();
                }
            }
        }
        self.queue.present(target);
        Ok(true)
    }
    pub fn render(&mut self, view: &gpu::TextureView, frame: &Frame) {
        let commands = self.encode(view, frame);
        self.submit(commands);
    }
    fn encode(&mut self, view: &gpu::TextureView, frame: &Frame) -> gpu::CommandBuffer {
        let cover = frame.cover.as_ref().filter(|_| {
            frame.viewport
                == Some(Vec2::new(
                    view.texture().width() as f32,
                    view.texture().height() as f32,
                ))
        });
        if cover.is_some()
            && self
                .depth
                .as_ref()
                .is_none_or(|v| v.texture().size() != view.texture().size())
        {
            self.depth = Some(occlusion::depth(&self.device, view.texture().size()));
        }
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
        // Put transforms first: the number of tile layers usually stays
        // constant as the HUD and other dynamic geometry grow and shrink.
        // Render bundles capture vertex buffer offsets, too.
        let tiles: &[u8] = bytemuck::cast_slice(&frame.tiles);
        if self.quad_offset != tiles.len() as u64 {
            self.quad_offset = tiles.len() as u64;
            self.draws = DrawCache::default();
        }
        let quads = frame.vertices.len() / 4;
        let size = self.quad_offset + prepare::bytes(quads, self.quad_as_triangle);
        if self.quad_as_triangle {
            if size > self.vertices.size() {
                self.draws = DrawCache::default();
                self.vertices = vertex_buffer(
                    &self.device,
                    prepare::bytes(quads.next_power_of_two(), true),
                );
            }
        } else if quads as u64 * 6 * size_of::<u32>() as u64 > self.indices.size() {
            self.draws = DrawCache::default();
            (self.vertices, self.indices) = buffers(&self.device, quads.next_power_of_two() as u32);
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let vertices = if self.quad_as_triangle || size > prepare::CHUNK_SIZE {
            prepare::upload(
                &self.queue,
                &self.vertices,
                self.quad_offset,
                &frame.vertices,
                self.quad_as_triangle,
                self.render_threads,
            );
            &[][..]
        } else {
            bytemuck::cast_slice(&frame.vertices)
        };
        let (clear, mut first_index) = frame.background(view.texture());
        let cached = if cover.is_none() {
            let run = frame
                .batches
                .chunk_by(|a, b| a.clip == b.clip)
                .max_by_key(|run| run.len())
                .unwrap_or_default();
            self.cache_draws(run, first_index);
            run
        } else {
            &[]
        };
        // A bundle captures the persistent buffer. Only stream small frames
        // whose draws all bind this frame's buffer explicitly.
        let direct = (cover.is_some() || self.draws.bundle.is_none())
            && !self.quad_as_triangle
            && size <= prepare::CHUNK_SIZE
            && self
                .device
                .features()
                .contains(gpu::Features::MAPPABLE_PRIMARY_BUFFERS);
        let stream = prepare::stage(
            &mut self.uploads,
            &mut encoder,
            &self.vertices,
            tiles,
            vertices,
            direct,
        );
        self.uploads.finish_and_recall_on_submit(&encoder);
        let pipelines = cover.and(self.mask.as_ref());
        let buffer = stream.as_ref().unwrap_or(&self.vertices);
        {
            let mut start = 0;
            let mut pass = if let (Some(cover), Some(pipelines)) = (cover, pipelines) {
                let batch = &frame.batches[cover.batch];
                let layer = u64::from(batch.tile.unwrap()) * size_of::<TileInstance>() as u64;
                let sky = self.quad_offset
                    + prepare::bytes(frame.background_quads, self.quad_as_triangle);
                let mut pass = pipelines.background.begin(
                    &mut encoder,
                    view,
                    self.depth.as_ref().unwrap(),
                    rivive_background::Layer {
                        grid: &batch.binding,
                        tiles: buffer.slice(layer..self.quad_offset),
                        vertices: batch.indices.end,
                        sky: buffer.slice(sky..),
                    },
                );
                first_index += 6;
                start = cover.batch;
                // Earlier layers sit at depth 1, the selected grid uses
                // tile order, and all following layers return to depth 0.
                let screen = frame.viewport.unwrap();
                pass.set_viewport(0., 0., screen.x, screen.y, 1., 1.);
                for run in frame.batches[..start].chunk_by(|a, b| a.clip == b.clip) {
                    let [x, y, w, h] = run[0].clip;
                    pass.set_scissor_rect(x, y, w, h);
                    self.draw_batches(&mut pass, run, first_index, Some(pipelines), buffer);
                }
                pass
            } else {
                encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                    color_attachments: &[Some(gpu::RenderPassColorAttachment {
                        view: self.multisampled.as_ref().unwrap_or(view),
                        resolve_target: self.multisampled.as_ref().map(|_| view),
                        depth_slice: None,
                        ops: gpu::Operations {
                            load: gpu::LoadOp::Clear(clear),
                            store: if self.multisampled.is_some() {
                                gpu::StoreOp::Discard
                            } else {
                                gpu::StoreOp::Store
                            },
                        },
                    })],
                    ..Default::default()
                })
            };
            if let Some(size) = frame.viewport {
                pass.set_viewport(0., 0., size.x, size.y, 0., 1.);
            }
            for run in frame.batches[start..].chunk_by(|a, b| a.clip == b.clip) {
                let [x, y, w, h] = run[0].clip;
                pass.set_scissor_rect(x, y, w, h);
                if pipelines.is_none()
                    && std::ptr::eq(run, cached)
                    && let Some(bundle) = &self.draws.bundle
                {
                    pass.execute_bundles([bundle]);
                } else {
                    self.draw_batches(&mut pass, run, first_index, pipelines, buffer);
                }
            }
        }
        encoder.finish()
    }
    // Reuse commands, never pixels: all transforms, positions, text and
    // colors still come from the newly uploaded vertex and instance buffers.
    fn cache_draws(&mut self, run: &[Batch], first_index: u32) {
        if !(16..=1024).contains(&run.len()) {
            self.draws = DrawCache::default();
            return;
        }
        let cache = &mut self.draws;
        if cache.first_index != first_index
            || cache.triangles != self.quad_as_triangle
            || cache.batches != run
        {
            cache.bundle = None;
            cache.first_index = first_index;
            cache.triangles = self.quad_as_triangle;
            cache.batches.clear();
            cache.batches.extend_from_slice(run);
        } else if cache.bundle.is_none() {
            let mut encoder =
                self.device
                    .create_render_bundle_encoder(&gpu::RenderBundleEncoderDescriptor {
                        label: Some("Repeated 2D draws"),
                        color_formats: &[Some(self.format)],
                        depth_stencil: None,
                        sample_count: self.samples,
                        multiview: None,
                    });
            self.draw_batches(&mut encoder, run, first_index, None, &self.vertices);
            self.draws.bundle = Some(encoder.finish(&Default::default()));
        }
    }
    fn draw_batches<'a>(
        &'a self,
        pass: &mut impl gpu::util::RenderEncoder<'a>,
        batches: &'a [Batch],
        first_index: u32,
        pipelines: Option<&'a occlusion::Pipelines>,
        buffer: &'a gpu::Buffer,
    ) {
        if !self.quad_as_triangle {
            pass.set_index_buffer(self.indices.slice(..), gpu::IndexFormat::Uint32);
        }
        let mut pipeline = None;
        let mut bound = None;
        for b in batches {
            let tile = b.tile.is_some();
            let mut indices = b.indices.clone();
            if !tile {
                indices.start = indices.start.max(first_index);
                if indices.is_empty() {
                    continue;
                }
            }
            if pipeline != Some(tile) {
                pass.set_pipeline(if tile {
                    pipelines.map_or(&self.tile_pipeline, |p| &p.tiles)
                } else {
                    pipelines.map_or(&self.pipeline, |p| &p.quads)
                });
                pass.set_vertex_buffer(
                    0,
                    Some(if tile {
                        buffer.slice(..self.quad_offset)
                    } else {
                        buffer.slice(self.quad_offset..)
                    }),
                );
                pipeline = Some(tile);
                bound = None;
            }
            if bound != Some(&b.binding) {
                pass.set_bind_group(0, Some(&b.binding), &[]);
                bound = Some(&b.binding);
            }
            if let Some(i) = b.tile {
                pass.draw(indices, i..i + 1);
            } else if self.quad_as_triangle {
                pass.draw(indices, 0..1);
            } else {
                pass.draw_indexed(indices, 0, 0..1);
            }
        }
    }
    fn submit(&self, commands: gpu::CommandBuffer) {
        let _guard = self.submit_lock.lock().unwrap();
        self.queue.submit([commands]);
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
        let format = gpu.format;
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
        gpu.submit(encoder.finish());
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
    use super::{
        Canvas,
        canvas::{Color, WHITE},
        scene::View,
    };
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
        let gpu = Gpu::open(
            Some(Arc::new(window)),
            backend,
            "auto",
            1,
            &mut Options::default(),
            &mut Default::default(),
        )?;
        let mut canvas = Canvas::new(gpu, size)?;
        canvas.begin(size);
        canvas.clear_background(Color::from_hex(0xff0000));
        // Draw two cells between the clear and the HUD. Only the first
        // contains blue texels. The second must show the red background.
        let mut atlas = [[0, 0, 255, 0]; 16 * 16];
        atlas[1][3] = 255;
        let texture = canvas.gpu.texture(16, 16, Some(atlas.as_flattened()), true);
        let grid = canvas
            .gpu
            .tile_map(&texture, glam::uvec2(2, 1), &[[1, 8], [2, 0]])
            .unwrap();
        let view = View {
            center: size * 0.5 - Vec2::new(48., 16.),
            half: size * 0.5,
            scale: 1.,
        };
        assert!(canvas.tile_layer(
            &grid,
            view,
            glam::vec4(0., 0., size.x, size.y),
            WHITE,
            [0, 0, 2, 1]
        ));
        canvas.text("HUD", 4., 80., 16, WHITE);
        canvas.draw_rectangle(0., 0., 32., 32., Color::from_hex(0x00ff00));
        let frame = canvas.frame.borrow();
        for vsync in [true, false] {
            canvas.gpu.set_vsync(vsync);
            canvas.gpu.present(&frame, size)?;
        }
        let mut pixels = Vec::new();
        Capture::new(&canvas.gpu, 320, 200)?.render(&mut canvas.gpu, &frame, &mut pixels)?;
        assert_eq!(pixels.len(), 320 * 200 * 4);
        assert_eq!(&pixels[..4], &[0, 255, 0, 255], "{api}");
        let tile = (32 * 320 + 64) * 4;
        assert_eq!(&pixels[tile..tile + 4], &[0, 0, 255, 255], "{api}");
        let empty = tile + 32 * 4;
        assert_eq!(&pixels[empty..empty + 4], &[255, 0, 0, 255], "{api}");
        let center = (100 * 320 + 160) * 4;
        assert_eq!(&pixels[center..center + 4], &[255, 0, 0, 255], "{api}");
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn driver_versions_and_cache_keys() {
    assert_eq!(gl_version("OpenGL ES 3.2 Mesa 26.0"), Some([3, 2, 0]));
    assert_eq!(gl_version("4.6.1 NVIDIA"), Some([4, 6, 1]));
    assert_eq!(gl_version("unknown"), None);
    assert_eq!(identifier(&"я".repeat(70)).len(), 126);
}

#[cfg(test)]
#[test]
#[ignore = "requires a graphics adapter"]
fn background_clear_matches_drawn_quads() -> Result<()> {
    use super::{Canvas, canvas::Color};
    let size = Vec2::new(32., 24.);
    let mut c = Canvas::new(Gpu::new(None)?, size)?;
    c.begin(size);
    c.clear_background(Color::from_hex(0xff0000).with_alpha(0.35));
    assert_eq!(c.frame.get_mut().background_quads, 1);
    c.begin(size);
    c.clear_background(Color::from_hex(0x24ad63));
    c.draw_rectangle(2., 2., 5., 7., Color::from_hex(0x202020));
    c.clear_background(Color::from_hex(0xff0000).with_alpha(0.35));
    let frame = c.frame.get_mut();
    assert_eq!(frame.background_quads, 2);
    assert_eq!(frame.batches.len(), 1);
    for w in [32, 48] {
        let target = Capture::new(&c.gpu, w, 24)?;
        assert_eq!(
            frame.background(&target.target).1,
            if w == 32 { 12 } else { 0 }
        );
        let mut actual = Vec::new();
        target.render(&mut c.gpu, frame, &mut actual)?;
        frame.background_quads = 0;
        let mut reference = Vec::new();
        target.render(&mut c.gpu, frame, &mut reference)?;
        assert_eq!(actual, reference);
        frame.background_quads = 2;
    }
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "requires a graphics adapter"]
fn repeated_draws_use_new_vertices_and_respect_clip_changes() -> Result<()> {
    use super::{Canvas, canvas::Color};
    let size = Vec2::new(32., 24.);
    let mut c = Canvas::new(Gpu::new(None)?, size)?;
    let target = Capture::new(&c.gpu, 32, 24)?;
    c.begin(size);
    c.draw_rectangle(0., 0., 32., 24., Color::from_hex(0xff0000));
    let frame = c.frame.get_mut();
    // The test clips every quad, including the initial canvas background.
    frame.background_quads = 0;
    frame.batches[0].clip = [0, 0, 16, 24];
    frame.batches.resize(17, frame.batches[0].clone());
    frame.batches[16].clip = [24, 0, 8, 24];
    let mut out = Vec::new();
    target.render(&mut c.gpu, frame, &mut out)?;
    assert!(c.gpu.draws.bundle.is_none());
    assert_eq!(&out[..4], &[255, 0, 0, 255]);
    for vertex in &mut frame.vertices {
        vertex.color = [0, 255, 0, 255];
    }
    out.clear();
    target.render(&mut c.gpu, frame, &mut out)?;
    assert!(c.gpu.draws.bundle.is_some());
    assert_eq!(&out[..4], &[0, 255, 0, 255]);
    assert_eq!(out[20 * 4 + 1], 0);
    assert_eq!(out[28 * 4 + 1], 255);
    for batch in &mut frame.batches[..16] {
        batch.clip = [16, 0, 8, 24];
    }
    out.clear();
    target.render(&mut c.gpu, frame, &mut out)?;
    assert!(c.gpu.draws.bundle.is_none());
    assert_eq!(out[1], 0);
    assert_eq!(out[20 * 4 + 1], 255);
    // Narrow background scissors can leave the reusable run in the middle.
    // The first and last draw must retain their own scissors and order.
    frame.batches.insert(0, frame.batches[16].clone());
    frame.batches[0].clip = [0, 0, 8, 24];
    for channel in [0, 2] {
        for vertex in &mut frame.vertices {
            vertex.color = [0, 0, 0, 255];
            vertex.color[channel] = 255;
        }
        out.clear();
        target.render(&mut c.gpu, frame, &mut out)?;
        assert!(c.gpu.draws.bundle.is_some());
        for x in 0..32 {
            assert_eq!(
                out[x * 4 + channel],
                if (8..16).contains(&x) { 0 } else { 255 }
            );
        }
    }
    // Same batches, different vertex offset. Replaying a stale bundle
    // would read a transform as the first vertices.
    frame.tiles.push(bytemuck::Zeroable::zeroed());
    let mut shifted = Vec::new();
    target.render(&mut c.gpu, frame, &mut shifted)?;
    assert!(c.gpu.draws.bundle.is_none());
    assert_eq!(shifted, out);
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "requires a graphics adapter"]
fn render_options_pixels() -> Result<()> {
    let mut cache = Default::default();
    let mut draw = |bias, triangles, threads| -> Result<Vec<u8>> {
        let mut options = Options {
            gfx_gl_texture_lod_bias: bias,
            gfx_quad_as_triangle: triangles,
            gfx_render_thread_count: threads,
            ..Default::default()
        };
        let mut gpu =
            Gpu::with_adapter(None, Backend::default(), "auto", &mut options, &mut cache)?;
        if gpu.backend.api == gpu::Backends::GL {
            assert_eq!(options.gfx_3d_texture_analysis_ran, 1);
        }
        let pixels: Vec<u8> = (0..256)
            .flat_map(|i| {
                if i % 16 < 8 {
                    [255, 0, 0, 255]
                } else {
                    [0, 0, 255, 255]
                }
            })
            .collect();
        let texture = gpu.texture(16, 16, Some(&pixels), false);
        let mut frame = Frame::default();
        // Include enough quads to exercise worker uploads and buffer growth.
        for i in 0..9000 {
            for [x, y] in [[0., 0.], [1., 0.], [0., 1.], [1., 1.]] {
                frame.vertices.push(Vertex {
                    position: [x * 2. - 1. + if i == 8999 { 0. } else { 4. }, y * 2. - 1.],
                    uv: [x, y],
                    color: [255; 4],
                });
            }
        }
        frame.batches.push(Batch {
            tile: None,
            binding: texture.binding,
            clip: [0, 0, 16, 16],
            indices: 0..54000,
        });
        let mut out = Vec::new();
        Capture::new(&gpu, 16, 16)?.render(&mut gpu, &frame, &mut out)?;
        Ok(out)
    };
    let normal = draw(0, 0, 1)?;
    assert_eq!(normal, draw(0, 1, 3)?);
    assert_eq!(&normal[..4], &[255, 0, 0, 255]);
    let blurred = draw(5000, 0, 3)?;
    assert!(blurred[0].abs_diff(128) <= 1 && blurred[2].abs_diff(128) <= 1);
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
    let custom = std::env::var_os("RIVIVE_BENCH_DEMO");
    let tutorial = custom.is_none();
    let path = custom.unwrap_or_else(|| "tests/fixtures/ddnet7_81a2cb137.demo".into());
    let size = Vec2::new(1280., 800.);
    let captures = std::env::var_os("RIVIVE_BENCH_CAPTURE");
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
    // Loading the map resets Controls, including the manual zoom override.
    renderer.canvas.begin(size);
    app.play(&mut renderer, None, Some(Duration::ZERO))?;
    app.keys.camera.cl_smooth_zoom_time = 0;
    app.controls.manual_zoom = true;
    for zoom in [1., 2., 4.] {
        app.zoom = zoom;
        for count in [32, 600] {
            let mut timings = Vec::with_capacity(count);
            let start = Instant::now();
            let mut cpu = Duration::ZERO;
            for _ in 0..count {
                let t = Instant::now();
                renderer.canvas.begin(size);
                app.play(&mut renderer, None, Some(Duration::ZERO))?;
                let elapsed = t.elapsed();
                cpu += elapsed;
                timings.push(elapsed);
                let c = &mut renderer.canvas;
                c.gpu.render(&target.view, c.frame.get_mut());
            }
            // Native GL caps each fence wait at u32::MAX nanoseconds, even
            // for an indefinite wait. A software adapter can queue more work.
            let deadline = Instant::now() + Duration::from_secs(60);
            loop {
                match renderer
                    .canvas
                    .gpu
                    .device
                    .poll(gpu::PollType::wait_indefinitely())
                {
                    Err(gpu::PollError::Timeout) if Instant::now() < deadline => continue,
                    result => {
                        result?;
                        break;
                    }
                }
            }
            if count > 32 {
                let elapsed = start.elapsed().as_secs_f64();
                timings.sort_unstable();
                let actual = app.view_zoom();
                assert_eq!(actual, zoom);
                let c = &mut renderer.canvas;
                if let Some(dir) = &captures {
                    let mut pixels = Vec::new();
                    target.render(&mut c.gpu, c.frame.get_mut(), &mut pixels)?;
                    image::save_buffer(
                        Path::new(dir).join(format!("zoom-{zoom}.png")),
                        &pixels,
                        1280,
                        800,
                        image::ColorType::Rgba8,
                    )?;
                }
                let f = renderer.canvas.frame.borrow();
                if tutorial {
                    assert!(
                        app.map.is_some() && !f.tiles.is_empty(),
                        "missing Tutorial layers"
                    );
                }
                println!(
                    "zoom {actual}x, {} dynamic quads, {} batches, {} tile layers, CPU {:.1} µs (p95 {:.1} µs), GPU completed {:.0} frames/s",
                    f.vertices.len() / 4,
                    f.batches.len(),
                    f.tiles.len(),
                    cpu.as_secs_f64() * 1e6 / count as f64,
                    timings[count * 95 / 100].as_secs_f64() * 1e6,
                    count as f64 / elapsed
                );
            }
        }
    }
    Ok(())
}
