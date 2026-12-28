//! Diagnostic bounds from DDNet's render_layer.cpp and envelope_extrema.cpp.
use super::*;
use crate::desktop::settings::Options;

#[derive(Clone, Copy, Default)]
pub(super) struct Debug {
    pub groups: bool,
    pub tiles: bool,
    pub quads: bool,
    pub clusters: bool,
}

impl From<&Options> for Debug {
    fn from(o: &Options) -> Self {
        Self {
            groups: o.dbg_render_group_clips != 0,
            tiles: o.dbg_render_tile_clips != 0,
            quads: o.dbg_render_quad_clips != 0,
            clusters: o.dbg_render_cluster_clips != 0,
        }
    }
}

type Bounds = [Vec2; 2];
fn union(a: Bounds, b: Bounds) -> Bounds {
    [a[0].min(b[0]), a[1].max(b[1])]
}

#[derive(Clone, Copy, Default)]
pub(super) struct Motion {
    offset: Bounds,
    rotating: bool,
}

pub(super) fn extrema(points: &[Point]) -> Option<Motion> {
    let first = points.first()?.values.truncate().truncate();
    let mut offset = [first; 2];
    let mut rotating = false;
    for (i, p) in points.iter().enumerate() {
        rotating |= p.values.z != 0.;
        let pos = p.values.truncate().truncate();
        offset = union(offset, [pos; 2]);
        if i > 0 && points[i - 1].curve == 5 {
            offset = union(
                offset,
                [pos + p.tangents.as_ref()?.in_y.truncate().truncate(); 2],
            );
        }
        if i + 1 < points.len() && p.curve == 5 {
            offset = union(
                offset,
                [pos + p.tangents.as_ref()?.out_y.truncate().truncate(); 2],
            );
        }
    }
    Some(Motion { offset, rotating })
}

pub(super) struct Cluster {
    start: usize,
    grouped: bool,
    bounds: Bounds,
}

pub(super) fn clusters(quads: &[Quad], motion: &[Option<Motion>]) -> Vec<Cluster> {
    let mut result = Vec::new();
    let mut start = 0;
    while let Some(first) = quads.get(start) {
        let mut grouped = true;
        let mut end = start;
        for q in &quads[start..] {
            let same = grouped && q.pos_env == first.pos_env && q.color_env == first.color_env;
            // Only a shared envelope can extend a batch beyond 256 quads.
            if !same && end - start >= 256 {
                break;
            }
            grouped = same;
            end += 1;
        }
        let bounds = quads[start..end].iter().try_fold(None, |bounds, q| {
            let m = if q.pos_env[0] == -1 {
                Motion::default()
            } else {
                (*motion.get(q.pos_env[0] as usize)?)?
            };
            let [lo, hi] = if m.rotating {
                let radius = q
                    .points
                    .iter()
                    .map(|p| p.distance(q.pivot))
                    .fold(0., f32::max);
                [q.pivot - radius, q.pivot + radius]
            } else {
                q.bounds
            };
            let current = [lo + m.offset[0], hi + m.offset[1]];
            Some(Some(bounds.map_or(current, |b| union(b, current))))
        });
        if let Some(Some(bounds)) = bounds {
            result.push(Cluster {
                start,
                grouped,
                bounds,
            });
        }
        start = end;
    }
    result
}

pub(super) fn draw(c: &Canvas, camera: View, clip: Vec4, bounds: Bounds, rgb: u32, text: &str) {
    let [a, b] = bounds.map(|p| camera.screen(p));
    let lo = a.max(vec2(clip.x, clip.y));
    let hi = b.min(vec2(clip.z, clip.w));
    if lo.x >= hi.x || lo.y >= hi.y {
        return;
    }
    let color = Color::from_hex(rgb);
    for y in [a.y, b.y] {
        if (lo.y..=hi.y).contains(&y) {
            c.draw_line(lo.x, y, hi.x, y, 2., color);
        }
    }
    for x in [a.x, b.x] {
        if (lo.x..=hi.x).contains(&x) {
            c.draw_line(x, lo.y, x, hi.y, 2., color);
        }
    }
    let y = lo.y + if rgb == 0xff00ff { 32. } else { 16. };
    if y < clip.w {
        c.outlined(
            &c.fit(text, clip.z - lo.x - 8., 13),
            lo.x + 4.,
            y,
            13,
            color,
        );
    }
}

impl Debug {
    pub fn draw_quads(
        self,
        c: &Canvas,
        view: View,
        clip: Vec4,
        (group, index): (usize, usize),
        clusters: &[Cluster],
    ) {
        if self.clusters {
            for cluster in clusters {
                let text = format!(
                    "Group {group}, quad layer {index}, quad start {}, grouped {}",
                    cluster.start,
                    u8::from(cluster.grouped)
                );
                draw(c, view, clip, cluster.bounds, 0xff00ff, &text);
            }
        }
        if self.quads
            && let Some(bounds) = clusters.iter().map(|c| c.bounds).reduce(union)
        {
            draw(
                c,
                view,
                clip,
                bounds,
                0xff0080,
                &format!("Group {group}, quad layer {index}"),
            );
        }
    }
}

#[test]
fn bezier_bounds_include_only_the_two_inner_handles() {
    let point = |time| Point {
        time,
        curve: 5,
        values: Vec4::splat(time as f32).with_z(0.),
        tangents: Some(Tangents {
            in_x: Vec4::ZERO,
            out_x: Vec4::ZERO,
            in_y: Vec4::splat(-20.),
            out_y: Vec4::splat(30.),
        }),
    };
    let m = extrema(&[point(0), point(10)]).unwrap();
    assert_eq!(m.offset, [Vec2::splat(-10.), Vec2::splat(30.)]);
}

#[test]
fn cluster_limit_and_rotating_bounds() {
    let mut quads: Vec<_> = (0..258).map(|_| Quad::decode(&[0; 38])).collect();
    quads[0].points[0] = vec2(3., 4.);
    let movement = [Some(Motion {
        offset: [vec2(-2., 1.), vec2(4., 2.)],
        rotating: true,
    })];
    let list = clusters(&quads, &movement);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].bounds, [vec2(-7., -4.), vec2(9., 7.)]);
    quads[5].color_env[1] = 7;
    let list = clusters(&quads, &movement);
    assert_eq!(list.len(), 2);
    assert!(!list[0].grouped);
    assert_eq!(list[1].start, 256);
    assert!(list[1].grouped);
    assert!(clusters(&quads, &[]).is_empty());
}
