use super::*;
use crate::desktop::controls::ITEMS;

#[derive(Default)]
pub(super) struct List {
    query: String,
    closed: [bool; 10],
    offset: f32,
    grab: Option<f32>,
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
        if self.keys.pressed(KeyCode::PageDown) && self.settings.sub == 0 {
            self.settings.sub = 1;
            self.keys.reset();
        } else if self.keys.pressed(KeyCode::PageUp) && self.settings.page == 0 {
            self.settings.sub = 0;
        }
        if self.settings.sub == 1 {
            self.option_page(r, m, 5);
            return;
        }
        let tr = language(self.ru);
        let c = &r.canvas;
        let click = self.keys.clicked();
        let area = Rect::new(left, 64., right - left - 24., 584.);
        let w = (area.w - 12.) / 2.;
        let x = left + w + 12.;
        let list = &mut self.settings.bindings;
        let search = Rect::new(left + 22., 660., w + 20., 24.);
        if self.keys.ctrl_pressed(KeyCode::KeyF) {
            self.selected = true;
        }
        let before = list.query.clone();
        if !editing_number {
            self.keys.edit(&mut list.query, 48, &mut self.selected);
        }
        let clear = Rect::new(search.x + search.w - 24., 660., 24., 24.);
        if click && clear.contains(m) {
            list.query.clear();
        }
        if list.query != before {
            list.offset = 0.;
        }
        c.outlined("\u{f002}", left, 677., 13, WHITE);
        c.rounded(search, 4., WHITE.with_alpha(0.5));
        c.outlined(
            if list.query.is_empty() {
                tr("Search", "Поиск")
            } else {
                &list.query
            },
            search.x + 4.,
            677.,
            16,
            WHITE,
        );
        c.draw_rectangle(clear.x, clear.y, 24., 24., BLACK.with_alpha(0.25));
        c.outlined("×", clear.x + 5., 677., 16, WHITE);
        let filter = list.query.to_lowercase();
        if appearance::small_button(
            c,
            Rect::new(right - 240., 660., 240., 24.),
            tr("Reset to defaults", "Сбросить настройки"),
            m,
        ) && click
        {
            self.edit_binding(None, None);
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
                ],
            ),
            (
                left,
                tr("Weapons", "Оружие"),
                &[
                    Action::Weapon(1),
                    Action::Weapon(2),
                    Action::Weapon(3),
                    Action::Weapon(4),
                    Action::Weapon(5),
                    Action::Previous,
                    Action::Next,
                ],
            ),
            (
                left,
                tr("View", "Камера"),
                &[
                    Action::ZoomIn,
                    Action::ZoomOut,
                    Action::ZoomReset,
                    Action::Entities,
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
                &[Action::Chat, Action::TeamChat, Action::ShowChat],
            ),
            (
                x,
                "Dummy",
                &[Action::Swap, Action::Copy, Action::Hammer, Action::Dummy],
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
                    Action::Ready,
                    Action::Emote,
                    Action::Scoreboard,
                    Action::ScoreCursor,
                    Action::Statboard,
                    Action::GhostMenu,
                    Action::Voting,
                    Action::Screenshot,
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
        ];
        let mut columns = [0., 0.];
        let mut sections = Vec::new();
        let controller = self.keys.camera.inp_controller_enable != 0;
        let controller_h = if controller { 273. } else { 81. };
        if filter.is_empty() {
            columns[0] = 106. + 12. + controller_h + 12.;
        }
        for (i, (start, title, actions)) in groups.into_iter().enumerate() {
            let col = usize::from(start == x);
            let mut rows = Vec::new();
            let mut h = 42.;
            for action in actions {
                let Some(idx) = ITEMS.iter().position(|(a, _, _)| a == action) else {
                    continue;
                };
                let (_, en, ru) = ITEMS[idx];
                let label = tr(en, ru);
                let mut keys = self.keys.bindings.assigned(action);
                keys.sort_by_key(|key| match key.as_str() {
                    "w" | "t" => 0,
                    "space" | "return" => 1,
                    _ => 2,
                });
                if !filter.is_empty()
                    && !label.to_lowercase().contains(&filter)
                    && !title.to_lowercase().contains(&filter)
                    && !keys.iter().any(|key| key.contains(&filter))
                {
                    continue;
                }
                rows.push((idx, label, keys, h));
                h += 34. + 28. * rows.last().unwrap().2.len().saturating_sub(1) as f32;
            }
            if rows.is_empty() {
                continue;
            }
            if list.closed[i] && filter.is_empty() {
                rows.clear();
                h = 36.;
            }
            sections.push((i, start, columns[col], h + 7., title, rows));
            columns[col] += h + 19.;
        }
        let max = (columns[0].max(columns[1]) - area.h).max(0.);
        list.offset = (list.offset - self.keys.wheel * 75.).clamp(0., max);
        if !self.keys.left_down() {
            list.grab = None;
        }
        if max > 0. {
            let rail = Rect::new(right - 18., 70., 12., 572.);
            let h = rail.h * area.h / (area.h + max);
            let y = rail.y + (rail.h - h) * list.offset / max;
            if click && rail.contains(m) {
                list.grab = Some(if (y..=y + h).contains(&m.y) {
                    m.y - y
                } else {
                    h / 2.
                });
            }
            if let Some(grab) = list.grab {
                list.offset = max * ((m.y - rail.y - grab) / (rail.h - h)).clamp(0., 1.);
            }
            c.rounded(rail, 6., WHITE.with_alpha(0.25));
            c.rounded(Rect::new(rail.x, y, rail.w, h), 6., WHITE.with_alpha(0.7));
        }
        let top = area.y - list.offset;
        c.menu_clip(Some(area));
        let panel = |x, y, h, title: &str| {
            c.rounded(Rect::new(x, y, w, h), 12., WHITE.with_alpha(0.25));
            c.outlined(title, x + 12., y + 28., 19, WHITE);
        };
        if filter.is_empty() {
            let items = rows(self, 5, 0);
            panel(left, top, 106., tr("Mouse", "Мышь"));
            for (i, label) in [
                tr("Ingame mouse sens.", "Чувств. в игре"),
                tr("UI mouse sens.", "Чувств. меню"),
            ]
            .into_iter()
            .enumerate()
            {
                self.appearance_row(
                    c,
                    mouse,
                    &items[i],
                    Rect::new(left + 12., top + 43. + 26. * i as f32, w - 24., 24.),
                    label,
                );
            }
            panel(left, top + 118., controller_h, tr("Controller", "Геймпад"));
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
                    Rect::new(left + 12., top + 163. + 30. * i as f32, w - 24., 24.),
                    item.label,
                );
            }
        }
        let mut edit = None;
        for (i, x, offset, h, title, rows) in sections {
            let y = top + offset;
            if y + h < area.y || y > area.y + area.h {
                continue;
            }
            panel(x, y, h, title);
            let head = Rect::new(x, y, w, 38.);
            let closed = self.settings.bindings.closed[i];
            if click && head.contains(mouse) {
                self.settings.bindings.closed[i] = !closed;
            }
            if closed {
                ui::Icon::Slower
            } else {
                ui::Icon::Faster
            }
            .draw(c, vec2(x + w - 22., y + 21.), 16, WHITE);
            for (idx, label, keys, dy) in rows {
                let y = y + dy;
                let start = x + w * 0.4;
                c.outlined(
                    &fit(c, label, w * 0.4 - 22., 16),
                    x + 16.,
                    y + 19.,
                    16,
                    WHITE,
                );
                if appearance::small_button(c, Rect::new(start - 18., y + 3., 24., 24.), "+", mouse)
                    && click
                {
                    edit = Some((idx, None));
                }
                for j in 0..keys.len().max(1) {
                    let key = keys.get(j);
                    let b = Rect::new(
                        start + 9.,
                        y + 3. + 28. * j as f32,
                        x + w - start - 24.,
                        24.,
                    );
                    let hot = b.contains(mouse);
                    c.rounded(b, 5., WHITE.with_alpha(if hot { 0.65 } else { 0.4 }));
                    if let Some(name) = key {
                        let label = fit(c, name, b.w - 36., 16);
                        c.outlined(
                            &label,
                            b.x + (b.w - 24. - c.width(&label, 16)) / 2.,
                            b.y + 18.,
                            16,
                            WHITE,
                        );
                        c.outlined("\u{f2ed}", b.x + b.w - 20., b.y + 17., 14, WHITE);
                    }
                    if hot && click {
                        if let Some(name) = key
                            && mouse.x > b.x + b.w - 24.
                        {
                            self.keys.bindings.remove_assignment(name, &ITEMS[idx].0);
                        } else {
                            edit = Some((idx, key.cloned()));
                        }
                    }
                }
            }
        }
        c.menu_clip(None);
        if let Some((idx, previous)) = edit {
            self.edit_binding(Some(idx), previous);
        }
    }
}
