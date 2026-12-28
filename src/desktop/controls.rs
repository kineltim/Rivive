//! Rebind gameplay controls without typing a console command.
use super::*;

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
    (Action::Chat, "Chat", "Чат"),
    (Action::TeamChat, "Team chat", "Командный чат"),
    (Action::CONVERSE, "Converse", "Личный чат"),
    (Action::CHAT_COMMAND, "Chat command", "Чат-команда"),
    (Action::ShowChat, "Show chat", "Показывать чат"),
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
    (Action::Yes, "Vote yes", "За"),
    (Action::No, "Vote no", "Против"),
    (Action::Entities, "Game tiles", "Игровые тайлы"),
    (Action::Dummy, "Connect dummy", "Подключить Dummy"),
    (Action::Swap, "Swap players", "Переключение дамми"),
    (Action::Copy, "Copy moves", "Повт. движений"),
    (Action::Hammer, "Dummy hammer", "Полёт с дамми"),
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
fn chat_capture_rebinds_prefills_and_reset_restores_ddnet_commands() -> Result<()> {
    let mut app = App::new(vec2(1280., 800.), Config::default(), None, true);
    app.keys.focused = true;
    app.open_settings();
    let press = |app: &mut App, key| {
        app.keys.press(key, false, None);
        app.keys.release_key(key);
        app.controls_input();
    };
    app.command(r#"bind j "+show_chat; chat all /c ""#)?;
    app.command(r#"bind slash "chat all /""#)?;
    for (action, old, key, new, text) in [
        (Action::CONVERSE, "j", KeyCode::KeyR, "r", "/c "),
        (Action::CHAT_COMMAND, "slash", KeyCode::KeyL, "l", "/"),
    ] {
        let index = ITEMS.iter().position(|v| v.0 == action).unwrap();
        assert!(app.keys.bindings.assigned(&action).iter().any(|k| k == old));
        app.edit_binding(index, Some(old.into()));
        press(&mut app, key);
        assert!(app.keys.binding.is_none());
        assert_eq!(app.keys.bindings.describe(old)?, format!("{old}  →  —"));
        assert_eq!(
            app.keys.bindings.describe(new)?,
            format!("{new}  →  +show_chat; chat all {text}")
        );
        let saved = app.keys.bindings.save();
        app.command("binds_reset")?;
        app.keys.bindings.load(&saved);
        assert_eq!(
            app.keys.bindings.get(binds::Button::Key(key), 0),
            &[Action::ShowChat, Action::ChatDraft(text.into(), false)]
        );
    }
    app.confirm_switch(confirmation::Request::ResetControls);
    app.keys.press(KeyCode::Enter, false, None);
    assert!(!app.confirm_input());
    assert_eq!(app.keys.bindings.assigned(&Action::CONVERSE), ["i"]);
    assert_eq!(app.keys.bindings.assigned(&Action::CHAT_COMMAND), ["slash"]);
    assert_eq!(app.keys.bindings.assigned(&Action::ShowChat), ["u"]);
    assert!(app.keys.bindings.assigned(&Action::Statboard).is_empty());
    Ok(())
}

#[test]
fn capture_replaces_on_release_and_preserves_other_commands() -> Result<()> {
    let mut app = App::new(vec2(1280., 800.), Config::default(), None, true);
    app.keys.focused = true;
    app.keys.game_menu = true;
    app.open_settings();
    let left = ITEMS.iter().position(|v| v.0 == Action::Left).unwrap();
    let press = |app: &mut App, key| {
        app.keys.press(key, false, None);
        app.keys.release_key(key);
        app.controls_input();
    };
    app.keys.bindings.bind("a", "+left; +jump")?;
    app.keys.bindings.bind("r", "+right")?;
    app.edit_binding(left, Some("a".into()));
    app.keys.press(KeyCode::KeyR, false, None);
    app.controls_input();
    assert!(app.keys.binding.is_some());
    press(&mut app, KeyCode::Escape);
    assert_eq!(app.keys.bindings.describe("r")?, "r  →  +right");
    assert!(
        app.keys
            .bindings
            .assigned(&Action::Left)
            .contains(&"a".into())
    );
    app.edit_binding(left, Some("a".into()));
    press(&mut app, KeyCode::KeyR);
    assert!(app.keys.binding.is_none() && app.keys.game_menu && app.start_settings);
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
    app.edit_binding(left, None);
    app.keys.press(KeyCode::ControlLeft, false, None);
    press(&mut app, KeyCode::KeyL);
    assert!(app.keys.bindings.assigned(&Action::Left).len() >= 2);
    assert_eq!(app.keys.bindings.describe("ctrl+l")?, "ctrl+l  →  +left");
    app.edit_binding(left, None);
    app.disconnect();
    assert!(app.keys.binding.is_none());
    Ok(())
}
#[derive(Default)]
pub(super) struct KeyReader {
    pub row: usize,
    pub previous: Option<String>,
    pub message: String,
}
impl App {
    pub(super) fn edit_binding(&mut self, row: usize, previous: Option<String>) {
        self.controls.release();
        self.keys.reset();
        self.keys.binding = Some(KeyReader {
            row,
            previous,
            message: String::new(),
        });
    }
    pub(super) fn controls_input(&mut self) {
        let k = &mut self.keys;
        if !k.focused || k.pressed(KeyCode::Escape) {
            k.binding = None;
            k.reset();
            return;
        }
        let Some((b, mask)) = k.captured else {
            k.finish();
            return;
        };
        let Some(mut reader) = k.binding.take() else {
            return;
        };
        let action = &ITEMS[reader.row].0;
        match binds::Bindings::key_name(b, mask) {
            Err(_) => {
                reader.message =
                    language(self.locale)("Reserved key", "Зарезервированная клавиша").into();
                k.binding = Some(reader);
            }
            Ok(name) => {
                // Re-selecting a key must not erase the other commands on it.
                let already_bound = binds::assignment(k.bindings.get(b, mask), action).is_some();
                if !already_bound && let Err(e) = k.bindings.bind(&name, &action.binding_command())
                {
                    reader.message = e.to_string();
                    k.binding = Some(reader);
                } else if let Some(old) = reader.previous
                    && old != name
                {
                    k.bindings.remove_assignment(&old, action);
                }
            }
        }
        k.reset();
    }
}
