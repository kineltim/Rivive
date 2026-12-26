use super::*;

// Keep the list, filter column and input fields in the same menu coordinates.
pub(super) fn controls(renderer: &Renderer, app: &mut App, m: Vec2, left: f32, right: f32) -> bool {
    let c = &renderer.canvas;
    let tr = language(app.ru);
    let b = &mut app.browser;
    let k = &app.keys;
    let category = match b.category {
        browser::Filter::All => "",
        browser::Filter::Available => tr("Open  F4", "Доступные  F4"),
        browser::Filter::Playing => tr("Playing  F4", "С игроками  F4"),
        browser::Filter::Friends => tr("Friends  F4", "Друзья  F4"),
    };
    if !category.is_empty() {
        c.outlined(category, left + 424., 659., 14, WHITE);
    }
    let side = right + 6.;
    c.rounded(Rect::new(side, 79., 246., 617.), 6., BLACK.with_alpha(0.25));
    for (i, glyph) in [Icon::List, Icon::Info, Icon::Friends]
        .into_iter()
        .enumerate()
    {
        let r = Rect::new(side + i as f32 * 82., 50., 82., 30.);
        let hot = r.contains(m);
        c.rounded(
            r,
            6.,
            BLACK.with_alpha(if hot || i == 0 { 0.25 } else { 0.12 }),
        );
        icon(c, glyph, vec2(r.x + 41., 65.));
        if hot && k.clicked() && (i != 1 || !b.filtered.is_empty()) {
            b.tool(i as u8);
            return true;
        }
    }
    let x = side + 8.;
    let f = &mut b.filters;
    let mut changed = false;
    for (y, label, value) in [
        (
            98.,
            tr("Has people playing", "Есть игроки"),
            &mut f.br_filter_empty,
        ),
        (
            119.6,
            tr("Count players only", "Только игроки"),
            &mut f.br_filter_spectators,
        ),
        (
            141.2,
            tr("Server not full", "Есть места"),
            &mut f.br_filter_full,
        ),
        (
            162.8,
            tr("Show friends only", "Только друзья"),
            &mut f.br_filter_friends,
        ),
        (184.4, tr("No password", "Без пароля"), &mut f.br_filter_pw),
        (
            206.,
            tr("No login required", "Без авторизации"),
            &mut f.br_filter_login,
        ),
        (
            227.6,
            tr("Strict gametype filter", "Точный тип игры"),
            &mut f.br_filter_gametype_strict,
        ),
        (
            311.,
            tr("Player country:", "Страна игрока:"),
            &mut f.br_filter_country,
        ),
        (
            332.6,
            tr("Filter connecting players", "Без подключающихся"),
            &mut f.br_filter_connecting_players,
        ),
    ] {
        let r = Rect::new(x, y - 9., if y == 311. { 175. } else { 232. }, 18.);
        let hot = r.contains(m);
        if hot && k.clicked() {
            *value = !*value;
            changed = true;
        }
        c.rounded(
            Rect::new(x, y - 8.5, 17., 17.),
            3.,
            WHITE.with_alpha(if hot { 0.4 } else { 0.25 }),
        );
        if *value {
            center(c, "×", x + 8.5, y + 5., 16, WHITE);
        }
        c.outlined(label, x + 25., y + 5., 14, WHITE);
    }
    let code = f.br_filter_country_index;
    renderer.flags.draw(c, code, vec2(x + 196., 311.), 42.);
    if k.clicked() && Rect::new(x + 175., 299., 42., 24.).contains(m) {
        app.flag_picker = Some(country::Picker::browser(&renderer.flags, code));
        return true;
    }
    let endpoint = b
        .filtered
        .get(b.selected)
        .map(|&id| b.entries[id].endpoint())
        .unwrap_or_default();
    if b.input != 2 {
        b.host.clone_from(&endpoint);
    }
    for (i, (label, rect)) in [
        (
            tr("Search:", "Поиск:"),
            Rect::new(left + 189., 626., 229., 19.),
        ),
        (
            tr("Exclude:", "Исключить:"),
            Rect::new(left + 189., 650., 229., 19.),
        ),
        (
            tr("Server address:", "Адрес сервера:"),
            Rect::new(left + 189., 674., 229., 19.),
        ),
        (
            tr("Game types:", "Типы игры:"),
            Rect::new(x + 160., 242., 72., 22.),
        ),
        (
            tr("Server address:", "Адрес сервера:"),
            Rect::new(x + 160., 271., 72., 22.),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let hot = rect.contains(m);
        let clear = i < 3 && hot && m.x >= rect.x + rect.w - 20.;
        let field = match i {
            0 => &mut b.filter,
            1 => &mut f.br_exclude_string,
            2 => &mut b.host,
            3 => &mut f.br_filter_gametype,
            _ => &mut f.br_filter_serveraddress,
        };
        if hot && k.clicked() {
            b.input = i;
            app.selected = true;
            if clear {
                field.clear();
                changed |= i != 2;
                app.selected = false;
            }
        }
        let active = b.input == i;
        if active {
            let before = field.clone();
            k.edit(field, if i == 2 { 160 } else { 72 }, &mut app.selected);
            changed |= i != 2 && before != *field;
        }
        let font = if i < 3 { 16 } else { 14 };
        c.outlined(
            label,
            if i < 2 {
                left + 29.
            } else if i == 2 {
                left + 4.
            } else {
                x
            },
            rect.y + 16.,
            font,
            WHITE,
        );
        c.rounded(rect, 3., WHITE.with_alpha(if hot { 0.65 } else { 0.5 }));
        let shown = fit(c, field, rect.w - if i < 3 { 28. } else { 8. }, font);
        if active && app.selected {
            c.draw_rectangle(
                rect.x + 3.,
                rect.y + 1.,
                c.width(&shown, font),
                rect.h - 2.,
                BLUE,
            );
        }
        c.outlined(&shown, rect.x + 4., rect.y + 15., font, WHITE);
        if i < 3 {
            center(c, "×", rect.x + rect.w - 10., rect.y + 14., 14, WHITE);
        }
    }
    if changed {
        b.search();
    }
    for (y, exclude) in [(635., false), (659., true)] {
        let pos = vec2(left + 10., y);
        for i in 0..20 {
            let point =
                |j: i32| pos + Vec2::from_angle(std::f32::consts::TAU * j as f32 / 20.) * 5.5;
            let (a, z) = (point(i), point(i + 1));
            c.draw_line(a.x, a.y, z.x, z.y, 1.8, WHITE);
        }
        let range = if exclude { -4. ..4. } else { 4. ..9. };
        c.draw_line(
            pos.x + range.start,
            y + range.start,
            pos.x + range.end,
            y + range.end,
            1.8,
            WHITE,
        );
    }
    if !b.lan {
        if button(
            k,
            c,
            Rect::new(x, 357., 232., 25.),
            tr("Communities", "Сообщества"),
            m,
            b.groups.filtered(),
        ) {
            b.groups.open = true;
            return true;
        }
        let mut toggle = None;
        for (i, row) in b.groups.rows[0].iter().take(11).enumerate() {
            let y = 399. + i as f32 * 23.;
            checkbox(c, vec2(x + 9., y), 8., !b.groups.excluded(0, &row.key));
            b.groups
                .icons
                .draw(c, &row.key, vec2(x + 41., y), true, 30.);
            c.outlined(&fit(c, &row.label, 166., 14), x + 62., y + 5., 14, WHITE);
            if k.clicked() && Rect::new(x, y - 11., 232., 22.).contains(m) {
                toggle = Some(row.key.clone());
            }
        }
        if let Some(key) = toggle
            && b.groups.toggle(0, &key).is_ok()
        {
            b.search();
        }
    }
    if button(
        k,
        c,
        Rect::new(side + 6., 669., 234., 22.),
        tr("Reset filter", "Сбросить фильтр"),
        m,
        false,
    ) {
        b.reset_filters();
    }
    if button(k, c, Rect::new(right - 162., 672., 78., 24.), "", m, false) {
        b.refresh();
    }
    icon(c, Icon::Refresh, vec2(right - 123., 684.));
    let connect = Rect::new(right - 78., 672., 78., 24.);
    c.rounded(
        connect,
        5.,
        Color([0.3, 0.8, 0.35, if connect.contains(m) { 0.9 } else { 0.65 }]),
    );
    icon(c, Icon::Connect, vec2(right - 39., 684.));
    if k.clicked() && connect.contains(m) || b.input == 2 && k.enter() {
        let address = b.host.trim().to_owned();
        if !address.is_empty() {
            if app.client.is_some() {
                b.host = address;
                app.confirm_switch(confirmation::Request::SwitchServer);
                return true;
            }
            if address != app.address {
                app.config.password.clear();
            }
            app.address = address;
            b.cancel_probes();
            b.input = 0;
            app.connect();
        }
        return true;
    }
    false
}
