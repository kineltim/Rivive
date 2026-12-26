use super::*;
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
pub(in crate::desktop) enum Icon {
    Home,
    Internet,
    Lan,
    Star,
    Demos,
    Editor,
    Settings,
    Power,
    Refresh,
    Connect,
    List,
    Info,
    Friends,
}

pub(in crate::desktop) fn icon(c: &Canvas, kind: Icon, p: Vec2) {
    use Icon::*;
    let line = |x, y, u, v| c.draw_line(p.x + x, p.y + y, p.x + u, p.y + v, 2., WHITE);
    let block = |x, y, w, h| c.draw_rectangle(p.x + x, p.y + y, w, h, WHITE);
    let ring = |rx: f32, ry: f32, start: f32, arc: f32| {
        let point = |i: i32| Vec2::from_angle(start + arc * i as f32 / 24.) * vec2(rx, ry);
        for i in 0..24 {
            let (a, b) = (point(i), point(i + 1));
            line(a.x, a.y, b.x, b.y);
        }
    };
    match kind {
        Home => {
            c.draw_triangle(
                p + vec2(-9., 0.),
                p + vec2(0., -7.),
                p + vec2(9., 0.),
                WHITE,
            );
            block(-6., -1., 12., 4.);
            block(-6., 3., 4., 4.);
            block(2., 3., 4., 4.);
        }
        Internet => {
            ring(6., 6., 0., TAU);
            ring(2.5, 6., 0., TAU);
            line(-6., 0., 6., 0.);
        }
        Lan => {
            for (x, y) in [(0., -5.), (-6., 5.), (6., 5.)] {
                c.rounded(Rect::new(p.x + x - 4., p.y + y - 2.5, 8., 5.), 1., WHITE);
            }
            line(0., -4., 0., 0.);
            line(-6., 0., 6., 0.);
            line(-6., 0., -6., 4.);
            line(6., 0., 6., 4.);
        }
        Star | Friends => center(
            c,
            if matches!(kind, Star) { "★" } else { "♥" },
            p.x,
            p.y + 7.,
            19,
            WHITE,
        ),
        Demos => {
            c.rounded(Rect::new(p.x - 8., p.y - 1., 16., 8.), 2., WHITE);
            for i in 0..4 {
                let x = -8. + i as f32 * 4.;
                line(x, -3., x + 3., -7.);
            }
        }
        Editor => {
            line(-6., -5., 0., -5.);
            line(-6., -6., -6., 6.);
            line(-6., 6., 6., 6.);
            line(6., 7., 6., 1.);
            c.draw_line(p.x - 1., p.y + 1., p.x + 7., p.y - 7., 3., WHITE);
        }
        Settings => {
            for i in 0..8 {
                let v = Vec2::from_angle(i as f32 * TAU / 8.);
                c.draw_line(
                    p.x + 3. * v.x,
                    p.y + 3. * v.y,
                    p.x + 7. * v.x,
                    p.y + 7. * v.y,
                    3.,
                    WHITE,
                );
            }
            ring(4., 4., 0., TAU);
        }
        Power => {
            ring(6., 6., -1., 5.14);
            line(0., -8., 0., 0.);
        }
        Refresh => {
            ring(6., 6., 0.4, 5.25);
            line(5., -4., 5., -9.);
            line(5., -4., 0., -4.);
        }
        Connect => {
            line(-8., 0., 3., 0.);
            line(3., 0., -2., -5.);
            line(3., 0., -2., 5.);
            line(7., -6., 7., 6.);
            line(7., -6., 3., -6.);
            line(7., 6., 3., 6.);
        }
        List => {
            for y in [-5., 0., 5.] {
                block(-8., y - 1., 2., 2.);
                line(-3., y, 8., y);
            }
        }
        Info => {
            block(-1., -2., 2., 9.);
            block(-3., 5., 6., 2.);
            block(-3., -2., 3., 2.);
            c.draw_circle(p.x, p.y - 6., 1.5, WHITE);
        }
    }
}
