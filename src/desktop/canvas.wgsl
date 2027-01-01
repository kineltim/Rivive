struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) tint: vec4f,
    @location(2) corner: vec2f,
}

override lod_bias: f32 = -0.5;
override triangles: bool = false;
override masked: bool = false;

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var filtering: sampler;
// GLES lacks textureNumLevels. Glyph atlases are updated only at level zero.
@group(0) @binding(3) var<uniform> sampling_mode: u32;

// Two triangles: top-left, top-right, bottom-right, top-left, bottom-right,
// bottom-left. Avoid dynamically indexing a function-local array in SPIR-V.
fn triangle_corner(id: u32) -> vec2f {
    let i = id % 6u;
    let right = i == 1u || i == 2u || i == 4u;
    let bottom = i == 2u || i >= 4u;
    return select(vec2f(0.), vec2f(1.), vec2<bool>(right, bottom));
}

@vertex
fn vertex(@builtin(vertex_index) id: u32, @location(0) position: vec2f, @location(1) uv: vec2f,
          @location(2) tint: vec4f) -> VertexOutput {
    let indexed = vec2f(f32(id & 1u), f32((id >> 1u) & 1u));
    let corner = select(indexed, triangle_corner(id), triangles);
    return VertexOutput(vec4f(position, 0.0, 1.0), uv, tint, corner);
}

// Keep both trilinear taps inside the sprite. A coarse mip texel must
// contain only pixels of this sprite, including for unaligned rectangles.
fn atlas_sample(uv: vec2f, lo: vec2f, hi: vec2f, footprint: f32) -> vec4f {
    let size = vec2f(textureDimensions(image));
    let bounds_min = floor(lo * size + 0.001);
    let bounds_max = ceil(hi * size - 0.001);
    let extent = bounds_max - bounds_min;
    let limit = floor(log2(max(1., min(extent.x, extent.y))));
    var lod = clamp(log2(max(footprint, 0.000001)) + lod_bias, 0., limit);
    while lod > 0. {
        let step = exp2(ceil(lod));
        let first = (ceil(bounds_min / step) + 0.5) * step;
        let last = (floor(bounds_max / step) - 0.5) * step;
        if all(first <= last) && all(size % step == vec2f(0.)) {
            return textureSampleLevel(image, filtering, clamp(uv, first / size, last / size), lod);
        }
        lod = ceil(lod) - 1.;
    }
    let safe = clamp(uv, (bounds_min + 0.5) / size, (bounds_max - 0.5) / size);
    return textureSampleLevel(image, filtering, safe, 0.);
}

fn quad_color(v: VertexOutput) -> vec4f {
    if sampling_mode == 2u { return v.tint; }
    let sampled = textureSampleBias(image, filtering, v.uv, lod_bias);
    if sampling_mode == 0u { return sampled * v.tint; }
    // Both indexed triangles contain corners (0,0) and (1,1). Recover
    // their UVs even for rotated and flipped sprites, without extra vertex data.
    let dx = dpdx(v.corner);
    let dy = dpdy(v.corner);
    let du = dpdx(v.uv);
    let dv = dpdy(v.uv);
    let det = dx.x * dy.y - dx.y * dy.x;
    if det == 0. { return sampled * v.tint; }
    let u = (dy.y * du - dx.y * dv) / det;
    let w = (dx.x * dv - dy.x * du) / det;
    let a = v.uv - v.corner.x * u - v.corner.y * w;
    let b = a + u + w;
    let lo = min(a, b);
    let hi = max(a, b);
    // Full images, wrapping UVs and freeform map quads use hardware LOD.
    if any(lo < vec2f(-0.0001)) || any(hi > vec2f(1.0001)) ||
       all(hi - lo >= vec2f(0.9999)) || any(hi - lo < vec2f(0.00001)) ||
       min(abs(u.x) + abs(w.y), abs(u.y) + abs(w.x)) > 0.0001 {
        return sampled * v.tint;
    }
    let size = vec2f(textureDimensions(image));
    return atlas_sample(v.uv, max(lo, vec2f(0.)), min(hi, vec2f(1.)),
                        max(length(du * size), length(dv * size))) * v.tint;
}

@fragment
fn fragment(v: VertexOutput) -> @location(0) vec4f {
    return quad_color(v);
}

// DDNet colors and PNG samples are already display encoded.
@fragment
fn fragment_srgb(v: VertexOutput) -> @location(0) vec4f {
    return to_linear(quad_color(v));
}

fn to_linear(c: vec4f) -> vec4f {
    let linear = select(pow((c.rgb + 0.055) / 1.055, vec3f(2.4)),
                        c.rgb / 12.92, c.rgb <= vec3f(0.04045));
    return vec4f(linear, c.a);
}

// At normal scales the vertex shader rejects empty tiles. At overview
// scales a single quad covers a layer and each pixel looks up its own cell.
@group(0) @binding(2) var tile_map: texture_2d<u32>;

struct TileOutput {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) tint: vec4f,
    @location(2) @interpolate(flat) overview: u32,
}

fn map_cell(tile: vec2i) -> vec2u {
    let at = clamp(tile, vec2i(0), vec2i(textureDimensions(tile_map)) - vec2i(1));
    return textureLoad(tile_map, at, 0).rg;
}

fn atlas_uv(cell: vec2u, corner: vec2f) -> vec2f {
    var uv = corner;
    if (cell.y & 8u) != 0u { uv = vec2f(uv.y, 1. - uv.x); }
    if (cell.y & 1u) != 0u { uv.x = 1. - uv.x; }
    if (cell.y & 2u) != 0u { uv.y = 1. - uv.y; }
    let base = vec2f(f32(cell.x % 16u), f32(cell.x / 16u));
    return (base + uv * 0.98 + vec2f(0.01)) / 16.;
}

// The mask covers at most 8192 cells. Later cells win even when adjacent
// edges round to the same sample. Reserve 0 for foreground and 1 for sky.
fn tile_depth(index: i32) -> f32 {
    return 0.75 - f32(index) / 16384.;
}

fn tile_position(tile: vec2i, corner: vec2f, camera: vec4f, ndc: vec4f) -> vec2f {
    let pos = (vec2f(tile) * 32. - camera.xy) * camera.z + corner * camera.w;
    return pos * ndc.xy + ndc.zw;
}

@vertex
fn tile_vertex(@builtin(vertex_index) vertex_id: u32, @location(4) solid_id: u32,
               @location(0) bounds: vec4i, @location(1) camera: vec4f,
               @location(2) ndc: vec4f, @location(3) color: vec4f) -> TileOutput {
    let corner = triangle_corner(vertex_id);
    if camera.w == 0. {
        let coord = vec2f(bounds.xy) + corner * vec2f(bounds.zw);
        let pos = (coord * 32. - camera.xy) * camera.z;
        return TileOutput(vec4f(pos * ndc.xy + ndc.zw, 0., 1.), coord, color, 1u);
    }
    let index = i32(vertex_id / 6u);
    let tile = bounds.xy + vec2i(index % bounds.z, index / bounds.z);
    let cell = map_cell(tile);
    let fill = select(0u, solid_id & 255u, masked);
    if cell.x == 0u || cell.x == fill {
        return TileOutput(vec4f(2.,2.,0.,1.), vec2f(0.), vec4f(0.), 0u);
    }
    let pos = tile_position(tile, corner, camera, ndc);
    let depth = select(0., tile_depth(index), fill != 0u);
    return TileOutput(vec4f(pos, depth, 1.), atlas_uv(cell, corner), color, 0u);
}

struct MaskOutput {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) color: vec4f,
}

@vertex
fn mask_vertex(@builtin(vertex_index) vertex_id: u32,
               @location(4) fill: u32, @location(0) bounds: vec4i,
               @location(1) camera: vec4f, @location(2) ndc: vec4f) -> MaskOutput {
    let index = i32(vertex_id / 6u);
    let tile = bounds.xy + vec2i(index % bounds.z, index / bounds.z);
    if map_cell(tile).x != (fill & 255u) {
        return MaskOutput(vec4f(2.,2.,0.,1.),vec4f(0.));
    }
    let pos = tile_position(tile, triangle_corner(vertex_id), camera, ndc);
    let color = unpack4x8unorm((fill >> 8u) | 0xff000000u);
    return MaskOutput(vec4f(pos, tile_depth(index), 1.), color);
}

@fragment
fn mask_fragment(v: MaskOutput) -> @location(0) vec4f { return v.color; }

struct SkyOutput {
    @builtin(position) position: vec4f,
    @location(0) color: vec4f,
}

// These two triangles complete the full attachment write in Background::begin.
// Each outer edge must stay beyond the viewport, independently of vertex data.
@vertex
fn sky_vertex(@builtin(vertex_index) id: u32,
              @location(0) p0: vec2u, @location(1) c0: vec4f,
              @location(2) p1: vec2u, @location(3) c1: vec4f,
              @location(4) p2: vec2u, @location(5) c2: vec4f,
              @location(6) p3: vec2u, @location(7) c3: vec4f) -> SkyOutput {
    let corner = triangle_corner(id);
    let right = corner.x == 1.;
    let bottom = corner.y == 1.;
    let pos = select(select(p0, p1, right), select(p2, p3, right), bottom);
    let tint = select(select(c0, c1, right), select(c2, c3, right), bottom);
    let side = (corner * 2. - 1.) * vec2f(1., -1.);
    // Bound the magnitude as integers before interpreting any float bits,
    // including NaNs. The vertex index alone determines the quadrant.
    let magnitude = clamp(pos & vec2u(0x7fffffffu), vec2u(bitcast<u32>(1.01f)), vec2u(bitcast<u32>(16.f)));
    return SkyOutput(vec4f(side * bitcast<vec2f>(magnitude), 1., 1.), tint);
}

@fragment
fn sky_fragment(v: SkyOutput) -> @location(0) vec4f { return v.color; }

fn tile_color(v: TileOutput) -> vec4f {
    // Measure the continuous coordinates before the overview cell lookup.
    let size = vec2f(textureDimensions(image));
    let scale = select(1., 0.98 / 16., v.overview != 0u);
    let footprint = max(length(dpdx(v.uv) * size), length(dpdy(v.uv) * size)) * scale;
    var uv = v.uv;
    if v.overview != 0u {
        let cell = map_cell(vec2i(floor(uv)));
        if cell.x == 0u { return vec4f(0.); }
        uv = atlas_uv(cell, fract(uv));
    }
    let lo = floor(uv * 16.) / 16.;
    // On power-of-two atlases all cell boundaries stay aligned down to
    // one texel per cell. Clamp to half a texel of the coarser trilinear tap
    // directly, without searching for a usable mip level per fragment.
    let dim = textureDimensions(image);
    if all(dim >= vec2u(16u)) && all((dim & (dim - vec2u(1u))) == vec2u(0u)) {
        let limit = floor(log2(min(size.x, size.y) / 16.));
        let lod = clamp(log2(max(footprint, 0.000001)) + lod_bias, 0., limit);
        let inset = 0.5 * exp2(ceil(lod)) / size;
        let safe = clamp(uv, lo + inset, lo + vec2f(1. / 16.) - inset);
        return textureSampleLevel(image, filtering, safe, lod) * v.tint;
    }
    return atlas_sample(uv, lo, lo + vec2f(1. / 16.), footprint) * v.tint;
}

@fragment
fn tile_fragment(v: TileOutput) -> @location(0) vec4f {
    return tile_color(v);
}

@fragment
fn tile_fragment_srgb(v: TileOutput) -> @location(0) vec4f {
    return to_linear(tile_color(v));
}
