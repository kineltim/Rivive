use super::*;

#[derive(Default)]
pub(super) struct List {
    first: usize,
    grab: Option<f32>,
    shown: Option<Locale>,
}

impl App {
    pub(super) fn language_page(&mut self, r: &Renderer, m: Vec2, left: f32, right: f32) {
        const ROWS: usize = 18;
        const H: f32 = 28.8;
        let c = &r.canvas;
        let all = Locale::all();
        let list = &mut self.settings.languages;
        let end = all.len() - 1;
        let max = all.len().saturating_sub(ROWS);
        let k = &self.keys;
        let current = self.locale.0;
        self.locale = Locale(if k.pressed(KeyCode::Home) {
            0
        } else if k.pressed(KeyCode::End) {
            end
        } else if k.pressed(KeyCode::ArrowDown) {
            (current + 1).min(end)
        } else if k.pressed(KeyCode::ArrowUp) {
            current.saturating_sub(1)
        } else if k.pressed(KeyCode::PageDown) {
            (current + ROWS).min(end)
        } else if k.pressed(KeyCode::PageUp) {
            current.saturating_sub(ROWS)
        } else {
            current
        });
        if list.shown != Some(self.locale) {
            list.first = list
                .first
                .clamp((self.locale.0 + 1).saturating_sub(ROWS), self.locale.0);
            list.shown = Some(self.locale);
        }
        let area = Rect::new(left, 64., right - left, H * ROWS as f32);
        c.rounded(area, 7., BLACK.with_alpha(0.15));
        if area.contains(m) && k.wheel != 0. {
            list.first = list
                .first
                .saturating_add_signed(-3 * k.wheel.signum() as isize)
                .min(max);
        }
        let track = Rect::new(right - 20., area.y, 20., area.h);
        let h = area.h * ROWS as f32 / all.len() as f32;
        let step = (area.h - h) / max.max(1) as f32;
        let y = area.y + list.first as f32 * step;
        if !k.left_down() {
            list.grab = None;
        }
        if track.contains(m) && k.clicked() {
            list.grab = Some(if (y..y + h).contains(&m.y) {
                m.y - y
            } else {
                h / 2.
            });
        }
        if let Some(offset) = list.grab {
            list.first = (((m.y - offset - area.y) / step).round() as usize).min(max);
        }
        c.rounded(track, 6., BLACK.with_alpha(0.25));
        c.rounded(
            Rect::new(track.x + 3., area.y + step * list.first as f32, 14., h),
            6.,
            WHITE.with_alpha(0.5),
        );
        for (row, entry) in all.iter().skip(list.first).take(ROWS).enumerate() {
            let index = list.first + row;
            let rect = Rect::new(left, area.y + row as f32 * H, area.w - track.w, H);
            let hot = rect.contains(m) && list.grab.is_none();
            if hot && k.clicked() {
                self.locale = Locale(index);
            }
            if self.locale.0 == index || hot {
                c.rounded(
                    rect,
                    7.,
                    WHITE.with_alpha(if self.locale.0 == index { 0.5 } else { 0.15 }),
                );
            }
            r.flags
                .draw(c, entry.country, vec2(left + 28.8, rect.y + 14.4), 43.2);
            c.outlined(entry.name, left + 60., rect.y + 20., 19, WHITE);
        }
        c.rounded(
            Rect::new(left, 591., area.w, 93.),
            7.,
            BLACK.with_alpha(0.3),
        );
        let credits = language(self.locale)(
            "English translation by the DDNet Team",
            "Русский перевод Rivive",
        );
        let mut line = String::new();
        let mut y = 617.;
        for word in credits.split_whitespace() {
            if !line.is_empty() && c.width(&format!("{line} {word}"), 16) > area.w - 24. {
                text(c, &line, left + 12., y, 16, WHITE);
                line.clear();
                y += 20.;
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        text(c, &line, left + 12., y, 16, WHITE);
    }
}
