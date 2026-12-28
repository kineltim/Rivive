use super::*;
use crate::desktop::browser::{Browser, Field, Filters, PlayerSkin};

pub(super) const HIGHLIGHT: Color = Color([0.4, 0.4, 1., 1.]);

pub(super) fn marked_text(
    c: &Canvas,
    text: &str,
    hit: Option<std::ops::Range<usize>>,
    pos: Vec2,
    width: f32,
    size: u16,
    color: Color,
) {
    let visible = fit(c, text, width, size);
    let end = if visible == text {
        visible.len()
    } else {
        visible.trim_end_matches('…').len()
    };
    let Some(hit) = hit.filter(|r| r.start < end) else {
        c.outlined(&visible, pos.x, pos.y, size, color);
        return;
    };
    let (before, tail) = visible.split_at(hit.start);
    let (matched, after) = tail.split_at(hit.end.min(end) - hit.start);
    let x = pos.x + c.width(before, size);
    c.outlined(before, pos.x, pos.y, size, color);
    c.outlined(matched, x, pos.y, size, HIGHLIGHT);
    c.outlined(after, x + c.width(matched, size), pos.y, size, color);
}

pub(super) fn empty_list(app: &mut App, c: &Canvas, list: Rect, mouse: Vec2) -> bool {
    let tr = language(app.locale);
    let b = &app.browser;
    let local = b.lan && b.entries.is_empty();
    let filtered = b.unfiltered_count != 0;
    let ports;
    let (message, action) = if local {
        let range = rivive::server_info::LAN_PORTS;
        ports = tr(
            "No local servers found (ports %d-%d)",
            "Локальные серверы не найдены (порты %d-%d)",
        )
        .replacen("%d", &range.start().to_string(), 1)
        .replacen("%d", &range.end().to_string(), 1);
        (
            ports.as_str(),
            Some((
                384.,
                tr(
                    "Start and connect to local server",
                    "Запустить и подключиться к локальному серверу",
                ),
            )),
        )
    } else if filtered {
        (
            tr(
                "No servers match your filter criteria",
                "Нет серверов, подходящих под ваш фильтр",
            ),
            Some((240., tr("Reset filter", "Сбросить фильтры"))),
        )
    } else if b.entries.is_empty() && b.loading_servers() {
        (
            tr(
                "Getting server list from master server",
                "Получение списка серверов от мастер-сервера",
            ),
            None,
        )
    } else if b.entries.is_empty() && !b.status.is_empty() {
        (
            tr(
                "Could not get server list from master server",
                "Не удалось получить список серверов от мастер-сервера",
            ),
            None,
        )
    } else {
        (tr("No servers found", "Сервера не найдены"), None)
    };
    let x = midpoint(list);
    let y = list.y + list.h * 0.5;
    let size = (12..=19)
        .rev()
        .find(|&n| c.width(message, n) < list.w)
        .unwrap_or(12);
    let label = fit(c, message, list.w, size);
    c.outlined(
        &label,
        x - c.width(&label, size) * 0.5,
        y + 6. - if action.is_some() { 15.6 } else { 0. },
        size,
        WHITE,
    );
    let Some((width, label)) = action else {
        return false;
    };
    let rect = Rect::new(x - width * 0.5, y + 3.6, width, 21.6);
    if !button(&app.keys, c, rect, label, mouse, false) {
        return false;
    }
    if filtered {
        app.browser.reset_filters();
    } else if app.client.is_some() {
        app.confirm_switch(confirmation::Request::LocalServer);
    } else {
        app.join_menu_server();
    }
    true
}

pub(super) fn keyboard(b: &mut Browser, k: &Keys, selected: &mut bool) {
    if k.clicked() {
        b.input = None;
        *selected = false;
    }
    if k.pressed(KeyCode::Tab) && !k.alt_pressed(KeyCode::Tab) {
        let step = if k.shift_pressed(KeyCode::Tab) { 2 } else { 1 };
        b.select_toolbox((b.pages.toolbox + step) % 3);
        *selected = false;
    }
    if k.ctrl_pressed(KeyCode::KeyF) {
        b.input = Some(Field::Search);
        *selected = true;
    } else if k.ctrl_pressed(KeyCode::KeyX) && k.shift_pressed(KeyCode::KeyX) {
        b.input = Some(Field::Exclude);
        *selected = true;
    }
}

#[test]
fn toolbox_shortcuts_keep_the_server_and_focus_quick_search() {
    let mut keys = Keys::new(vec2(1280., 800.));
    let mut b = Browser::default();
    b.selected = Some(9);
    b.input = Some(Field::GameType);
    b.pages.side_scroll.jump(8.);
    let mut selected = true;
    for tab in [1, 2, 0] {
        keys.press(KeyCode::Tab, false, None);
        keyboard(&mut b, &keys, &mut selected);
        assert_eq!((b.pages.toolbox, b.pages.side_scroll.offset), (tab, 0.));
        assert_eq!(b.selected, Some(9));
        assert!(b.input.is_none() && !selected);
        keys.release_key(KeyCode::Tab);
        keys.finish();
    }
    keys.press(KeyCode::ShiftLeft, false, None);
    keys.press(KeyCode::Tab, false, None);
    keyboard(&mut b, &keys, &mut selected);
    assert_eq!(b.pages.toolbox, 2);
    keys.release_key(KeyCode::Tab);
    keys.finish();
    keys.press(KeyCode::ControlLeft, false, None);
    keys.press(KeyCode::KeyX, false, Some("x"));
    keyboard(&mut b, &keys, &mut selected);
    assert_eq!(b.input, Some(Field::Exclude));
    assert!(selected);
    keys.release_key(KeyCode::KeyX);
    keys.release_key(KeyCode::ShiftLeft);
    keys.finish();
    keys.press(KeyCode::KeyF, false, Some("f"));
    keyboard(&mut b, &keys, &mut selected);
    assert_eq!(b.input, Some(Field::Search));
    assert!(selected);
    assert_eq!(b.pages.toolbox, 2);
}

fn input_field<'a>(id: Field, f: &'a mut Filters, host: &'a mut String) -> &'a mut String {
    match id {
        Field::Search => &mut f.br_filter_string,
        Field::Exclude => &mut f.br_exclude_string,
        Field::Address => host,
        Field::GameType => &mut f.br_filter_gametype,
        Field::AddressFilter => &mut f.br_filter_serveraddress,
        Field::FriendName | Field::FriendClan => unreachable!("friends use their own inputs"),
    }
}

#[test]
fn search_field_shares_command_and_profile_value() -> anyhow::Result<()> {
    let mut f = Filters::default();
    let mut host = String::new();
    f.command("br_filter_string", "Novice")?;
    let search = input_field(Field::Search, &mut f, &mut host);
    assert_eq!(search, "Novice");
    *search = r#"Novice;"Tutorial""#.into();
    let mut profile = serde_json::json!({});
    f.save(&mut profile);
    let mut restored = Filters::default();
    restored.load(&profile);
    let search = input_field(Field::Search, &mut restored, &mut host);
    assert_eq!(search, r#"Novice;"Tutorial""#);
    search.clear();
    assert_eq!(
        restored.command("br_filter_string", "")?,
        "br_filter_string "
    );
    restored.save(&mut profile);
    f.load(&profile);
    assert!(input_field(Field::Search, &mut f, &mut host).is_empty());
    Ok(())
}

pub(super) struct Columns {
    pub star: Rect,
    pub country: Rect,
    pub name: Rect,
    pub mode: Rect,
    pub map: Rect,
    pub friends: Rect,
    pub players: Rect,
    pub ping: Rect,
}

impl Columns {
    pub fn new(left: f32, right: f32, tabs: f32) -> Self {
        // Keep the original text widths at the minimum 1024-unit menu width.
        let extra = (right - left - 724.).max(0.);
        let mode_width = 74. + (extra * 0.5).min(76.);
        // DDNet reserves 20 units for the scrollbar and scales the map column
        // by one eighth of the additional header width.
        let map_width = 144. + (right - left - 600.) / 8.;
        let map = right - 184.8 - map_width;
        let mode = map - mode_width;
        let header = |x, w| Rect::new(x, 53. + tabs, w, 20.);
        Self {
            star: header(left + 24., 24.),
            country: header(left + 48., 38.4),
            name: header(left + 86.4, mode - (left + 86.4)),
            mode: header(mode, mode_width),
            map: header(map, map_width),
            friends: header(right - 184.8, 24.),
            players: header(right - 153.6, 72.),
            ping: header(right - 72., 48.),
        }
    }
}

pub(super) fn midpoint(r: Rect) -> f32 {
    r.x + r.w * 0.5
}

// Keep the list, filter column and input fields in the same menu coordinates.
pub(super) fn controls(renderer: &Renderer, app: &mut App, m: Vec2, left: f32, right: f32) -> bool {
    let c = &renderer.canvas;
    let tr = language(app.locale);
    let side = right + 6.;
    let tabs = app.browser.tab_height;
    let shift = tabs
        + if matches!(app.browser.page(), 6 | 8) {
            if communities::compact(
                renderer,
                app,
                m,
                0,
                Rect::new(side, 52. + tabs, 246., 104.4),
            ) {
                return true;
            }
            114.
        } else {
            0.
        };
    let b = &mut app.browser;
    let k = &app.keys;
    c.rounded(
        Rect::new(side, 79. + shift, 246., 617. - shift),
        6.,
        BLACK.with_alpha(0.3),
    );
    for (i, glyph) in [Icon::List, Icon::Info, Icon::Friends]
        .into_iter()
        .enumerate()
    {
        let r = Rect::new(side + i as f32 * 82., 52. + shift, 82., 28.8);
        let hot = r.contains(m);
        c.rounded(
            r,
            6.,
            BLACK.with_alpha(if hot || i == b.pages.toolbox as usize {
                0.3
            } else {
                0.12
            }),
        );
        glyph.draw(c, vec2(midpoint(r), r.y + 14.), 16, WHITE);
        if hot && k.clicked() {
            b.select_toolbox(i as u8);
            app.selected = false;
        }
    }
    let x = side + 8.;
    let panel = b.pages.toolbox;
    if panel == 1 {
        info(renderer, app, m, x, shift + 88.);
    } else if panel == 2 && friends::compact(renderer, app, m, x, shift + 88.) {
        return true;
    }
    let b = &mut app.browser;
    let k = &app.keys;
    let f = &mut b.filters;
    let mut changed = false;
    if panel == 0 {
        for (y, label, value) in [
            (
                98.,
                tr("Has people playing", "Не пустой сервер"),
                &mut f.br_filter_empty,
            ),
            (
                119.6,
                tr("Count players only", "Считать только игроков"),
                &mut f.br_filter_spectators,
            ),
            (
                141.2,
                tr("Server not full", "Сервер не заполнен"),
                &mut f.br_filter_full,
            ),
            (
                162.8,
                tr("Show friends only", "Только с друзьями"),
                &mut f.br_filter_friends,
            ),
            (184.4, tr("No password", "Без пароля"), &mut f.br_filter_pw),
            (
                206.,
                tr("No login required", "Без логина"),
                &mut f.br_filter_login,
            ),
            (
                227.6,
                tr("Strict gametype filter", "Строгий фильтр р-мов"),
                &mut f.br_filter_gametype_strict,
            ),
            (
                311.,
                tr("Player country:", "Страна игрока:"),
                &mut f.br_filter_country,
            ),
            (
                332.6,
                tr("Filter connecting players", "Только подключившиеся"),
                &mut f.br_filter_connecting_players,
            ),
        ] {
            let width = match y {
                311. => 175.,
                _ => 232.,
            };
            let r = Rect::new(x, y + shift - 9., width, 18.);
            let y = y + shift;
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
            let size = (11..=14)
                .rev()
                .find(|&n| c.width(label, n) <= width - 27.)
                .unwrap_or(11);
            c.outlined(
                &fit(c, label, width - 27., size),
                x + 25.,
                y + 5.,
                size,
                WHITE,
            );
        }
        let code = f.br_filter_country_index;
        let flag = Rect::new(x + 174.4, 300.2 + shift, 43.2, 21.6);
        renderer.flags.draw_alpha(
            c,
            code,
            vec2(x + 196., 311. + shift),
            flag.w,
            if flag.contains(m) {
                1.
            } else if f.br_filter_country {
                0.9
            } else {
                0.5
            },
        );
        if k.clicked() && flag.contains(m) {
            app.flag_picker = Some(country::Picker::browser(&renderer.flags, code, flag));
        }
    }
    let mut address_changed = false;
    for (i, (id, label, rect)) in [
        (
            Field::Search,
            tr("Search:", "Поиск:"),
            Rect::new(left + 189., 626., 229., 19.),
        ),
        (
            Field::Exclude,
            tr("Exclude:", "Исключить:"),
            Rect::new(left + 189., 650., 229., 19.),
        ),
        (
            Field::Address,
            tr("Server address:", "Адрес сервера:"),
            Rect::new(left + 189., 674., 229., 19.),
        ),
        (
            Field::GameType,
            tr("Game types:", "Типы игры:"),
            Rect::new(x + 160., 242. + shift, 72., 22.),
        ),
        (
            Field::AddressFilter,
            tr("Server address:", "Адрес сервера:"),
            Rect::new(x + 160., 271. + shift, 72., 22.),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        if panel != 0 && i >= 3 {
            break;
        }
        let hot = rect.contains(m);
        let clear = i < 3 && hot && m.x >= rect.x + rect.w - 20.;
        let field = input_field(id, f, &mut b.host);
        if hot && k.clicked() {
            b.input = Some(id);
            app.selected = true;
            if clear {
                field.clear();
                changed |= id != Field::Address;
                address_changed |= id == Field::Address;
                app.selected = false;
            }
        }
        let active = b.input == Some(id);
        if active {
            let before = field.clone();
            k.edit(
                field,
                if id == Field::Address { 2048 } else { 127 },
                &mut app.selected,
            );
            if before != *field {
                changed |= id != Field::Address;
                address_changed |= id == Field::Address;
            }
        }
        let font = if i < 3 { 16 } else { 14 };
        let label_x = if i < 2 {
            left + 29.
        } else if i == 2 {
            left + 4.
        } else {
            x
        };
        c.outlined(
            &fit(c, label, rect.x - label_x - 4., font),
            label_x,
            rect.y + 16.,
            font,
            WHITE,
        );
        c.rounded(rect, 3., WHITE.with_alpha(if hot { 0.65 } else { 0.5 }));
        let width = rect.w - if i < 3 { 28. } else { 8. };
        if !active
            || !k.draw_ime_tail(
                c,
                field,
                app.selected,
                (rect.x + 4., rect.y + 15., width),
                font,
            )
        {
            let shown = if active {
                edit_tail(c, field, width, font).to_owned()
            } else {
                fit(c, field, width, font)
            };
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
            if active && !app.selected {
                c.draw_rectangle(
                    rect.x + 5. + c.width(&shown, font),
                    rect.y + 2.,
                    1.,
                    rect.h - 4.,
                    WHITE,
                );
            }
        }
        if i < 3 {
            center(c, "×", rect.x + rect.w - 10., rect.y + 14., 14, WHITE);
        }
    }
    if changed {
        b.search();
    } else if address_changed {
        b.match_host();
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
    if panel == 0 && !b.lan {
        let y = shift + 354.;
        let ranks = b.ranks.enabled;
        for (i, label) in [
            tr("Indicate map finish", "Показ. пройденные карты"),
            tr("Unfinished map", "Только непройденные карты"),
        ]
        .into_iter()
        .enumerate()
        {
            if !b.groups.ranks_available || i == 1 && !ranks {
                break;
            }
            let rect = Rect::new(x, y - 9. + i as f32 * 21.6, 232., 18.);
            let hot = rect.contains(m);
            let checked = if i == 0 {
                ranks
            } else {
                b.filters.br_filter_unfinished_map
            };
            settings::check(c, rect, label, checked, hot);
            if hot && i == 0 {
                let mut hint = tr(
                    "Send name to info.ddnet.org",
                    "Отправлять ник на info.ddnet.org",
                )
                .to_owned();
                if b.ranks.loading() {
                    hint.push_str("...");
                } else if b.ranks.failed {
                    hint.push_str(tr(" (unavailable)", " (нет данных)"));
                } else if let Some(points) = b.ranks.points() {
                    hint.push_str(&format!(" ({points} {})", tr("points", "очк.")));
                }
                let width = c.width(&hint, 14) + 12.;
                c.rounded(Rect::new(x + 230. - width, y - 33., width, 22.), 4., BLACK);
                c.outlined(&hint, x + 236. - width, y - 17., 14, WHITE);
            }
            if hot && k.clicked() {
                if i == 0 {
                    b.indicate_finished(!ranks);
                } else {
                    b.filters.br_filter_unfinished_map ^= true;
                    b.search();
                }
                return true;
            }
        }
        let top = y + if !b.groups.ranks_available {
            -3.6
        } else if ranks {
            39.6
        } else {
            18.
        };
        let col = if b.groups.show_types { 2 } else { 1 };
        if b.groups.filters_available
            && communities::compact(
                renderer,
                app,
                m,
                col,
                Rect::new(x, top, 232., 128.4_f32.min(664. - top)),
            )
        {
            return true;
        }
    }
    let b = &mut app.browser;
    let k = &app.keys;
    if panel == 0
        && button(
            k,
            c,
            Rect::new(side + 6., 669., 234., 22.),
            tr("Reset filter", "Сбросить фильтры"),
            m,
            false,
        )
    {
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
    if app.flag_picker.is_none() && (k.clicked() && connect.contains(m) || k.enter()) {
        let address = b.host.trim().to_owned();
        if !address.is_empty() {
            let locked = b
                .entries
                .iter()
                .any(|entry| entry.locked && entry.endpoint() == address);
            app.join_from_browser(address, locked);
        }
        return true;
    }
    false
}

pub(super) fn player_preview<'a>(
    renderer: &Renderer,
    player: &'a crate::desktop::browser::Player,
    pos: Vec2,
    scale: f32,
) -> Option<&'a str> {
    let eye = if player.afk { 5 } else { 0 };
    match player.skin.as_ref()? {
        PlayerSkin::Legacy(name, colors) => {
            renderer.downloads.browser_preview(name);
            renderer.tee((name, *colors, 1.), pos, scale, 0., Default::default(), eye);
            Some(name)
        }
        PlayerSkin::Seven(skin) => {
            renderer.preview7(skin, pos, scale, 0., eye);
            None
        }
    }
}

fn info(renderer: &Renderer, app: &mut App, m: Vec2, x: f32, top: f32) {
    let c = &renderer.canvas;
    let b = &mut app.browser;
    let tr = language(app.locale);
    let Some(id) = b.selected_id() else {
        center(
            c,
            tr("No server selected", "Сервер не выбран"),
            x + 115.,
            top + 48.,
            16,
            WHITE,
        );
        return;
    };
    let s = &b.entries[id];
    let ping = s.ping_label();
    for (i, (label, value)) in [
        (tr("Version", "Версия"), s.version.as_str()),
        (tr("Game type", "Тип игры"), &s.mode),
        (tr("Ping", "Пинг"), &ping),
    ]
    .into_iter()
    .enumerate()
    {
        let y = top + 14. + i as f32 * 18.;
        c.outlined(label, x + 3., y, 14, MUTED);
        let color = match i {
            1 if app.options.ui_colorize_gametype != 0 => s.mode_color,
            2 => app.hud.browser_ping(s.ping),
            _ => WHITE,
        };
        let size = if i == 0 && c.width(value, 14) > 136. {
            10
        } else {
            14
        };
        c.outlined(&fit(c, value, 136., size), x + 95., y, size, color);
    }
    let starred = s.starred(&b.favorites);
    let star = Rect::new(x, top + 54., 115., 22.);
    settings::check(
        c,
        star,
        tr("Favorite", "Избранное"),
        starred,
        star.contains(m),
    );
    if star.contains(m) && app.keys.clicked() {
        b.favorite(id);
        return;
    }
    if starred {
        let share = Rect::new(x + 115., star.y, 115., 22.);
        settings::check(
            c,
            share,
            tr("Leak IP", "Передавать IP"),
            b.favorites.allows_ping(s),
            share.contains(m),
        );
        if share.contains(m) && app.keys.clicked() {
            b.toggle_favorite_ping(id);
            return;
        }
    }
    if button(
        &app.keys,
        c,
        Rect::new(x, top + 80., 230., 19.),
        tr("Copy info", "Скопировать"),
        m,
        false,
    ) {
        let text = format!("{}\nAddress: ddnet://{}\n", s.name, s.address);
        b.copy_text(text);
        return;
    }
    let mut hint = s.meta.as_ref().and_then(|meta| match meta.skill {
        Some(0) => Some(tr("Casual", "Лёгкий")),
        Some(1) => Some(tr("Normal", "Обычный")),
        Some(2) => Some(tr("Competitive", "Соревновательный")),
        _ => None,
    });
    let has_skins = s.clients.iter().any(|p| p.skin.is_some());
    let text_x = if has_skins { 65. } else { 44. };
    let start = top + 123.;
    let n = ((689. - start) / 30.) as usize;
    let mut list = Rect::new(x, start, 230., n as f32 * 30.);
    let offset = b.pages.side_scroll.compact(
        c,
        &app.keys,
        m,
        &mut list,
        s.clients.len() as f32 * 30.,
        90.,
    );
    let first = (offset / 30.).floor() as usize;
    let width = list.w;
    let highlight = b.filters.highlighter();
    c.menu_clip(Some(list));
    for (i, p) in s.clients.iter().enumerate().skip(first).take(n + 1) {
        let y = start + i as f32 * 30. - offset;
        let r = Rect::new(x, y, width, 28.8);
        let hot = list.contains(m) && r.contains(m);
        let friend = b.friends.contains(&p.name, &p.clan);
        c.rounded(
            r,
            3.,
            if hot {
                WHITE.with_alpha(0.25)
            } else if friend {
                MINT.with_alpha(0.22)
            } else {
                WHITE.with_alpha(0.12)
            },
        );
        if p.playing {
            let score = s.score_label(p.score);
            center(
                c,
                &fit(c, score.strip_prefix("00:").unwrap_or(&score), 41., 11),
                x + 21.,
                y + 19.,
                11,
                WHITE,
            );
        }
        let pos = vec2(x + 53., y + 14.);
        if let Some(name) = player_preview(renderer, p, pos, 0.35)
            && hot
            && Rect::new(x + 42., y, 22., 29.).contains(m)
        {
            hint = Some(name);
        }
        marked_text(
            c,
            &p.name,
            highlight(&p.name),
            vec2(x + text_x, y + 12.),
            width - 32. - text_x,
            12,
            WHITE,
        );
        marked_text(
            c,
            &p.clan,
            highlight(&p.clan),
            vec2(x + text_x, y + 25.),
            width - 32. - text_x,
            10,
            MUTED,
        );
        renderer
            .flags
            .draw(c, p.country, vec2(x + width - 16., y + 14.), 28.);
        if hot && app.keys.clicked() {
            c.menu_clip(None);
            let pair = (p.name.clone(), p.clan.clone());
            b.toggle_friend(&pair.0, &pair.1);
            b.search_preserving_selection();
            return;
        }
    }
    c.menu_clip(None);
    if let Some(hint) = hint {
        center(c, &fit(c, hint, 230., 13), x + 115., top + 117., 13, MINT);
    }
}

#[test]
fn wide_browser_columns_fit_ddrace_and_keep_sort_targets_aligned() {
    let font = fontdue::Font::from_bytes(
        include_bytes!("../../../assets/DejaVuSans.ttf").as_slice(),
        Default::default(),
    )
    .unwrap();
    let mode_width: f32 = "DDraceNetwork"
        .chars()
        .map(|ch| font.metrics(ch, 15.).advance_width)
        .sum();
    let narrow = Columns::new(24., 748., 0.);
    assert!(narrow.name.w >= 205.);
    for (w, h) in [(1280., 800.), (1920., 1080.), (2000., 827.), (3440., 1440.)] {
        let edge = 360. * w / h - 12.;
        let right = 512. + edge - 264.;
        let c = Columns::new(512. - edge + 12., right, 0.);
        assert!(c.name.w >= narrow.name.w);
        assert!(c.mode.w - 5. >= mode_width);
        assert!(c.map.w > narrow.map.w);
        let headers = [
            c.star, c.country, c.name, c.mode, c.map, c.friends, c.players, c.ping,
        ];
        for pair in headers.windows(2) {
            let gap = pair[1].x - (pair[0].x + pair[0].w);
            assert!((-0.001..=9.601).contains(&gap));
        }
        assert!((c.ping.x + c.ping.w - (right - 24.)).abs() < 0.001);
    }
}
