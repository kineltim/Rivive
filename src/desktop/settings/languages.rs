use super::*;

#[derive(Default)]
pub(super) struct List {
    scroll: Scroll,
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
        } else {
            current
                .saturating_add_signed((page_step(k) * 3.) as isize)
                .min(end)
        });
        let area = Rect::new(left, 64., right - left, H * ROWS as f32);
        if list.shown != Some(self.locale) {
            list.scroll.reveal(self.locale.0 as f32 * H, H, area.h);
            list.shown = Some(self.locale);
        }
        c.rounded(area, 7., BLACK.with_alpha(0.15));
        let mut grid = area;
        let offset = list
            .scroll
            .list(c, k, m, &mut grid, all.len() as f32 * H, H * 3.);
        c.menu_clip(Some(grid));
        let first = (offset / H).floor() as usize;
        for (index, entry) in all.iter().enumerate().skip(first).take(ROWS + 1) {
            let rect = Rect::new(left, grid.y + index as f32 * H - offset, grid.w, H);
            let hot = grid.contains(m) && rect.contains(m) && list.scroll.grab.is_none();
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
        c.menu_clip(None);
        c.rounded(
            Rect::new(left, 591., area.w, 93.),
            7.,
            BLACK.with_alpha(0.3),
        );
        let credits = self.locale.translation_credits();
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
