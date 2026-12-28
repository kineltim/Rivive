use super::*;
use winit::event::MouseButton;

pub(super) fn compact(renderer: &Renderer, app: &mut App, m: Vec2, col: usize, area: Rect) -> bool {
    let c = &renderer.canvas;
    let k = &app.keys;
    let b = &mut app.browser;
    let g = &mut b.groups;
    let tr = language(app.locale);
    let Rect { x, y, w, h } = area;
    let header = 22.8;
    c.rounded(area, 5., BLACK.with_alpha(0.15));
    if col == 0 {
        let title = Rect::new(x, y, w, header);
        c.rounded(title, 5., BLACK.with_alpha(0.15));
        center(
            c,
            tr("Communities", "Сообщества"),
            x + w / 2.,
            y + 17.,
            15,
            WHITE,
        );
    } else {
        for (i, label) in [tr("Countries", "Страны"), tr("Types", "Типы")]
            .into_iter()
            .enumerate()
        {
            let r = Rect::new(x + i as f32 * w / 2., y, w / 2., header);
            if col == i + 1 || r.contains(m) {
                c.rounded(r, 4., BLACK.with_alpha(0.25));
            }
            center(c, label, r.x + w / 4., y + 17., 15, WHITE);
            if r.contains(m) && k.clicked() {
                g.show_types = i == 1;
                return true;
            }
        }
    }
    let rows = &g.rows[col];
    if rows.is_empty() {
        if col == 0 {
            let label = if g.loading() {
                tr("Loading…", "Загрузка…")
            } else {
                tr("No communities", "Нет сообществ")
            };
            center(c, label, x + w / 2., y + 65., 14, MUTED);
        }
        return false;
    }
    let columns = match col {
        0 => 1,
        1 if rows.len() > 8 => 5,
        1 => 4,
        _ => 3,
    };
    let height = if col == 1 { 26.4 } else { 20.4 };
    // At exactly four flag rows, 128.4 - 22.8 rounds below 4 * 26.4.
    let mut grid = Rect::new(x, y + header, w, ((h - header) * 10.).round() / 10.);
    let total = rows.len().div_ceil(columns) as f32 * height;
    let offset = g.inline_offsets[col].compact(c, k, m, &mut grid, total, height * 2.);
    let cw = grid.w / columns as f32;
    let start = (offset / height).floor() as usize * columns;
    let visible = (grid.h / height).ceil() as usize + 1;
    c.menu_clip(Some(grid));
    for (i, row) in rows.iter().enumerate().skip(start).take(columns * visible) {
        let r = Rect::new(
            x + (i % columns) as f32 * cw,
            y + header + (i / columns) as f32 * height - offset,
            cw,
            height,
        );
        let hot = grid.contains(m) && r.contains(m);
        let enabled = !g.excluded(col, &row.key);
        let alpha = if enabled { 0.9 } else { 0.2 } + if hot { 0.1 } else { 0. };
        let mid = vec2(r.x + cw / 2., r.y + height / 2.);
        if hot {
            c.rounded(r, 3., WHITE.with_alpha(0.28));
        }
        if col == 0 {
            let pinned = g.favorites.contains(&row.key);
            let star = hot && m.x >= r.x + cw - 21.;
            g.icons
                .draw(c, &row.key, vec2(r.x + 18., mid.y), enabled, 32.);
            let label = if row.key == "none" {
                tr("Unlisted", "Без сообщества")
            } else {
                &row.label
            };
            c.outlined(
                &fit(c, label, cw - 99., 13),
                r.x + 37.,
                mid.y + 5.,
                13,
                WHITE.with_alpha(alpha),
            );
            let count = row.players.to_string();
            c.outlined(
                &count,
                r.x + cw - 31. - c.width(&count, 10),
                mid.y + 4.,
                10,
                WHITE.with_alpha(alpha),
            );
            c.outlined(
                "\u{f007}",
                r.x + cw - 29.,
                mid.y + 3.,
                8,
                WHITE.with_alpha(alpha),
            );
            if pinned || hot {
                Icon::Star.draw(
                    c,
                    vec2(r.x + cw - 10., mid.y),
                    13,
                    if pinned {
                        Color::from_hex(0xffcc55)
                    } else {
                        WHITE
                    },
                );
            }
            if star && k.clicked() {
                c.menu_clip(None);
                let id = row.key.clone();
                if g.change(!pinned, "favorite_community", id, None).is_ok() {
                    b.search();
                }
                return true;
            }
        } else if let Some(flag) = row.flag {
            renderer.flags.draw_alpha(c, flag, mid, 43.2, alpha);
        } else {
            center(
                c,
                &fit(c, &row.label, cw - 4., 12),
                mid.x,
                mid.y + 4.,
                12,
                WHITE.with_alpha(alpha),
            );
        }
        if hot {
            if col != 0 {
                c.menu_clip(None);
                let tw = c.width(&row.label, 14) + 16.;
                c.rounded(Rect::new(x - tw - 8., mid.y - 12., tw, 24.), 4., BLACK);
                c.outlined(&row.label, x - tw, mid.y + 5., 14, WHITE);
                c.menu_clip(Some(grid));
            }
            if let Some(btn) = [MouseButton::Left, MouseButton::Right, MouseButton::Middle]
                .into_iter()
                .find(|&btn| k.button_pressed(btn))
            {
                c.menu_clip(None);
                let key = row.key.clone();
                g.filter_click(col, &key, btn);
                b.search();
                return true;
            }
        }
    }
    c.menu_clip(None);
    false
}
