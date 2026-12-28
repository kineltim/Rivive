//! Rebind gameplay controls without typing a console command.
use super::{
    ui::{MUTED, center, fit},
    *,
};

pub(super) const ITEMS: &[(Action, &str, &str)] = &[
    (Action::Left, "Move left", "Влево"),
    (Action::Right, "Move right", "Вправо"),
    (Action::Jump, "Jump", "Прыжок"),
    (Action::Hook, "Hook", "Крюк"),
    (Action::Fire, "Fire", "Выстрел"),
    (Action::Preview, "Hook collision", "Траектория крюка"),
    (Action::Previous, "Previous weapon", "Предыдущее оружие"),
    (Action::Next, "Next weapon", "Следующее оружие"),
    (Action::Weapon(1), "Hammer", "Молоток"),
    (Action::Weapon(2), "Gun", "Пистолет"),
    (Action::Weapon(3), "Shotgun", "Дробовик"),
    (Action::Weapon(4), "Grenade", "Гранатомёт"),
    (Action::Weapon(5), "Laser", "Лазер"),
    (Action::Kill, "Respawn", "Возродиться"),
    (Action::Ready, "Ready (0.7)", "Готовность (0.7)"),
    (Action::Emote, "Emoticon", "Эмоции"),
    (Action::Chat, "Chat", "Общий чат"),
    (Action::ShowChat, "Show chat", "Показать чат"),
    (Action::TeamChat, "Team chat", "Командный чат"),
    (Action::Scoreboard, "Scoreboard", "Таблица игроков"),
    (Action::ScoreCursor, "Scoreboard cursor", "Курсор таблицы"),
    (Action::Statboard, "Statistics", "Статистика"),
    (Action::Spectate, "Spectate", "Наблюдение"),
    (Action::SpecMenu, "Spectator selector", "Выбор игрока"),
    (Action::SpecNext, "Next player", "Следующий игрок"),
    (Action::SpecPrevious, "Previous player", "Предыдущий игрок"),
    (Action::SpecClosest, "Closest player", "Ближайший игрок"),
    (Action::SpecAuto, "Auto multi-view", "Автовыбор группы"),
    (Action::SpecLock, "Lock camera", "Закрепить камеру"),
    (Action::GhostMenu, "Race ghosts", "Призраки заездов"),
    (Action::Voting, "Voting menu", "Голосования"),
    (Action::Yes, "Vote yes", "Голос за"),
    (Action::No, "Vote no", "Голос против"),
    (Action::Entities, "Game tiles", "Игровые тайлы"),
    (Action::Dummy, "Connect dummy", "Подключить Dummy"),
    (Action::Swap, "Swap players", "Сменить игрока"),
    (Action::Copy, "Copy moves", "Повтор движений"),
    (Action::Hammer, "Dummy hammer", "Молоток Dummy"),
    (
        Action::Teleport,
        "Practice: teleport to cursor",
        "Тренировка · к прицелу",
    ),
    (
        Action::TeleportPartner,
        "Practice: teleport partner",
        "Тренировка · напарник к прицелу",
    ),
    (Action::ZoomIn, "Zoom in", "Приблизить"),
    (Action::ZoomOut, "Zoom out", "Отдалить"),
    (Action::ZoomReset, "Reset zoom", "Сброс масштаба"),
    (Action::Screenshot, "Screenshot", "Снимок экрана"),
    (Action::SaveReplay, "Save replay", "Сохранить повтор"),
    (Action::Mute, "Mute", "Выключить звук"),
    (Action::Louder, "Louder", "Громче"),
    (Action::Quieter, "Quieter", "Тише"),
    (Action::SoundPanel, "Audio settings", "Настройки звука"),
    (
        Action::SensDown,
        "Lower sensitivity",
        "Уменьшить чувствительность",
    ),
    (
        Action::SensUp,
        "Raise sensitivity",
        "Увеличить чувствительность",
    ),
];

#[test]
fn capture_replaces_only_the_selected_assignment_and_confirms_conflicts() -> Result<()> {
    let mut app = App::new(vec2(1280., 800.), Config::default(), None, true);
    app.keys.focused = true;
    app.keys.game_menu = true;
    app.open_settings();
    let left = ITEMS.iter().position(|v| v.0 == Action::Left).unwrap();
    let press = |app: &mut App, key| {
        app.keys.press(key, false, None);
        app.controls_input();
        app.keys.release_key(key);
    };
    app.keys.bindings.bind("a", "+left; +jump")?;
    app.keys.bindings.bind("r", "+right")?;
    app.edit_binding(Some(left), Some("a".into()));
    press(&mut app, KeyCode::KeyR);
    assert!(app.keys.bind_open);
    press(&mut app, KeyCode::Escape);
    assert!(
        app.keys
            .bindings
            .assigned(&Action::Left)
            .contains(&"a".into())
    );
    app.edit_binding(Some(left), Some("a".into()));
    press(&mut app, KeyCode::KeyR);
    press(&mut app, KeyCode::Enter);
    assert!(!app.keys.bind_open && app.keys.game_menu && app.start_settings);
    assert!(
        app.keys
            .bindings
            .assigned(&Action::Left)
            .contains(&"r".into())
    );
    assert!(
        !app.keys
            .bindings
            .assigned(&Action::Left)
            .contains(&"a".into())
    );
    assert!(
        app.keys
            .bindings
            .assigned(&Action::Jump)
            .contains(&"a".into())
    );
    app.edit_binding(Some(left), None);
    app.keys.press(KeyCode::ControlLeft, false, None);
    press(&mut app, KeyCode::KeyL);
    assert!(app.keys.bindings.assigned(&Action::Left).len() >= 2);
    app.clear_binding(left);
    press(&mut app, KeyCode::Enter);
    assert!(app.keys.bindings.assigned(&Action::Left).is_empty());
    app.edit_binding(None, None);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.keys
            .bindings
            .assigned(&Action::Left)
            .contains(&"a".into())
    );
    Ok(())
}
const OK: Rect = Rect::new(300., 395., 202., 46.);
const CANCEL: Rect = Rect::new(522., 395., 202., 46.);
#[derive(Default)]
enum Prompt {
    #[default]
    None,
    Key,
    Replace(String, String),
    Clear,
    Defaults,
}
#[derive(Default)]
pub(super) struct Panel {
    previous: Option<String>,
    row: usize,
    prompt: Prompt,
    message: String,
}
impl App {
    pub(super) fn edit_binding(&mut self, index: Option<usize>, previous: Option<String>) {
        self.controls.release();
        self.keys.bind_open = true;
        self.keys.reset();
        self.control_panel = Panel::default();
        self.control_panel.previous = previous;
        self.control_panel.row = index.unwrap_or(0);
        self.control_panel.prompt = if index.is_some() {
            Prompt::Key
        } else {
            Prompt::Defaults
        };
    }
    pub(super) fn clear_binding(&mut self, index: usize) {
        self.edit_binding(Some(index), None);
        self.control_panel.prompt = Prompt::Clear;
    }
    pub(super) fn controls_input(&mut self) {
        let k = &mut self.keys;
        let p = &mut self.control_panel;
        let mouse = (k.cursor - k.size * 0.5) / (k.size / vec2(1024., 720.)).min_element()
            + vec2(512., 360.);
        let clicked = k.clicked();
        let click = |r: Rect| clicked && r.contains(mouse);
        let esc = k.pressed(KeyCode::Escape);
        let action = &ITEMS[p.row].0;
        let tr = language(self.locale);
        let mut done = esc || !k.focused;
        if !done && matches!(p.prompt, Prompt::Key) {
            if let Some((b, mask)) = k.captured {
                let chosen = binds::Bindings::key_name(b, mask);
                let old = k.bindings.get(b, mask);
                match chosen {
                    Err(_) => p.message = tr("Reserved key", "Зарезервированная клавиша").into(),
                    Ok(_) if old.contains(action) => done = true,
                    Ok(name) if old.is_empty() => {
                        if let Err(e) = k.bindings.bind(&name, &action.command()) {
                            p.message = e.to_string();
                        } else {
                            if let Some(key) = p.previous.take() {
                                k.bindings.remove_assignment(&key, action);
                            }
                            done = true;
                        }
                    }
                    Ok(name) => {
                        p.message.clear();
                        p.prompt = Prompt::Replace(
                            name,
                            old.iter()
                                .map(Action::command)
                                .collect::<Vec<_>>()
                                .join("; "),
                        );
                    }
                }
            }
        } else if !done && (k.enter() || click(OK)) {
            match &p.prompt {
                Prompt::Replace(name, _) => {
                    if let Err(e) = k.bindings.bind(name, &action.command()) {
                        p.message = e.to_string();
                    } else if let Some(key) = p.previous.take() {
                        k.bindings.remove_assignment(&key, action);
                    }
                }
                Prompt::Clear => k.bindings.remove_action(action),
                Prompt::Defaults => k.bindings = binds::Bindings::default(),
                _ => {}
            }
            done = true;
        } else if click(CANCEL) {
            done = true;
        }
        if done {
            k.bind_open = false;
            *p = Panel::default();
            k.reset();
        } else {
            k.finish();
        }
    }
    pub fn draw_controls(&self, c: &Canvas) {
        c.screen_layout();
        c.clear_background(BLACK.with_alpha(0.40));
        let mouse = c.menu_layout(self.keys.cursor);
        let tr = language(self.locale);
        let p = &self.control_panel;
        let button = |r: Rect, label: &str| {
            c.rounded(
                r,
                5.,
                if r.contains(mouse) {
                    WHITE.with_alpha(0.23)
                } else {
                    WHITE.with_alpha(0.08)
                },
            );
            center(c, label, r.x + r.w * 0.5, r.y + r.h * 0.5 + 6., 17, WHITE);
        };

        {
            c.rounded(
                Rect::new(182., 241., 660., 230.),
                14.,
                BLACK.with_alpha(0.85),
            );
            let (_, en, ru) = ITEMS[p.row];
            let title = match p.prompt {
                Prompt::Key => tr("Press a key or button", "Нажмите клавишу или кнопку мыши"),
                Prompt::Replace(..) => tr("Replace this binding?", "Заменить привязку?"),
                Prompt::Defaults => tr("Restore all default bindings?", "Сбросить все привязки?"),
                _ => tr("Clear keys for this action?", "Очистить клавиши действия?"),
            };
            center(c, title, 512., 293., 24, WHITE);
            let desc = match &p.prompt {
                Prompt::Replace(key, old) => format!(
                    "{}    {}   →   {}",
                    key.to_ascii_uppercase(),
                    old,
                    tr(en, ru)
                ),
                Prompt::Defaults => tr(
                    "Your custom shortcuts will be removed",
                    "Пользовательские привязки будут удалены",
                )
                .into(),
                _ => tr(en, ru).into(),
            };
            center(c, &fit(c, &desc, 610., 19), 512., 348., 19, WHITE);
            if matches!(p.prompt, Prompt::Key) {
                center(
                    c,
                    if p.message.is_empty() {
                        tr("Esc  Cancel", "Esc  Отмена")
                    } else {
                        &p.message
                    },
                    512.,
                    420.,
                    18,
                    MUTED,
                );
            } else {
                button(OK, tr("Confirm   Enter", "Принять   Enter"));
                button(CANCEL, tr("Cancel   Esc", "Отмена   Esc"));
            }
        }
    }
}
