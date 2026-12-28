use super::*;
use winit::event::MouseButton;

const VISIBLE: usize = 11;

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
        c.rounded(
            title,
            5.,
            BLACK.with_alpha(if title.contains(m) { 0.35 } else { 0.15 }),
        );
        center(
            c,
            tr("Communities", "Сообщества"),
            x + w / 2.,
            y + 17.,
            15,
            WHITE,
        );
        if title.contains(m) && k.clicked() {
            g.open = true;
            return true;
        }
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
    let visible = (((h - header) / height + 0.001).floor() as usize).max(1);
    let total = rows.len().div_ceil(columns);
    let max = total.saturating_sub(visible);
    let offset = &mut g.inline_offsets[col];
    if area.contains(m) && k.wheel != 0. {
        *offset = offset.saturating_add_signed(-2 * k.wheel.signum() as isize);
    }
    *offset = (*offset).min(max);
    let mut width = w;
    if max != 0 {
        width -= 12.;
        let rail = Rect::new(x + width, y + header, 12., h - header);
        let thumb = (rail.h * visible as f32 / total as f32).max(12.);
        if rail.contains(m) && (k.left_down() || k.clicked()) {
            *offset = (((m.y - rail.y - thumb / 2.) / (rail.h - thumb)).clamp(0., 1.) * max as f32)
                .round() as usize;
        }
        c.rounded(
            Rect::new(rail.x + 3., rail.y + 3., 6., rail.h - 6.),
            3.,
            WHITE.with_alpha(0.22),
        );
        c.rounded(
            Rect::new(
                rail.x + 3.,
                rail.y + (rail.h - thumb) * (*offset as f32 / max as f32),
                6.,
                thumb,
            ),
            3.,
            WHITE.with_alpha(0.75),
        );
    }
    let cw = width / columns as f32;
    let start = *offset * columns;
    for (i, row) in rows.iter().skip(start).take(columns * visible).enumerate() {
        let r = Rect::new(
            x + (i % columns) as f32 * cw,
            y + header + (i / columns) as f32 * height,
            cw,
            height,
        );
        let hot = r.contains(m);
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
                let tw = c.width(&row.label, 14) + 16.;
                c.rounded(Rect::new(x - tw - 8., mid.y - 12., tw, 24.), 4., BLACK);
                c.outlined(&row.label, x - tw, mid.y + 5., 14, WHITE);
            }
            if let Some(btn) = [MouseButton::Left, MouseButton::Right, MouseButton::Middle]
                .into_iter()
                .find(|&btn| k.button_pressed(btn))
            {
                let key = row.key.clone();
                g.filter_click(col, &key, btn);
                b.search();
                return true;
            }
        }
    }
    false
}

pub(super) fn panel(renderer: &Renderer, app: &mut App, mouse: Vec2) {
    let tr = language(app.locale);
    let c = &renderer.canvas;
    let k = &app.keys;
    let b = &mut app.browser;
    let g = &mut b.groups;
    c.rounded(Rect::new(34., 34., 956., 652.), 14., INK.with_alpha(0.97));
    text(
        c,
        tr("Server regions", "Регионы серверов"),
        62.,
        87.,
        29,
        WHITE,
    );
    text(
        c,
        &format!("{}  {}", tr("Found", "Найдено"), b.filtered.len()),
        379.,
        84.,
        18,
        MINT,
    );
    if button(
        k,
        c,
        Rect::new(780., 54., 180., 42.),
        tr("Back   Esc", "Назад   Esc"),
        mouse,
        false,
    ) || k.pressed(KeyCode::Escape)
        || k.ctrl_pressed(KeyCode::KeyG)
        || k.enter()
    {
        g.open = false;
        return;
    }
    if button(
        k,
        c,
        Rect::new(596., 54., 172., 42.),
        tr("Reset filters", "Сброс фильтров"),
        mouse,
        g.filtered(),
    ) {
        g.reset();
        b.search();
        return;
    }
    text(
        c,
        tr(
            "My region for ping estimates",
            "Мой регион для оценки пинга",
        ),
        64.,
        564.,
        15,
        MINT,
    );
    let current = b.location_code();
    for (i, (code, label)) in [
        ("auto", tr("Auto", "Авто")),
        ("eu", tr("Europe", "Европа")),
        ("as", tr("Asia", "Азия")),
        ("as:cn", tr("China", "Китай")),
        ("af", tr("Africa", "Африка")),
        ("na", tr("N. America", "С. Америка")),
        ("sa", tr("S. America", "Ю. Америка")),
        ("oc", tr("Oceania", "Океания")),
    ]
    .into_iter()
    .enumerate()
    {
        let r = Rect::new(62. + i as f32 * 113., 571., 107., 27.);
        if button(k, c, r, label, mouse, current == code) {
            if let Err(e) = b.order_command("br_location", code) {
                app.console.error(e.to_string());
            }
            return;
        }
        if current == code {
            c.draw_rectangle(r.x + 6., r.y + r.h - 3., r.w - 12., 3., MINT);
        }
    }
    let g = &mut b.groups;
    if !g.ready() {
        let waiting = g.loading() || b.status == "Loading servers…";
        center(
            c,
            if waiting {
                tr("Loading directory…", "Загрузка списка…")
            } else {
                tr("Directory unavailable", "Справочник недоступен")
            },
            512.,
            326.,
            22,
            WHITE,
        );
        if !waiting
            && button(
                k,
                c,
                Rect::new(412., 356., 200., 42.),
                tr("Retry", "Обновить"),
                mouse,
                true,
            )
        {
            b.refresh();
        }
        return;
    }
    let mut pick = None;
    for i in 0..=g.favorites.len() {
        let id = i.checked_sub(1).map(|n| g.favorites[n].as_str());
        let label = id.map_or_else(|| tr("All", "Все").into(), |s| g.name(s));
        let r = Rect::new(62. + i as f32 * 151., 113., 143., 38.);
        let active = id == g.active.as_deref();
        if button(k, c, r, &label, mouse, active) {
            pick = Some(id.map(str::to_owned));
        }
        if active {
            c.draw_rectangle(r.x + 6., r.y + r.h - 3., r.w - 12., 3., MINT);
        }
    }
    if let Some(active) = pick {
        g.active = active;
        b.favorites_only = false;
        b.cancel_probes();
        b.groups.offsets = [0; 3];
        b.search();
        return;
    }
    let mut action = None;
    let mut hint = None;
    for (col, (x, w, title)) in [
        (62., 376., tr("Community", "Сообщество")),
        (450., 242., tr("Server country", "Страна сервера")),
        (704., 256., tr("Server type", "Тип сервера")),
    ]
    .into_iter()
    .enumerate()
    {
        let rows = &g.rows[col];
        let offset = &mut g.offsets[col];
        let view = Rect::new(x, 166., w, 378.);
        if view.contains(mouse) {
            let step = if k.pressed(KeyCode::PageDown) {
                VISIBLE as isize
            } else if k.pressed(KeyCode::PageUp) {
                -(VISIBLE as isize)
            } else if k.wheel != 0. {
                -3 * k.wheel.signum() as isize
            } else {
                0
            };
            *offset = offset.saturating_add_signed(step);
        }
        *offset = (*offset).min(rows.len().saturating_sub(VISIBLE));
        let start = *offset;
        text(c, title, x + 6., 188., 18, MINT);
        if rows.len() > VISIBLE {
            let count = format!("{}–{} / {}", start + 1, start + VISIBLE, rows.len());
            text(c, &count, x + w - 5. - c.width(&count, 13), 187., 13, MUTED);
            let track = 31. * VISIBLE as f32;
            let height = track * VISIBLE as f32 / rows.len() as f32;
            c.draw_rectangle(
                x + w - 2.,
                202. + track * start as f32 / rows.len() as f32,
                3.,
                height,
                MINT,
            );
        }
        for (n, row) in rows.iter().skip(start).take(VISIBLE).enumerate() {
            let y = 202. + n as f32 * 31.;
            let rect = Rect::new(x, y, w - 4., 29.);
            let hot = rect.contains(mouse);
            let star = col == 0 && mouse.x < x + 35.;
            let selected = if col == 0 && g.active.is_some() {
                g.scope() == row.key
            } else {
                !g.excluded(col, &row.key)
            };
            if hot || selected || n % 2 == 0 {
                c.rounded(
                    rect,
                    4.,
                    WHITE.with_alpha(if hot {
                        0.21
                    } else if selected {
                        0.09
                    } else {
                        0.035
                    }),
                );
            }
            let mut left = x + 16.;
            if col == 0 {
                let fav = g.favorites.contains(&row.key);
                center(
                    c,
                    if fav { "★" } else { "☆" },
                    left,
                    y + 21.,
                    20,
                    if fav || hot && star {
                        Color::from_hex(0xffca54)
                    } else {
                        MUTED
                    },
                );
                left += 33.;
            }
            checkbox(c, vec2(left, y + 14.5), 7., selected);
            left += 17.;
            if col == 0
                && g.icons
                    .draw(c, &row.key, vec2(left + 18., y + 14.5), selected, 36.)
            {
                left += 42.;
            }
            if let Some(flag) = row.flag {
                renderer
                    .flags
                    .draw(c, flag, vec2(left + 17., y + 14.5), 34.);
                left += 43.;
            }
            let label = if row.key == "none" && col == 0 {
                tr("Unlisted", "Без сообщества")
            } else {
                &row.label
            };
            text(
                c,
                &fit(c, label, x + w - left - 59., 16),
                left,
                y + 20.,
                16,
                if selected { WHITE } else { MUTED },
            );
            let count = row.count.to_string();
            text(
                c,
                &count,
                x + w - 15. - c.width(&count, 15),
                y + 20.,
                15,
                MUTED,
            );
            if hot {
                if col == 0 {
                    hint = Some(format!("{}   ·   {}", row.key, row.label));
                }
                let solo = k.button_pressed(MouseButton::Right);
                if k.clicked() || solo {
                    action = Some((col, row.key.clone(), star, solo));
                }
            }
        }
    }
    if let Some((column, key, star, solo)) = action {
        let result = if star {
            g.change(!g.favorites.contains(&key), "favorite_community", key, None)
        } else if solo {
            g.only(column, &key);
            Ok(())
        } else {
            g.toggle(column, &key)
        };
        if let Err(e) = result {
            app.console.error(e.to_string());
        }
        b.search();
        return;
    }
    let help = tr(
        "Left click: toggle     Right click: select only one     ★ Pin tab     Wheel: scroll",
        "ЛКМ: вкл./выкл.    ПКМ: оставить один    ★ Закрепить    Колесо: прокрутка",
    );
    text(c, help, 64., 625., 15, MUTED);
    let note = hint.unwrap_or_else(|| {
        tr(
            "Countries and types are saved separately for each tab.",
            "Страны и типы сохраняются отдельно для каждой вкладки.",
        )
        .into()
    });
    text(c, &fit(c, &note, 647., 16), 64., 646., 16, WHITE);
    if button(
        k,
        c,
        Rect::new(742., 616., 218., 44.),
        tr("Show   Enter", "Показать   Enter"),
        mouse,
        true,
    ) {
        g.open = false;
    }
}
