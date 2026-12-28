use super::*;
use crate::desktop::controls::ITEMS;

pub(super) struct List {
    query: String,
    focused: bool,
    current: usize,
    closed: [bool; 10],
    scroll: Scroll,
}
impl Default for List {
    fn default() -> Self {
        let mut closed = [false; 10];
        closed[9] = true; // DDNet initially collapses Custom.
        Self {
            query: String::new(),
            focused: false,
            current: 0,
            closed,
            scroll: Scroll::default(),
        }
    }
}

impl App {
    pub(super) fn bindings_page(
        &mut self,
        r: &Renderer,
        m: Vec2,
        left: f32,
        right: f32,
        editing_number: bool,
    ) {
        let tr = language(self.locale);
        let c = &r.canvas;
        let click = self.keys.clicked();
        let area = Rect::new(left, 64.8, right - left - 24., 583.2);
        let w = (area.w - 12.) / 2.;
        let x = left + w + 12.;
        let items = rows(self, 5, 0);
        let mouse_rows: Vec<_> = items
            .iter()
            .filter(|row| {
                row.key.contains("mouse") && row.key != "cl_spectator_mouseclicks"
                    || row.key.starts_with("cl_dyncam")
            })
            .collect();
        let mouse_h = 53.6 + 26. * mouse_rows.len() as f32;
        let list = &mut self.settings.bindings;
        let search = Rect::new(left + 22., 660., right - left - 466., 24.);
        if click {
            list.focused = search.contains(m);
            self.selected = false;
        }
        if !editing_number && self.keys.ctrl_pressed(KeyCode::KeyF) {
            list.focused = true;
            self.selected = true;
        }
        let before = list.query.clone();
        if list.focused && !editing_number {
            self.keys.edit(&mut list.query, 48, &mut self.selected);
        }
        let clear = Rect::new(search.x + search.w - 24., 660., 24., 24.);
        if click && clear.contains(m) {
            list.query.clear();
        }
        let changed = list.query != before;
        let cycle = !editing_number && (self.keys.enter() || self.keys.pressed(KeyCode::Tab));
        if changed {
            list.current = 0;
        }
        c.outlined("\u{f002}", left, 677., 13, WHITE);
        c.rounded(search, 4., WHITE.with_alpha(0.5));
        let placeholder = list.query.is_empty();
        let query = if placeholder {
            tr("Search", "Поиск")
        } else {
            &list.query
        };
        if !list.focused
            || editing_number
            || !self.keys.draw_ime_tail(
                c,
                &list.query,
                self.selected,
                (search.x + 4., 678., search.w - 32.),
                15,
            )
        {
            let shown = fit(c, query, search.w - 32., 15);
            if list.focused && !editing_number {
                let width = if placeholder { 0. } else { c.width(&shown, 15) };
                if self.selected && width > 0. {
                    c.draw_rectangle(search.x + 4., search.y + 2., width, 20., BLUE);
                } else {
                    c.draw_rectangle(search.x + 4. + width, search.y + 3., 1., 18., WHITE);
                }
            }
            c.outlined(
                &shown,
                search.x + 4.,
                678.,
                15,
                WHITE.with_alpha(if placeholder { 0.7 } else { 1. }),
            );
        }
        c.draw_rectangle(clear.x, clear.y, 24., 24., BLACK.with_alpha(0.25));
        c.outlined("×", clear.x + 5., 677., 16, WHITE);
        let filter = list.query.to_lowercase();
        let reset = Rect::new(right - 240., 660., 240., 24.);
        let caption = tr("Reset to defaults", "Сбросить настройки");
        c.rounded(
            reset,
            5.,
            WHITE.with_alpha(if reset.contains(m) { 0.65 } else { 0.5 }),
        );
        c.outlined(
            caption,
            reset.x + (reset.w - c.width(caption, 15)) / 2.,
            678.,
            15,
            WHITE,
        );
        if reset.contains(m) && click {
            self.confirm_switch(confirmation::Request::ResetControls);
            return;
        }
        let mouse = if area.contains(m) {
            m
        } else {
            Vec2::splat(-2000.)
        };
        let groups: [(_, _, &[Action]); 10] = [
            (
                left,
                tr("Movement", "Движение"),
                &[
                    Action::Left,
                    Action::Right,
                    Action::Jump,
                    Action::Fire,
                    Action::Hook,
                    Action::Preview,
                    Action::Kill,
                    Action::ZoomIn,
                    Action::ZoomOut,
                    Action::ZoomReset,
                ],
            ),
            (
                left,
                tr("Weapon", "Оружие"),
                &[
                    Action::Weapon(1),
                    Action::Weapon(2),
                    Action::Weapon(3),
                    Action::Weapon(4),
                    Action::Weapon(5),
                    Action::Next,
                    Action::Previous,
                ],
            ),
            (
                left,
                tr("Spectator", "Наблюдение"),
                &[
                    Action::Spectate,
                    Action::SpecMenu,
                    Action::SpecNext,
                    Action::SpecPrevious,
                    Action::SpecClosest,
                    Action::SpecAuto,
                    Action::SpecLock,
                ],
            ),
            (x, tr("Voting", "Голосование"), &[Action::Yes, Action::No]),
            (
                x,
                tr("Chat", "Чат"),
                &[
                    Action::Chat,
                    Action::TeamChat,
                    Action::CONVERSE,
                    Action::CHAT_COMMAND,
                    Action::ShowChat,
                ],
            ),
            (
                x,
                tr("Dummy", "Дамми"),
                &[Action::Swap, Action::Copy, Action::Hammer],
            ),
            (
                x,
                tr("Practice", "Тренировка"),
                &[Action::Teleport, Action::TeleportPartner],
            ),
            (
                x,
                tr("Miscellaneous", "Разное"),
                &[
                    Action::Emote,
                    Action::Screenshot,
                    Action::Scoreboard,
                    Action::ScoreCursor,
                    Action::RemoteConsole,
                    Action::Statboard,
                    Action::Entities,
                    Action::Ready,
                    Action::Dummy,
                    Action::GhostMenu,
                    Action::Voting,
                    Action::SaveReplay,
                ],
            ),
            (
                x,
                tr("Sound and input", "Звук и ввод"),
                &[
                    Action::Mute,
                    Action::Louder,
                    Action::Quieter,
                    Action::SoundPanel,
                    Action::SensDown,
                    Action::SensUp,
                ],
            ),
            (x, tr("Custom", "Кастомизация"), &[]),
        ];
        let mut sections = Vec::new();
        let mut matches = Vec::new();
        let controller = self.keys.camera.inp_controller_enable != 0;
        let controller_h = if controller { 273. } else { 79.2 };
        let mut columns = [mouse_h + 12. + controller_h + 12., 0.];
        let mut bound = self.keys.bindings.by_command();
        let mut idx = 0;
        for (i, (start, title, actions)) in groups.into_iter().enumerate() {
            let col = usize::from(start == x);
            let mut rows = Vec::new();
            // DDNet uses a 600-unit canvas, scaled to 720 units here.
            let mut h = 43.2;
            let mut options = Vec::new();
            for action in actions {
                let (_, en, ru) = ITEMS.iter().find(|(a, _, _)| a == action).unwrap();
                let label = match action {
                    Action::Preview => tr("Hook collisions", ru),
                    Action::Kill => tr("Kill", "Умереть"),
                    Action::ZoomReset => tr("Default zoom", ru),
                    Action::Weapon(2) => tr("Pistol", ru),
                    Action::Previous => tr("Prev. weapon", ru),
                    Action::Swap => tr("Toggle dummy", ru),
                    Action::Copy => tr("Dummy copy", ru),
                    Action::Hammer => tr("Hammerfly dummy", ru),
                    Action::Teleport => tr("Teleport to cursor", "Телепорт к прицелу"),
                    Action::Statboard => tr("Statboard", ru),
                    Action::Entities => tr("Show entities", ru),
                    _ => tr(en, ru),
                };
                let command = action.binding_command();
                let keys = bound.remove(&command).unwrap_or_default();
                options.push((command, Some(label), keys));
            }
            // Only commands without an exact predefined row belong to Custom.
            if actions.is_empty() {
                options.extend(
                    std::mem::take(&mut bound)
                        .into_iter()
                        .map(|(command, keys)| (command, None, keys)),
                );
            }
            for (command, label, keys) in options {
                idx += 1;
                let matched = !filter.is_empty()
                    && (label.is_some_and(|s| s.to_lowercase().contains(&filter))
                        || command.to_lowercase().contains(&filter));
                if matched {
                    if changed || cycle {
                        list.closed[i] = false;
                    }
                    matches.push((idx, columns[col] + h));
                }
                let reader = self.keys.binding.as_ref().filter(|r| r.command == command);
                let adding = reader.is_some_and(|r| r.previous.is_none());
                let slots = (keys.len() + usize::from(adding)).max(1);
                let height = 28.8 + 26.4 * (slots - 1) as f32;
                if let Some(reader) = reader {
                    let slot = keys
                        .iter()
                        .position(|k| Some(k) == reader.previous.as_ref())
                        .unwrap_or(keys.len());
                    let y = columns[col] + h + 26.4 * slot as f32;
                    list.scroll
                        .jump(list.scroll.offset.clamp(y + 38.4 - area.h, y - 9.6));
                }
                rows.push((idx, command, label, keys, h, height, matched, slots));
                h += height + 4.8;
            }
            if rows.is_empty() {
                continue;
            }
            let extra: &[&str] = match i {
                2 => &["cl_spectator_mouseclicks"],
                5 => &["cl_dummy_resetonswitch", "cl_dummy_restore_weapon"],
                8 => &[
                    "cl_touch_controls",
                    "cl_back_button",
                    "inp_translated_keys",
                    "inp_ignored_modifiers",
                ],
                _ => &[],
            };
            if list.closed[i] {
                rows.clear();
                h = 43.2;
            } else {
                h += 7.2 + 26. * extra.len() as f32;
            }
            sections.push((i, start, columns[col], h, title, rows, extra));
            columns[col] += h + 12.;
        }
        let count = matches.len();
        if list.current >= count {
            list.current = 0;
        }
        if cycle && !changed && count > 0 {
            let back = [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Tab]
                .into_iter()
                .any(|key| self.keys.shift_pressed(key));
            list.current = (list.current + if back { count - 1 } else { 1 }) % count;
        }
        let current = matches.get(list.current).copied();
        if !filter.is_empty() {
            let status = if let Some((_, y)) = current {
                if changed || cycle {
                    list.scroll
                        .jump(list.scroll.offset.clamp(y + 38.4 - area.h, y - 9.6));
                }
                tr("Match %d of %d", "%d совпадения из %d")
                    .replacen("%d", &(list.current + 1).to_string(), 1)
                    .replacen("%d", &count.to_string(), 1)
            } else {
                tr("No results", "Не найдено").into()
            };
            c.outlined(
                &status,
                right - 342. - c.width(&status, 16) / 2.,
                677.,
                16,
                WHITE,
            );
        }
        let mut viewport = Rect::new(left, area.y, right - left, area.h);
        let top = area.y
            - list.scroll.list(
                c,
                &self.keys,
                m,
                &mut viewport,
                columns[0].max(columns[1]) - 12.,
                144.,
            );
        c.menu_clip(Some(area));
        let panel = |x, y, h, title: &str| {
            c.rounded(Rect::new(x, y, w, h), 12., WHITE.with_alpha(0.25));
            c.outlined(title, x + 13., y + 29., 19, WHITE);
        };
        {
            panel(left, top, mouse_h, tr("Mouse", "Мышь"));
            for (i, row) in mouse_rows.iter().enumerate() {
                let label = match row.key {
                    "inp_mousesens" => tr("Ingame mouse sens.", "Чувств. в игре"),
                    "ui_mousesens" => tr("UI mouse sens.", "Чувств. меню"),
                    _ => row.label,
                };
                self.appearance_row(
                    c,
                    mouse,
                    row,
                    Rect::new(left + 12., top + 43. + 26. * i as f32, w - 24., 24.),
                    label,
                );
            }
            panel(
                left,
                top + mouse_h + 12.,
                controller_h,
                tr("Controller", "Геймпад"),
            );
            for (i, item) in items
                .iter()
                .filter(|row| {
                    row.key.starts_with("inp_controller") || row.key == "ui_controller_sens"
                })
                .take(if controller { 7 } else { 1 })
                .enumerate()
            {
                self.appearance_row(
                    c,
                    mouse,
                    item,
                    Rect::new(
                        left + 12.,
                        top + mouse_h + 55.2 + 30. * i as f32,
                        w - 24.,
                        24.,
                    ),
                    item.label,
                );
            }
        }
        let mut edit = None;
        for (i, x, offset, h, title, rows, extra) in sections {
            let y = top + offset;
            if y + h < area.y || y > area.y + area.h {
                continue;
            }
            panel(x, y, h, title);
            let head = Rect::new(x, y, w, 43.2);
            let closed = self.settings.bindings.closed[i];
            if click && head.contains(mouse) {
                self.settings.bindings.closed[i] = !closed;
            }
            if closed {
                ui::Icon::Slower
            } else {
                ui::Icon::Faster
            }
            .draw(
                c,
                vec2(x + w - 23., y + 21.6),
                17,
                WHITE.with_alpha(if head.contains(mouse) { 1. } else { 0.65 }),
            );
            if !closed {
                let mut top = y + h - 7.2 - extra.len() as f32 * 26.;
                for &key in extra {
                    let row = items.iter().find(|row| row.key == key).unwrap();
                    self.appearance_row(
                        c,
                        mouse,
                        row,
                        Rect::new(x + 12., top, w - 24., 24.),
                        row.label,
                    );
                    top += 26.;
                }
            }
            for (idx, command, label, keys, dy, height, matched, slots) in rows {
                let label = label.unwrap_or(&command);
                let y = y + dy;
                c.rounded(
                    Rect::new(x + 12., y, w - 24., height),
                    6.,
                    BLACK.with_alpha(0.1),
                );
                let label_w = (w - 28.8) / 3.;
                let start = x + 20.4 + label_w;
                let color = if current.is_some_and(|(id, _)| id == idx) {
                    Color::from_hex(0x1a1aff)
                } else if matched {
                    Color::from_hex(0x6666e6)
                } else {
                    WHITE
                };
                let size = (11..=15)
                    .rev()
                    .find(|&s| c.width(label, s) <= label_w)
                    .unwrap_or(11);
                c.outlined(
                    &fit(c, label, label_w, size),
                    x + 16.,
                    y + 14.4 + size as f32 * 0.35,
                    size,
                    color,
                );
                let add = Rect::new(start, y + 2.4, 24., 24.);
                c.rounded(
                    add,
                    5.,
                    WHITE.with_alpha(if add.contains(mouse) { 0.65 } else { 0.5 }),
                );
                c.outlined(
                    "+",
                    start + (24. - c.width("+", 18)) / 2.,
                    add.y + 18.,
                    18,
                    WHITE,
                );
                if add.contains(mouse) && click {
                    edit = Some((command.clone(), None));
                }
                for j in 0..slots {
                    let key = keys.get(j);
                    let b = Rect::new(
                        start + 26.4,
                        y + 2.4 + 26.4 * j as f32,
                        x + w - start - 40.8,
                        24.,
                    );
                    let field = Rect::new(b.x, b.y, b.w - b.h, b.h);
                    let trash = Rect::new(b.x + field.w, b.y, b.h, b.h);
                    let reader = self
                        .keys
                        .binding
                        .as_ref()
                        .filter(|r| r.command == command && r.previous.as_ref() == key);
                    let tint =
                        |r: Rect| WHITE.with_alpha(if r.contains(mouse) { 0.65 } else { 0.5 });
                    let color = if reader.is_some() {
                        Color([0., 1., 0., 0.4])
                    } else {
                        tint(field)
                    };
                    c.rounded_corners(field, 6., color, [true, false, true, false]);
                    c.rounded_corners(trash, 6., tint(trash), [false, true, false, true]);
                    let name = match reader {
                        Some(r) if r.message.is_empty() => {
                            tr("Press a key…", "Нажмите любую кнопку…")
                        }
                        Some(r) => &r.message,
                        None => key.map_or("", String::as_str),
                    };
                    if !name.is_empty() {
                        let label = fit(c, name, field.w - 4., 16);
                        c.outlined(
                            &label,
                            b.x + (field.w - c.width(&label, 16)) / 2.,
                            b.y + 18.,
                            16,
                            WHITE,
                        );
                    }
                    c.outlined("\u{f1f8}", trash.x + 5., trash.y + 18., 16, WHITE);
                    if field.contains(mouse) && click {
                        edit = Some((command.clone(), key.cloned()));
                    } else if let Some(name) = key
                        && (trash.contains(mouse) && click
                            || field.contains(mouse)
                                && self.keys.button_pressed(winit::event::MouseButton::Right))
                    {
                        self.keys.bindings.remove_command(name, &command);
                    }
                }
            }
        }
        c.menu_clip(None);
        if let Some((command, previous)) = edit {
            self.edit_binding(command, previous);
        }
    }
}
