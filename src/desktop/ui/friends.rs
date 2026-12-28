//! Cached contacts are independent of the current text and server filters.
use super::*;
use crate::desktop::browser::Field;

pub(super) fn confirm_remove(renderer: &Renderer, app: &mut App, mouse: Vec2) {
    let b = &mut app.browser;
    let Some((name, clan)) = &b.pages.contacts.confirm else {
        return;
    };
    let tr = language(app.locale);
    let c = &renderer.canvas;
    dialog::frame(
        c,
        tr("Remove friend", "Удалить друга"),
        BLACK.with_alpha(0.65),
    );
    let (question, target) = if name.is_empty() {
        (
            tr(
                "Are you sure that you want to remove the clan '%s' from your friends list?",
                "Удалить клан '%s' из списка друзей?",
            ),
            clan,
        )
    } else {
        (
            tr(
                "Are you sure that you want to remove the player '%s' from your friends list?",
                "Удалить игрока '%s' из списка друзей?",
            ),
            name,
        )
    };
    dialog::line(c, &question.replace("%s", target), 358., 18, WHITE);
    let k = &app.keys;
    let cancel = dialog::action(c, dialog::LEFT, mouse, tr("No", "Нет")) && k.clicked()
        || k.pressed(KeyCode::Escape)
        || k.pressed(KeyCode::KeyN);
    let remove = dialog::action(c, dialog::RIGHT, mouse, tr("Yes", "Да")) && k.clicked()
        || k.enter()
        || k.pressed(KeyCode::KeyY);
    if cancel || remove {
        if !cancel {
            b.friends.remove(name, clan);
            b.search_preserving_selection();
        }
        b.clear_focus();
        app.selected = false;
    }
}

fn contact_error(message: &str, locale: crate::desktop::Locale) -> &str {
    match (locale.is_russian(), message) {
        (true, "missing player or clan") => "Введите имя или клан",
        (true, "invalid player or clan") => "Неверное имя или клан",
        (true, "contact limit reached") => "Список друзей заполнен",
        _ => message,
    }
}

pub(super) fn compact(renderer: &Renderer, app: &mut App, m: Vec2, x: f32, top: f32) -> bool {
    let c = &renderer.canvas;
    let k = &app.keys;
    let tr = language(app.locale);
    let b = &mut app.browser;
    b.update_contacts();
    let selected_server = b.selected_id();
    let page = &mut b.pages.contacts;
    let mut clicked = None;
    let mut area = Rect::new(x, top, 230., 595. - top);
    let mut counts = [0usize; 3];
    for row in &page.rows {
        let group = if row.server.is_none() {
            2
        } else {
            usize::from(row.saved.0.is_empty())
        };
        counts[group] += 1;
    }
    let help = |i: usize| {
        counts[i] == 0
            && i < 2
            && !b
                .friends
                .entries()
                .any(|(name, _)| name.is_empty() == (i == 1))
    };
    let row_height = |i| if i == 2 { 31.2 } else { 43.2 };
    let mut total = 3. * 24.;
    for (i, &count) in counts.iter().enumerate() {
        if !b.pages.collapsed[i] {
            total += if help(i) {
                53.
            } else {
                (row_height(i) + 3.) * count as f32
            };
        }
    }
    let mut y = top - b.pages.side_scroll.compact(c, k, m, &mut area, total, 96.);
    c.menu_clip(Some(area));
    for (i, title) in [
        tr("Online friends (%d)", "Друзья в сети (%d)"),
        tr("Online clanmates (%d)", "Соклановцы (%d)"),
        app.locale.in_context("friends (server browser)")("Offline (%d)", "Не в сети (%d)"),
    ]
    .into_iter()
    .enumerate()
    {
        let rows = page.rows.iter().enumerate().filter(|(_, r)| match i {
            0 => r.server.is_some() && !r.saved.0.is_empty(),
            1 => r.server.is_some() && r.saved.0.is_empty(),
            _ => r.server.is_none(),
        });
        let count = counts[i];
        let r = Rect::new(x, y, area.w, 21.);
        let hot = area.contains(m) && r.contains(m);
        c.rounded(r, 4., WHITE.with_alpha(if hot { 0.45 } else { 0.24 }));
        let collapsed = &mut b.pages.collapsed[i];
        if hot && k.clicked() {
            *collapsed ^= true;
        }
        let label = format!(
            "{}  {}",
            if *collapsed { "+" } else { "−" },
            title.replace("%d", &count.to_string())
        );
        c.outlined(
            &fit(c, &label, area.w - 12., 14),
            x + 6.,
            y + 16.,
            14,
            WHITE,
        );
        y += 24.;
        if *collapsed {
            continue;
        }
        if help(i) {
            let lines = if i == 0 {
                [
                    tr("Add friends by entering their", "Добавьте друга внизу"),
                    tr("name below or by clicking", "или нажмите на имя"),
                    tr("their name in the player list.", "в списке игроков."),
                ]
            } else {
                [
                    tr("Add clanmates by entering", "Добавьте соклановцев:"),
                    tr("their clan below and leaving", "укажите клан внизу,"),
                    tr("the name blank.", "оставив имя пустым."),
                ]
            };
            for label in lines {
                c.outlined(label, x + 3., y + 13., 13, WHITE);
                y += 16.;
            }
            y += 5.;
        }
        for (index, row) in rows {
            let height = row_height(i);
            let r = Rect::new(x, y, area.w, height);
            if y + height >= top && y < 595. {
                let hot = area.contains(m) && r.contains(m);
                let remove = Rect::new(x + area.w - 20., y + 2., 19., 19.);
                let server = row.server.and_then(|id| b.entries.get(id));
                let selected = row.server.is_some() && row.server == selected_server;
                let color = if server.is_none() {
                    WHITE.with_alpha(if hot { 0.24 } else { 0.08 })
                } else {
                    MINT.with_alpha(if hot || selected { 0.34 } else { 0.16 })
                };
                c.rounded(r, 4., color);
                if let Some(s) = server {
                    if let Some(player) = s.clients.get(row.player) {
                        server_list::player_preview(renderer, player, vec2(x + 15., y + 16.), 0.39);
                    }
                    let icon =
                        b.groups
                            .icons
                            .draw(c, &s.group.id, vec2(x + 14., y + 36.), true, 24.);
                    let info = format!("{} | {} | {}", s.map, s.mode, s.ping_label());
                    let indent = if icon { 30. } else { 4. };
                    c.outlined(
                        &fit(c, &info, area.w - 6. - indent, 11),
                        x + indent,
                        y + 40.,
                        11,
                        WHITE,
                    );
                }
                c.outlined(
                    &fit(c, &row.name, area.w - 54., 13),
                    x + 30.,
                    y + 14.,
                    13,
                    WHITE,
                );
                c.outlined(
                    &fit(c, &row.clan, area.w - 54., 11),
                    x + 30.,
                    y + 26.,
                    11,
                    MUTED,
                );
                if hot {
                    c.outlined(
                        "\u{f1f8}",
                        remove.x + 2.,
                        y + 17.,
                        14,
                        if remove.contains(m) { WHITE } else { MUTED },
                    );
                }
                if hot && k.clicked() {
                    if remove.contains(m) {
                        page.confirm = Some(row.saved.clone());
                    } else if let Some(id) = row.server {
                        let join = page.last_click.is_some_and(|(previous, at)| {
                            previous == index && at.elapsed() < Duration::from_millis(450)
                        });
                        page.last_click = (!join).then(|| (index, Instant::now()));
                        clicked = Some((id, join));
                    }
                }
            }
            y += height + 3.;
        }
    }
    c.menu_clip(None);
    if page.confirm.is_some() {
        return true;
    }
    if let Some((id, join)) = clicked {
        if join {
            select_server(app, id);
        } else {
            b.host = b.entries[id].endpoint();
            b.match_host();
            if b.selected.is_some() {
                b.select(0);
            }
        }
        return true;
    }
    for (i, (field, label)) in [
        (Field::FriendName, tr("Name:", "Имя:")),
        (Field::FriendClan, tr("Clan:", "Клан:")),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 614. + i as f32 * 26.;
        let r = Rect::new(x + 92., y, 138., 22.);
        if r.contains(m) && k.clicked() {
            b.input = Some(field);
            app.selected = true;
        }
        let active = b.input == Some(field);
        let value = &mut page.input[i];
        if active {
            let before = value.clone();
            k.edit(value, 63, &mut app.selected);
            if *value != before {
                page.error.clear();
            }
        }
        c.outlined(label, x, y + 17., 15, WHITE);
        c.rounded(
            r,
            3.,
            if active && app.selected {
                BLUE
            } else {
                WHITE.with_alpha(0.5)
            },
        );
        if active && k.draw_ime_tail(c, value, app.selected, (r.x + 4., y + 16., 126.), 14) {
            continue;
        }
        let shown = if active {
            edit_tail(c, value, 126., 14).to_owned()
        } else {
            fit(c, value, 126., 14)
        };
        c.outlined(&shown, r.x + 4., y + 16., 14, WHITE);
        if active {
            c.draw_rectangle(r.x + 5. + c.width(&shown, 14), y + 3., 1., 16., WHITE);
        }
    }
    if !page.error.is_empty() {
        let message = contact_error(&page.error, app.locale);
        c.outlined(&fit(c, message, 230., 12), x, 609., 12, PINK);
    }
    if button(
        k,
        c,
        Rect::new(x, 667., 230., 23.),
        if page.input[0].is_empty() && !page.input[1].is_empty() {
            tr("Add clan", "Добавить клан")
        } else {
            tr("Add friend", "Добавить друга")
        },
        m,
        false,
    ) || k.enter() && matches!(b.input, Some(Field::FriendName | Field::FriendClan))
    {
        match b.friends.add(&page.input[0], &page.input[1]) {
            Ok(()) => {
                page.input = Default::default();
                page.error.clear();
                b.search_preserving_selection();
            }
            Err(err) => page.error = err.to_string(),
        }
        return true;
    }
    false
}
