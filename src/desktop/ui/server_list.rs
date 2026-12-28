use super::*;
use crate::desktop::browser::{Filters, PlayerSkin};

fn input_field<'a>(i: usize, f: &'a mut Filters, host: &'a mut String) -> &'a mut String {
    match i {
        0 => &mut f.br_filter_string,
        1 => &mut f.br_exclude_string,
        2 => host,
        3 => &mut f.br_filter_gametype,
        _ => &mut f.br_filter_serveraddress,
    }
}

#[test]
fn search_field_shares_command_and_profile_value() -> anyhow::Result<()> {
    let mut f = Filters::default();
    let mut host = String::new();
    f.command("br_filter_string", "Novice")?;
    let search = input_field(0, &mut f, &mut host);
    assert_eq!(search, "Novice");
    *search = r#"Novice;"Tutorial""#.into();
    let mut profile = serde_json::json!({});
    f.save(&mut profile);
    let mut restored = Filters::default();
    restored.load(&profile);
    let search = input_field(0, &mut restored, &mut host);
    assert_eq!(search, r#"Novice;"Tutorial""#);
    search.clear();
    assert_eq!(
        restored.command("br_filter_string", "")?,
        "br_filter_string "
    );
    restored.save(&mut profile);
    f.load(&profile);
    assert!(input_field(0, &mut f, &mut host).is_empty());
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
    pub fn new(left: f32, right: f32) -> Self {
        // Keep the original text widths at the minimum 1024-unit menu width.
        let extra = (right - left - 724.).max(0.);
        let mode_width = 74. + (extra * 0.5).min(76.);
        let map_width = 176. + (extra * 0.3).min(200.);
        let map = right - 178. - map_width;
        let mode = map - mode_width;
        let header = |x, w| Rect::new(x, 53., w, 20.);
        Self {
            star: header(left + 24., 24.),
            country: header(left + 48., 43.),
            name: header(left + 91., mode - (left + 91.)),
            mode: header(mode, mode_width),
            map: header(map, map_width),
            friends: header(right - 178., 24.),
            players: header(right - 154., 78.),
            ping: header(right - 76., 53.),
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
    let shift = if matches!(app.browser.page(), 6 | 8) {
        if communities::compact(renderer, app, m, 0, Rect::new(side, 52., 246., 104.4)) {
            return true;
        }
        114.
    } else {
        0.
    };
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
    c.rounded(
        Rect::new(side, 79. + shift, 246., 617. - shift),
        6.,
        BLACK.with_alpha(0.3),
    );
    let tabs = [
        (Icon::List, tr("Filters", "Фильтры")),
        (Icon::Info, tr("Players", "Игроки")),
        (Icon::Friends, tr("Friends", "Друзья")),
    ];
    let size = if tabs
        .iter()
        .all(|(_, label)| c.width(label, 13) + 24. <= 82.)
    {
        13
    } else {
        12
    };
    for (i, (glyph, label)) in tabs.into_iter().enumerate() {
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
        let label = fit(c, label, r.w - 20., size);
        let start = midpoint(r) - (16. + c.width(&label, size)) * 0.5;
        glyph.draw(c, vec2(start + 6., r.y + 14.), 12, WHITE);
        text(c, &label, start + 16., r.y + 19., size, WHITE);
        if hot && k.clicked() {
            b.pages.toolbox = i as u8;
            b.pages.side_scroll = 0;
            b.input = 0;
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
                tr("Friends only", "Только друзья"),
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
            let width = match y {
                162.8 => 137.,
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
        if button(
            k,
            c,
            Rect::new(x + 139., 152.8 + shift, 93., 20.),
            tr("Add friend", "Добавить"),
            m,
            false,
        ) {
            b.tool(2);
            b.pages.contacts.field = Some(0);
            app.selected = true;
            return true;
        }
        let code = f.br_filter_country_index;
        let flag = Rect::new(x + 175., 299. + shift, 42., 24.);
        renderer.flags.draw_alpha(
            c,
            code,
            vec2(x + 196., 311. + shift),
            42.,
            if flag.contains(m) || f.br_filter_country {
                1.
            } else {
                0.5
            },
        );
        if k.clicked() && flag.contains(m) {
            app.flag_picker = Some(country::Picker::browser(&renderer.flags, code));
            return true;
        }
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
            Rect::new(x + 160., 242. + shift, 72., 22.),
        ),
        (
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
        let field = input_field(i, f, &mut b.host);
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
            k.edit(field, if i == 2 { 160 } else { 127 }, &mut app.selected);
            changed |= i != 2 && before != *field;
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
        if active {
            c.draw_rectangle(
                rect.x + 5. + c.width(&shown, font),
                rect.y + 2.,
                1.,
                rect.h - 4.,
                WHITE,
            );
        }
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
    if panel == 0 && !b.lan {
        let y = shift + 354.;
        let ranks = b.ranks.enabled;
        for (i, label) in [
            tr("Indicate map finish", "Показывать финиш"),
            tr("Unfinished map", "Непройденная карта"),
        ]
        .into_iter()
        .enumerate()
        {
            if i == 1 && !ranks {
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
                let hint = tr(
                    "Send name to info.ddnet.org",
                    "Отправлять ник на info.ddnet.org",
                );
                let width = c.width(hint, 14) + 12.;
                c.rounded(Rect::new(x + 230. - width, y + 11., width, 22.), 4., BLACK);
                c.outlined(hint, x + 236. - width, y + 27., 14, WHITE);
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
        let region = Rect::new(x, y + 35., 232., 25.);
        if button(
            k,
            c,
            region,
            tr("Server regions  Ctrl+G", "Регионы серверов  Ctrl+G"),
            m,
            false,
        ) {
            app.selected = false;
            b.groups.open = true;
            return true;
        }
        let top = y + 64.;
        let col = if b.groups.show_types { 2 } else { 1 };
        if communities::compact(renderer, app, m, col, Rect::new(x, top, 232., 663. - top)) {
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
            tr("Reset filter", "Сбросить фильтр"),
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
    if k.clicked() && connect.contains(m) || b.input == 2 && k.enter() {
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
    let Some(&id) = b.filtered.get(b.selected) else {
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
    let star = Rect::new(x, top + 54., 230., 22.);
    settings::check(
        c,
        star,
        tr("Favorite", "Избранное"),
        s.starred(&b.favorites),
        star.contains(m),
    );
    if star.contains(m) && app.keys.clicked() {
        b.favorite(id);
        return;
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
    let mut hint = tr(
        "Click a name to add/remove",
        "Клик по имени: в друзья / убрать",
    );
    let has_skins = s.clients.iter().any(|p| p.skin.is_some());
    let text_x = if has_skins { 65. } else { 44. };
    let start = top + 123.;
    let n = ((689. - start) / 30.) as usize;
    let offset = &mut b.pages.side_scroll;
    let list = Rect::new(x, start, 230., n as f32 * 30.);
    if list.contains(m) && app.keys.wheel != 0. {
        *offset = offset.saturating_add_signed(-3 * app.keys.wheel.signum() as isize);
    }
    let max = s.clients.len().saturating_sub(n);
    *offset = (*offset).min(max);
    let mut width = list.w;
    if max > 0 {
        width -= 12.;
        let rail = Rect::new(x + width, start, 12., list.h);
        let thumb = (list.h * n as f32 / s.clients.len() as f32).max(12.);
        let travel = list.h - thumb;
        if rail.contains(m) && (app.keys.left_down() || app.keys.clicked()) {
            *offset =
                (((m.y - start - thumb / 2.) / travel).clamp(0., 1.) * max as f32).round() as usize;
        }
        c.rounded(
            Rect::new(rail.x + 3., start, 6., list.h),
            3.,
            WHITE.with_alpha(0.22),
        );
        c.rounded(
            Rect::new(
                rail.x + 3.,
                start + travel * *offset as f32 / max as f32,
                6.,
                thumb,
            ),
            3.,
            WHITE.with_alpha(0.75),
        );
    }
    for (i, p) in s.clients.iter().skip(*offset).take(n).enumerate() {
        let y = start + i as f32 * 30.;
        let r = Rect::new(x, y, width, 28.8);
        let hot = r.contains(m);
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
            && Rect::new(x + 42., y, 22., 29.).contains(m)
        {
            hint = name;
        }
        c.outlined(
            &fit(c, &p.name, width - 32. - text_x, 12),
            x + text_x,
            y + 12.,
            12,
            WHITE,
        );
        c.outlined(
            &fit(c, &p.clan, width - 32. - text_x, 10),
            x + text_x,
            y + 25.,
            10,
            MUTED,
        );
        renderer
            .flags
            .draw(c, p.country, vec2(x + width - 16., y + 14.), 28.);
        if hot && app.keys.clicked() {
            let pair = (p.name.clone(), p.clan.clone());
            b.toggle_friend(&pair.0, &pair.1);
            b.search_preserving_selection();
            return;
        }
    }
    if !s.clients.is_empty() {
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
    let narrow = Columns::new(24., 748.);
    assert_eq!(narrow.name.w, 205.);
    for (w, h) in [(1280., 800.), (1920., 1080.), (2000., 827.), (3440., 1440.)] {
        let edge = 360. * w / h - 12.;
        let right = 512. + edge - 264.;
        let c = Columns::new(512. - edge + 12., right);
        assert!(c.name.w >= narrow.name.w);
        assert!(c.mode.w - 5. >= mode_width);
        assert!(c.map.w > narrow.map.w);
        let headers = [
            c.star, c.country, c.name, c.mode, c.map, c.friends, c.players, c.ping,
        ];
        for pair in headers.windows(2) {
            assert!((pair[0].x + pair[0].w - pair[1].x).abs() < 0.001);
        }
        assert!((c.ping.x + c.ping.w - (right - 23.)).abs() < 0.001);
    }
}
