//! Initialize a Vulkan color attachment from opaque tiles and a sky quad.
//! Keep the load token, shaders and both pipelines private: callers can only
//! continue the pass after all color samples have been written.
use wgpu::*;

pub const VERTEX_BYTES: u64 = 20;
pub const TILE_BYTES: u64 = 68;

#[derive(Clone)]
pub struct Background {
    tiles: RenderPipeline,
    sky: RenderPipeline,
}

pub struct Layer<'a> {
    pub grid: &'a BindGroup,
    pub tiles: BufferSlice<'a>,
    pub vertices: u32,
    pub sky: BufferSlice<'a>,
}

impl Background {
    pub fn new(
        device: &Device,
        format: TextureFormat,
        layout: &PipelineLayout,
        triangles: bool,
    ) -> Self {
        let shader = device.create_shader_module(include_wgsl!("../../canvas.wgsl"));
        let pipeline = |tiles: bool, vertex, fragment, buffer| {
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(vertex),
                layout: tiles.then_some(layout),
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: &[Some(buffer)],
                },
                fragment: Some(FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(ColorTargetState {
                        format,
                        blend: None,
                        write_mask: ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: Some(DepthStencilState {
                    format: TextureFormat::Depth16Unorm,
                    depth_write_enabled: Some(tiles),
                    depth_compare: Some(CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let tile = vertex_attr_array![4=>Uint32,0=>Sint32x4,1=>Float32x4,2=>Float32x4,3=>Float32x4];
        // The sky consumes one complete quad as instance data. Fetch the
        // same four corners from either the indexed or expanded upload.
        let corners = if triangles {
            [0, 1, 5, 2]
        } else {
            [0, 1, 2, 3]
        };
        let sky: [VertexAttribute; 8] = std::array::from_fn(|i| {
            let tint = i % 2 == 1;
            VertexAttribute {
                format: if tint {
                    VertexFormat::Unorm8x4
                } else {
                    VertexFormat::Uint32x2
                },
                offset: corners[i / 2] * VERTEX_BYTES + if tint { 16 } else { 0 },
                shader_location: i as u32,
            }
        });
        Self {
            tiles: pipeline(
                true,
                "mask_vertex",
                "mask_fragment",
                VertexBufferLayout {
                    array_stride: TILE_BYTES,
                    step_mode: VertexStepMode::Instance,
                    attributes: &tile,
                },
            ),
            sky: pipeline(
                false,
                "sky_vertex",
                "sky_fragment",
                VertexBufferLayout {
                    array_stride: VERTEX_BYTES * if triangles { 6 } else { 4 },
                    step_mode: VertexStepMode::Instance,
                    attributes: &sky,
                },
            ),
        }
    }

    pub fn begin<'a>(
        &self,
        encoder: &'a mut CommandEncoder,
        color: &TextureView,
        depth: &TextureView,
        layer: Layer<'_>,
    ) -> RenderPass<'a> {
        // SAFETY: Depth starts at 1. Every passing tile writes both depth
        // and RGBA without blending. The sky at depth 1 then writes every
        // other pixel without blending. sky_vertex bounds the four corners
        // outside the viewport even for malformed inputs. No scissor, cull,
        // discard or sample mask can leave an uncovered pixel. The caller
        // cannot supply either pipeline or issue intervening commands.
        let load = LoadOp::DontCare(unsafe { LoadOpDontCare::enabled() });
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: color,
                resolve_target: None,
                depth_slice: None,
                ops: Operations {
                    load,
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(1.),
                    store: StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.tiles);
        pass.set_bind_group(0, layer.grid, &[]);
        pass.set_vertex_buffer(0, layer.tiles);
        pass.draw(0..layer.vertices, 0..1);
        pass.set_pipeline(&self.sky);
        pass.set_vertex_buffer(0, layer.sky);
        pass.draw(0..6, 0..1);
        pass
    }
}
