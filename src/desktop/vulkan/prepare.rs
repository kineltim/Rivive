use super::{Vertex, gpu};
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::cell::RefCell;

// Batch ranges always count six corners, including in the non-indexed path.
pub(super) const CORNERS: [usize; 6] = [0, 1, 3, 0, 3, 2];
const MIN_QUADS_PER_THREAD: usize = 4096;
// Keep a crowded frame (skin parts, names and effects) in one upload.
// On devices with mappable vertex buffers this also avoids a GPU copy.
pub(super) const CHUNK_SIZE: u64 = 256 * 1024;

pub(super) fn uploads(device: &gpu::Device) -> gpu::util::StagingBelt {
    let mut usage = gpu::BufferUsages::COPY_SRC;
    if device
        .features()
        .contains(gpu::Features::MAPPABLE_PRIMARY_BUFFERS)
    {
        usage |= gpu::BufferUsages::VERTEX;
    }
    gpu::util::StagingBelt::new_with_buffer_usages(device.clone(), CHUNK_SIZE, usage)
}

pub(super) fn stage(
    uploads: &mut gpu::util::StagingBelt,
    encoder: &mut gpu::CommandEncoder,
    target: &gpu::Buffer,
    tiles: &[u8],
    vertices: &[u8],
    direct: bool,
) -> Option<gpu::Buffer> {
    let size = gpu::BufferSize::new((tiles.len() + vertices.len()) as u64)?;
    // One allocation per frame. finish_and_recall_on_submit unmaps it
    // before drawing and only recycles it after the GPU has finished.
    let (mut dst, stream) = if direct {
        let slice = uploads.allocate(size, gpu::BufferSize::new(gpu::MAP_ALIGNMENT).unwrap());
        assert_eq!(slice.offset(), 0);
        (
            slice.get_mapped_range_mut().unwrap(),
            Some(slice.buffer().clone()),
        )
    } else {
        (uploads.write_buffer(encoder, target, 0, size), None)
    };
    dst.slice(..tiles.len()).copy_from_slice(tiles);
    dst.slice(tiles.len()..).copy_from_slice(vertices);
    stream
}

pub(super) fn bytes(quads: usize, triangles: bool) -> u64 {
    let stride = if triangles { 6 } else { 4 };
    quads as u64 * stride * size_of::<Vertex>() as u64
}

fn expand(src: &[Vertex], mut dst: gpu::WriteOnly<'_, [u8]>) {
    let stride = size_of::<[Vertex; 6]>();
    for (i, quad) in src.as_chunks::<4>().0.iter().enumerate() {
        let vertices = CORNERS.map(|corner| quad[corner]);
        dst.slice(i * stride..(i + 1) * stride)
            .copy_from_slice(bytemuck::bytes_of(&vertices));
    }
}

fn chunks(src: &[Vertex], threads: usize, write: impl Fn(usize, &[Vertex]) + Sync) {
    let quads = src.len() / 4;
    if threads <= 1 || quads < 2 * MIN_QUADS_PER_THREAD {
        return write(0, src);
    }

    // Keep workers across frames on this render thread. Cache creation failures
    // too, so a system thread limit doesn't cause retries on every frame.
    thread_local! {
        static POOL: RefCell<(usize, Option<ThreadPool>)> = const { RefCell::new((0, None)) };
    }
    POOL.with_borrow_mut(|(configured, pool)| {
        if *configured != threads {
            *configured = threads;
            *pool = ThreadPoolBuilder::new()
                .num_threads(threads - 1)
                .thread_name(|i| format!("render-{i}"))
                .build()
                .ok();
        }
        let Some(pool) = pool else {
            return write(0, src);
        };
        let parts = (pool.current_num_threads() + 1).min(quads / MIN_QUADS_PER_THREAD);
        let step = quads.div_ceil(parts);
        // The caller handles the first chunk and waits before submitting the pass.
        let write = &write;
        pool.in_place_scope(|scope| {
            let (first, rest) = src.split_at(step * 4);
            for (i, chunk) in rest.chunks(step * 4).enumerate() {
                scope.spawn(move |_| write((i + 1) * step, chunk));
            }
            write(0, first);
        });
    });
}

pub(super) fn upload(
    queue: &gpu::Queue,
    buffer: &gpu::Buffer,
    base: u64,
    src: &[Vertex],
    triangles: bool,
    threads: usize,
) {
    if src.is_empty() {
        return;
    }
    debug_assert!(src.len().is_multiple_of(4));
    chunks(src, threads, |start, chunk| {
        let offset = base + bytes(start, triangles);
        if triangles {
            let size = gpu::BufferSize::new(bytes(chunk.len() / 4, true)).unwrap();
            let mut view = queue
                .write_buffer_with(buffer, offset, size)
                .expect("quad staging buffer");
            expand(chunk, view.slice(..));
        } else {
            queue.write_buffer(buffer, offset, bytemuck::cast_slice(chunk));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn offscreen_upload_modes_match() -> anyhow::Result<()> {
        use super::super::{Capture, Frame, Gpu, TileInstance};
        use crate::desktop::{Canvas, canvas::Color};
        use bytemuck::Zeroable;
        let mut canvas = Canvas::new(Gpu::new(None)?, glam::Vec2::splat(128.))?;
        for i in 0..128 * 128 {
            canvas.draw_rectangle(
                (i % 128) as f32,
                (i / 128) as f32,
                1.,
                1.,
                Color::from_hex(0xff0000 | i),
            );
        }
        let target = Capture::new(&canvas.gpu, 128, 128)?;
        let mut reference = Vec::new();
        for (triangles, threads, layers) in [
            (true, 1, 0),
            (false, 3, 5),
            (true, 3, Frame::MAX_TILE_LAYERS),
            (false, 1, 0),
        ] {
            // Pad the buffer with transforms without drawing additional
            // layers. The first quad must still follow the last transform.
            canvas
                .frame
                .get_mut()
                .tiles
                .resize(layers, TileInstance::zeroed());
            canvas.gpu.quad_as_triangle = triangles;
            canvas.gpu.render_threads = threads;
            let mut out = Vec::new();
            target.render(&mut canvas.gpu, canvas.frame.get_mut(), &mut out)?;
            assert_eq!(out[0], 255);
            if reference.is_empty() {
                reference = out;
            } else {
                assert_eq!(out, reference);
            }
        }
        // Alternate small direct draws and uploads above the belt limit.
        // Reusing the wrong buffer or an old quad offset changes the first
        // pixel even when the draw commands are otherwise identical.
        for i in 0..12 {
            canvas.begin(glam::Vec2::splat(128.));
            let red = 41 + i;
            canvas.draw_rectangle(0., 0., 128., 128., Color::from_hex(red << 16));
            let f = canvas.frame.get_mut();
            let limit = (CHUNK_SIZE - bytes(1, false)) as usize / size_of::<TileInstance>();
            let count = match i % 3 {
                0 => limit + 1,
                1 => limit,
                _ => i as usize,
            };
            f.tiles.resize(count, TileInstance::zeroed());
            let mut out = Vec::new();
            target.render(&mut canvas.gpu, f, &mut out)?;
            assert_eq!(&out[..4], &[red as u8, 0, 0, 255]);
        }
        Ok(())
    }

    #[test]
    fn parallel_chunks_preserve_quad_order_and_diagonal() {
        let quads = 3 * MIN_QUADS_PER_THREAD + 7;
        let src: Vec<_> = (0..quads * 4)
            .map(|i| Vertex {
                position: [i as f32, 0.],
                uv: [0.; 2],
                color: (i as u32).to_le_bytes(),
            })
            .collect();
        for triangles in [false, true] {
            let dst = Mutex::new(vec![0; bytes(quads, triangles) as usize]);
            chunks(&src, 3, |start, chunk| {
                let offset = bytes(start, triangles) as usize;
                let len = bytes(chunk.len() / 4, triangles) as usize;
                let mut dst = dst.lock().unwrap();
                let slice = &mut dst[offset..offset + len];
                if triangles {
                    expand(chunk, slice.into());
                } else {
                    slice.copy_from_slice(bytemuck::cast_slice(chunk));
                }
            });
            let dst = dst.into_inner().unwrap();
            let order: &[usize] = if triangles {
                &[0, 1, 3, 0, 3, 2]
            } else {
                &[0, 1, 2, 3]
            };
            for (i, vertex) in dst
                .as_chunks::<{ size_of::<Vertex>() }>()
                .0
                .iter()
                .enumerate()
            {
                let expected = src[i / order.len() * 4 + order[i % order.len()]];
                assert_eq!(vertex, bytemuck::bytes_of(&expected));
            }
        }
    }
}
