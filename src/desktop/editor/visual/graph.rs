use super::*;
use rivive::Envelope;

pub(super) struct Drag {
    point: EnvPoint,
    start: Vec2,
}

struct Plot {
    rect: Rect,
    duration: f32,
    low: f32,
    high: f32,
}

impl Plot {
    fn new(env: &Envelope, channel: usize, width: f32) -> Self {
        let duration = env.points.last().map_or(1000, |p| p.time.max(1000)) as f32 * 1.25;
        let pos = env.channels == 3;
        let mut low = if pos { -64. * 1024. } else { 0f32 };
        let mut high = if pos { 64. * 1024. } else { 1024f32 };
        for p in &env.points {
            low = low.min(p.values[channel] as f32);
            high = high.max(p.values[channel] as f32);
        }
        Self {
            rect: Rect::new(LEFT + 76., GRAPH + 37., width - LEFT - 102., 119.),
            duration,
            low,
            high,
        }
    }

    fn screen(&self, time: f32, value: f32) -> Vec2 {
        let r = self.rect;
        vec2(
            r.x + r.w * time / self.duration,
            r.y + r.h * (self.high - value) / (self.high - self.low),
        )
    }

    fn at(&self, m: Vec2) -> (i32, i32) {
        let r = self.rect;
        let t = ((m.x - r.x) / r.w).clamp(0., 1.);
        let v = ((m.y - r.y) / r.h).clamp(0., 1.);
        (
            (t * self.duration).round() as i32,
            (self.high - v * (self.high - self.low)).round() as i32,
        )
    }
}

fn segment(a: EnvPoint, b: EnvPoint, ch: usize, t: f32) -> (f32, f32) {
    let start = a.time as f32;
    let span = b.time as f32 - start;
    let x = a.values[ch] as f32;
    let y = b.values[ch] as f32;
    if a.curve == 5
        && let (Some(left), Some(right)) = (a.tangents, b.tangents)
    {
        let cubic = |a, b, c, d| {
            let s = 1. - t;
            s * s * s * a + 3. * s * s * t * b + 3. * s * t * t * c + t * t * t * d
        };
        let dx = (left.out_x[ch] as f32).clamp(0., span.max(0.));
        let end = (span + right.in_x[ch] as f32).clamp(0., span.max(0.));
        return (
            start + cubic(0., dx, end, span),
            cubic(x, x + left.out_y[ch] as f32, y + right.in_y[ch] as f32, y),
        );
    }
    let f = match a.curve {
        0 => 0.,
        2 => t * t * t,
        3 => 1. - (1. - t).powi(3),
        4 => t * t * (3. - 2. * t),
        _ => t,
    };
    (start + t * span, x + (y - x) * f)
}

impl Editor {
    fn replace_point(&mut self, p: EnvPoint) -> Result<()> {
        let i = self.visual.env;
        let j = self.visual.point;
        self.visual.point = self.edit_art(|d| {
            d.remove_env_point(i, j)?;
            d.add_env_point(i, p)
        })?;
        Ok(())
    }

    pub(super) fn graph_input(&mut self, k: &Keys, m: Vec2) -> Result<()> {
        let i = self.visual.env;
        let Some(env) = self.doc.envelopes().get(i) else {
            return Ok(());
        };
        let ch = self.visual.channel;
        let plot = Plot::new(env, ch, self.width);
        let (time, value) = plot.at(m);
        if let Some(drag) = self.visual.point_drag.as_mut() {
            let j = self.visual.point;
            let Some(original) = env.points.get(j) else {
                self.visual.cancel();
                return Ok(());
            };
            if drag.start.distance(m) > 1. {
                let min = j
                    .checked_sub(1)
                    .map_or(0, |prev| env.points[prev].time.saturating_add(1));
                let max = env
                    .points
                    .get(j + 1)
                    .map_or(i32::MAX, |next| next.time.saturating_sub(1));
                if min <= max {
                    drag.point.time = if j == 0 { 0 } else { time.clamp(min, max) };
                }
                drag.point.values[ch] = value;
            } else {
                drag.point = *original;
            }
            if !k.left_down() {
                let p = drag.point;
                self.visual.point_drag = None;
                if p != *original {
                    self.replace_point(p)?;
                }
            }
            return Ok(());
        }
        if !k.clicked() && !k.button_pressed(MouseButton::Right) {
            return Ok(());
        }
        let found = env
            .points
            .iter()
            .enumerate()
            .find(|(_, p)| plot.screen(p.time as f32, p.values[ch] as f32).distance(m) < 9.);
        if let Some((j, p)) = found {
            self.visual.point = j;
            if k.clicked() {
                self.visual.point_drag = Some(Drag {
                    point: *p,
                    start: m,
                });
            } else if env.points.len() > 1 && j > 0 {
                self.edit_art(|d| d.remove_env_point(i, j))?;
                self.visual.point -= 1;
            }
        } else if k.clicked() && plot.rect.contains(m) && !env.points.iter().any(|p| p.time == time)
        {
            let next = env.points.partition_point(|p| p.time < time);
            let mut values = env
                .points
                .get(next.saturating_sub(1))
                .map_or([0; 4], |p| p.values);
            if next > 0
                && let Some(&b) = env.points.get(next)
            {
                let a = env.points[next - 1];
                let t = (time as f32 - a.time as f32) / (b.time as f32 - a.time as f32);
                values = std::array::from_fn(|c| segment(a, b, c, t).1.round() as i32);
            }
            values[ch] = value;
            let p = EnvPoint {
                time,
                curve: 1,
                values,
                tangents: None,
            };
            self.visual.point = self.edit_art(|d| d.add_env_point(i, p))?;
        }
        Ok(())
    }

    pub(super) fn graph_controls(
        &mut self,
        c: &Canvas,
        k: &Keys,
        m: Vec2,
        locale: Locale,
    ) -> Result<()> {
        let tr = language(locale);
        let hit = |x, y, w, label: &str| button(k, c, Rect::new(x, y, w, 28.), label, m, false);
        for (x, w, label, channels, name) in [
            (8., 47., "+ V", 1, "Volume"),
            (59., 51., "+ XY", 3, "Position"),
            (114., 52., "+ C", 4, "Color"),
        ] {
            if hit(x, 434., w, label) {
                self.visual.env = self.edit_art(|d| {
                    let i = d.add_envelope(name, channels, true)?;
                    for time in [0, 1000] {
                        d.add_env_point(
                            i,
                            EnvPoint {
                                time,
                                curve: 1,
                                values: if channels == 3 { [0; 4] } else { [1024; 4] },
                                tangents: None,
                            },
                        )?;
                    }
                    Ok(i)
                })?;
                self.visual.channel = 0;
                self.visual.point = 0;
                return Ok(());
            }
        }
        let count = self.doc.envelopes().len();
        if count == 0 {
            return Ok(());
        }
        self.visual.env = self.visual.env.min(count - 1);
        let i = self.visual.env;
        let env = &self.doc.envelopes()[i];
        let back = hit(8., 467., 31., "<");
        let next = hit(135., 467., 31., ">");
        center(c, &format!("{}/{}", i + 1, count), 87., 487., 15, WHITE);
        if next || back {
            self.visual.env = (i + if next { 1 } else { count - 1 }) % count;
            self.visual.channel = 0;
            self.visual.point = 0;
            return Ok(());
        }
        let channels: &[&str] = match env.channels {
            1 => &["Volume"],
            3 => &["X", "Y", "Angle"],
            4 => &["R", "G", "B", "A"],
            _ => &["X", "Y"],
        };
        self.visual.channel = self.visual.channel.min(channels.len() - 1);
        if hit(8., 500., 158., channels[self.visual.channel]) {
            self.visual.channel = (self.visual.channel + 1) % channels.len();
        }
        self.visual.point = self.visual.point.min(env.points.len().saturating_sub(1));
        if let Some(&point) = env.points.get(self.visual.point) {
            let curves = [
                tr("Step", "Ступень"),
                tr("Linear", "Линейная"),
                tr("Slow", "Медленно"),
                tr("Fast", "Быстро"),
                tr("Smooth", "Плавно"),
                "Bezier",
            ];
            if hit(
                8.,
                533.,
                158.,
                curves.get(point.curve as usize).unwrap_or(&"?"),
            ) {
                let mut p = point;
                p.curve = (p.curve.clamp(0, 5) + 1) % 5;
                self.replace_point(p)?;
            }
        }
        if hit(8., 598., 158., tr("Delete envelope", "Удалить кривую")) {
            self.edit_art(|d| d.remove_envelope(i))?;
            self.visual.env = i.saturating_sub(1);
        }
        Ok(())
    }

    pub(super) fn draw_graph(&self, c: &Canvas, locale: Locale) {
        let tr = language(locale);
        c.draw_rectangle(
            LEFT,
            GRAPH,
            self.width - LEFT,
            720. - BOTTOM - GRAPH,
            Color::from_hex(0x191919),
        );
        let Some(env) = self.doc.envelopes().get(self.visual.env) else {
            text(
                c,
                tr(
                    "+ V   Volume       + XY   Position       + C   Color",
                    "+ V   Громкость       + XY   Положение       + C   Цвет",
                ),
                LEFT + 25.,
                GRAPH + 40.,
                16,
                WHITE,
            );
            return;
        };
        let ch = self.visual.channel;
        let plot = Plot::new(env, ch, self.width);
        let r = plot.rect;
        let point = |j, p| {
            if j == self.visual.point {
                self.visual.point_drag.as_ref().map_or(p, |d| d.point)
            } else {
                p
            }
        };
        let info = env
            .points
            .get(self.visual.point)
            .map_or(String::new(), |&p| {
                let p = point(self.visual.point, p);
                format!("{} ms     {:.3}", p.time, p.values[ch] as f32 / 1024.)
            });
        text(
            c,
            &format!("{}   {info}", env.name),
            LEFT + 14.,
            GRAPH + 22.,
            15,
            WHITE,
        );
        for i in 0..=5 {
            let t = i as f32 / 5.;
            let x = r.x + t * r.w;
            let y = r.y + t * r.h;
            c.draw_line(x, r.y, x, r.y + r.h, 1., MUTED.with_alpha(0.3));
            c.draw_line(r.x, y, r.x + r.w, y, 1., MUTED.with_alpha(0.3));
            center(
                c,
                &format!("{:.2}", (plot.high + t * (plot.low - plot.high)) / 1024.),
                LEFT + 37.,
                y + 4.,
                12,
                MUTED,
            );
            center(
                c,
                &format!("{:.2}s", plot.duration * t / 1000.),
                x,
                r.y + r.h + 21.,
                12,
                MUTED,
            );
        }
        c.menu_clip(Some(Rect::new(
            LEFT,
            GRAPH,
            self.width - LEFT,
            720. - BOTTOM - GRAPH,
        )));
        for (j, pair) in env.points.windows(2).enumerate() {
            let a = point(j, pair[0]);
            let b = point(j + 1, pair[1]);
            let mut prev = plot.screen(a.time as f32, a.values[ch] as f32);
            let steps = (((b.time as f32 - a.time as f32) / plot.duration * r.w / 5.) as usize)
                .clamp(1, 128);
            for n in 1..=steps {
                let (t, v) = segment(a, b, ch, n as f32 / steps as f32);
                let pos = plot.screen(t, v);
                c.draw_line(prev.x, prev.y, pos.x, pos.y, 2., MINT);
                prev = pos;
            }
            if a.curve == 0 {
                c.draw_line(
                    prev.x,
                    prev.y,
                    prev.x,
                    plot.screen(0., b.values[ch] as f32).y,
                    2.,
                    MINT,
                );
            }
        }
        for (j, &p) in env.points.iter().enumerate() {
            let p = point(j, p);
            let pos = plot.screen(p.time as f32, p.values[ch] as f32);
            c.draw_circle(
                pos.x,
                pos.y,
                6.,
                if j == self.visual.point { PINK } else { WHITE },
            );
        }
        c.menu_clip(None);
    }
}
