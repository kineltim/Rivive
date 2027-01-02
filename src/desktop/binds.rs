//! Gameplay bindings use physical keys. Text editing and menus keep their own shortcuts.
use super::settings_bind::Setting as ConfigSetting;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    fs,
    io::Read,
};
use winit::{event::MouseButton, keyboard::KeyCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    Key(KeyCode),
    Pad(u8),
    Mouse(MouseButton),
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
}
use Button::{Key, Mouse, WheelDown, WheelUp};
use KeyCode::*;

const KEYS: &[(&str, Button)] = &[
    ("a", Key(KeyA)),
    ("b", Key(KeyB)),
    ("c", Key(KeyC)),
    ("d", Key(KeyD)),
    ("e", Key(KeyE)),
    ("f", Key(KeyF)),
    ("g", Key(KeyG)),
    ("h", Key(KeyH)),
    ("i", Key(KeyI)),
    ("j", Key(KeyJ)),
    ("k", Key(KeyK)),
    ("l", Key(KeyL)),
    ("m", Key(KeyM)),
    ("n", Key(KeyN)),
    ("o", Key(KeyO)),
    ("p", Key(KeyP)),
    ("q", Key(KeyQ)),
    ("r", Key(KeyR)),
    ("s", Key(KeyS)),
    ("t", Key(KeyT)),
    ("u", Key(KeyU)),
    ("v", Key(KeyV)),
    ("w", Key(KeyW)),
    ("x", Key(KeyX)),
    ("y", Key(KeyY)),
    ("z", Key(KeyZ)),
    ("0", Key(Digit0)),
    ("1", Key(Digit1)),
    ("2", Key(Digit2)),
    ("3", Key(Digit3)),
    ("4", Key(Digit4)),
    ("5", Key(Digit5)),
    ("6", Key(Digit6)),
    ("7", Key(Digit7)),
    ("8", Key(Digit8)),
    ("9", Key(Digit9)),
    ("return", Key(Enter)),
    ("backspace", Key(Backspace)),
    ("tab", Key(Tab)),
    ("space", Key(Space)),
    ("f2", Key(F2)),
    ("f3", Key(F3)),
    ("f4", Key(F4)),
    ("f5", Key(F5)),
    ("f6", Key(F6)),
    ("f7", Key(F7)),
    ("f8", Key(F8)),
    ("f9", Key(F9)),
    ("f10", Key(F10)),
    ("f11", Key(F11)),
    ("f12", Key(F12)),
    ("f13", Key(F13)),
    ("f14", Key(F14)),
    ("f15", Key(F15)),
    ("f16", Key(F16)),
    ("f17", Key(F17)),
    ("f18", Key(F18)),
    ("f19", Key(F19)),
    ("f20", Key(F20)),
    ("f21", Key(F21)),
    ("f22", Key(F22)),
    ("f23", Key(F23)),
    ("f24", Key(F24)),
    ("printscreen", Key(PrintScreen)),
    ("scrolllock", Key(ScrollLock)),
    ("numlockclear", Key(NumLock)),
    ("application", Key(ContextMenu)),
    ("left", Key(ArrowLeft)),
    ("right", Key(ArrowRight)),
    ("up", Key(ArrowUp)),
    ("down", Key(ArrowDown)),
    ("kp_enter", Key(NumpadEnter)),
    ("minus", Key(Minus)),
    ("equals", Key(Equal)),
    ("leftbracket", Key(BracketLeft)),
    ("rightbracket", Key(BracketRight)),
    ("slash", Key(Slash)),
    ("backslash", Key(Backslash)),
    ("nonusbackslash", Key(IntlBackslash)),
    ("comma", Key(Comma)),
    ("period", Key(Period)),
    ("semicolon", Key(Semicolon)),
    ("apostrophe", Key(Quote)),
    ("grave", Key(Backquote)),
    ("capslock", Key(CapsLock)),
    ("lshift", Key(ShiftLeft)),
    ("rshift", Key(ShiftRight)),
    ("lctrl", Key(ControlLeft)),
    ("rctrl", Key(ControlRight)),
    ("lgui", Key(SuperLeft)),
    ("rgui", Key(SuperRight)),
    ("home", Key(Home)),
    ("end", Key(End)),
    ("pageup", Key(PageUp)),
    ("pagedown", Key(PageDown)),
    ("delete", Key(Delete)),
    ("insert", Key(Insert)),
    ("kp_0", Key(Numpad0)),
    ("pause", Key(Pause)),
    ("kp_1", Key(Numpad1)),
    ("kp_2", Key(Numpad2)),
    ("kp_3", Key(Numpad3)),
    ("kp_4", Key(Numpad4)),
    ("kp_5", Key(Numpad5)),
    ("kp_6", Key(Numpad6)),
    ("kp_7", Key(Numpad7)),
    ("kp_8", Key(Numpad8)),
    ("kp_9", Key(Numpad9)),
    ("kp_plus", Key(NumpadAdd)),
    ("kp_minus", Key(NumpadSubtract)),
    ("kp_multiply", Key(NumpadMultiply)),
    ("kp_divide", Key(NumpadDivide)),
    ("kp_period", Key(NumpadDecimal)),
    ("kp_comma", Key(NumpadComma)),
    ("kp_equals", Key(NumpadEqual)),
    ("lalt", Key(AltLeft)),
    ("ralt", Key(AltRight)),
    ("mouse1", Mouse(MouseButton::Left)),
    ("mouse2", Mouse(MouseButton::Right)),
    ("mouse3", Mouse(MouseButton::Middle)),
    ("mouse4", Mouse(MouseButton::Back)),
    ("mouse5", Mouse(MouseButton::Forward)),
    // X11 reserves button numbers 4 through 7 for the two scroll axes.
    ("mouse6", Mouse(MouseButton::Other(10))),
    ("mouse7", Mouse(MouseButton::Other(11))),
    ("mouse8", Mouse(MouseButton::Other(12))),
    ("mouse9", Mouse(MouseButton::Other(13))),
    ("mousewheelup", WheelUp),
    ("mousewheeldown", WheelDown),
    ("mousewheelleft", Button::WheelLeft),
    ("mousewheelright", Button::WheelRight),
    ("joystick0", Button::Pad(0)),
    ("joystick1", Button::Pad(1)),
    ("joystick2", Button::Pad(2)),
    ("joystick3", Button::Pad(3)),
    ("joystick4", Button::Pad(4)),
    ("joystick5", Button::Pad(5)),
    ("joystick6", Button::Pad(6)),
    ("joystick7", Button::Pad(7)),
    ("joystick8", Button::Pad(8)),
    ("joystick9", Button::Pad(9)),
    ("joystick10", Button::Pad(10)),
    ("joystick11", Button::Pad(11)),
    ("joystick12", Button::Pad(12)),
    ("joystick13", Button::Pad(13)),
    ("joystick14", Button::Pad(14)),
    ("joystick15", Button::Pad(15)),
    ("joystick16", Button::Pad(16)),
    ("joystick17", Button::Pad(17)),
    ("joystick18", Button::Pad(18)),
    ("joystick19", Button::Pad(19)),
    ("joystick20", Button::Pad(20)),
    ("joystick21", Button::Pad(21)),
    ("joystick22", Button::Pad(22)),
    ("joystick23", Button::Pad(23)),
    ("joy_hat0_up", Button::Pad(24)),
    ("joy_hat0_down", Button::Pad(25)),
    ("joy_hat0_left", Button::Pad(26)),
    ("joy_hat0_right", Button::Pad(27)),
    ("joy_hat1_up", Button::Pad(28)),
    ("joy_hat1_down", Button::Pad(29)),
    ("joy_hat1_left", Button::Pad(30)),
    ("joy_hat1_right", Button::Pad(31)),
    ("joy_axis0_left", Button::Pad(32)),
    ("joy_axis0_right", Button::Pad(33)),
    ("joy_axis1_left", Button::Pad(34)),
    ("joy_axis1_right", Button::Pad(35)),
    ("joy_axis2_left", Button::Pad(36)),
    ("joy_axis2_right", Button::Pad(37)),
    ("joy_axis3_left", Button::Pad(38)),
    ("joy_axis3_right", Button::Pad(39)),
    ("joy_axis4_left", Button::Pad(40)),
    ("joy_axis4_right", Button::Pad(41)),
    ("joy_axis5_left", Button::Pad(42)),
    ("joy_axis5_right", Button::Pad(43)),
    ("joy_axis6_left", Button::Pad(44)),
    ("joy_axis6_right", Button::Pad(45)),
    ("joy_axis7_left", Button::Pad(46)),
    ("joy_axis7_right", Button::Pad(47)),
    ("joy_axis8_left", Button::Pad(48)),
    ("joy_axis8_right", Button::Pad(49)),
    ("joy_axis9_left", Button::Pad(50)),
    ("joy_axis9_right", Button::Pad(51)),
    ("joy_axis10_left", Button::Pad(52)),
    ("joy_axis10_right", Button::Pad(53)),
    ("joy_axis11_left", Button::Pad(54)),
    ("joy_axis11_right", Button::Pad(55)),
];

pub(super) fn translated_key(s: &str) -> Option<KeyCode> {
    let name = match s {
        "-" => "minus",
        "=" => "equals",
        "[" => "leftbracket",
        "]" => "rightbracket",
        "/" => "slash",
        "\\" => "backslash",
        "," => "comma",
        "." => "period",
        ";" => "semicolon",
        "'" => "apostrophe",
        "`" => "grave",
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => s,
        _ => return None,
    };
    match button(name).ok()? {
        Key(code) => Some(code),
        _ => None,
    }
}

fn button(name: &str) -> Result<Button> {
    KEYS.iter()
        .find(|(k, _)| name.eq_ignore_ascii_case(k))
        .map(|(_, b)| *b)
        .ok_or_else(|| anyhow::anyhow!("Unknown or reserved key '{name}'"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Left,
    Right,
    Jump,
    Fire,
    Hook,
    Preview,
    Emote,
    Statboard,
    Scoreboard,
    ScoreCursor,
    Weapon(i32),
    Previous,
    Next,
    Chat,
    TeamChat,
    Kill,
    Ready,
    Yes,
    No,
    Spectate,
    SpecMenu,
    SpecNext,
    SpecPrevious,
    SpecClosest,
    SpecAuto,
    SpecPlayer(i32),
    SpecGroup(i32),
    SpecLock,
    Dummy,
    DummyConnect,
    DummyDisconnect,
    DummyReset,
    Teleport,
    TeleportPartner,
    Swap,
    Copy,
    Hammer,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ZoomValue(String, String),
    Mute,
    Louder,
    Quieter,
    SoundPanel,
    Voting,
    GhostMenu,
    Entities,
    Screenshot,
    SaveReplay,
    SensUp,
    SensDown,
    Setting(ConfigSetting),
    Say(String, bool),
    ChatDraft(Cow<'static, str>, bool),
    ShowChat,
    Echo(String),
    // The local profile stores a source key only, never the login argument.
    DdnetLogin(Chord),
    Unavailable(String),
    ClearChat,
    RemoteConsole,
    Icon(i32),
    SwitchTeam(i32),
}
use Action::*;

const ACTIONS: &[(Action, &str, &[Button])] = &[
    (Left, "+left", &[Key(KeyA), Key(ArrowLeft)]),
    (Right, "+right", &[Key(KeyD), Key(ArrowRight)]),
    (Jump, "+jump", &[Key(Space), Key(KeyW), Key(ArrowUp)]),
    (Hook, "+hook", &[Mouse(MouseButton::Right)]),
    (Fire, "+fire", &[Mouse(MouseButton::Left)]),
    (Preview, "+showhookcoll", &[Key(KeyS)]),
    (Emote, "+emote", &[Key(ShiftLeft), Key(KeyE)]),
    (Statboard, "+statboard", &[]),
    (Scoreboard, "+scoreboard", &[Key(Tab)]),
    (
        ScoreCursor,
        "toggle_scoreboard_cursor",
        &[Key(AltLeft), Mouse(MouseButton::Middle)],
    ),
    (Weapon(1), "+weapon1", &[Key(Digit1)]),
    (Weapon(2), "+weapon2", &[Key(Digit2)]),
    (Weapon(3), "+weapon3", &[Key(Digit3)]),
    (Weapon(4), "+weapon4", &[Key(Digit4)]),
    (Weapon(5), "+weapon5", &[Key(Digit5)]),
    (Previous, "+prevweapon", &[WheelUp]),
    (Next, "+nextweapon", &[WheelDown]),
    (Chat, "chat all", &[Key(KeyT), Key(Enter)]),
    (TeamChat, "chat team", &[Key(KeyY)]),
    (ShowChat, "+show_chat", &[Key(KeyU)]),
    (ClearChat, "clear_chat", &[]),
    (RemoteConsole, "toggle_remote_console", &[Key(F2)]),
    (Kill, "kill", &[Key(KeyK)]),
    (Ready, "ready_change", &[]),
    (Yes, "vote yes", &[Key(F3)]),
    (No, "vote no", &[Key(F4)]),
    (Spectate, "spectate", &[Key(F6)]),
    (
        SpecMenu,
        "+spectate",
        &[Key(ShiftRight), Mouse(MouseButton::Middle)],
    ),
    (SpecNext, "spectate_next", &[Key(ArrowRight), Key(Equal)]),
    (
        SpecPrevious,
        "spectate_previous",
        &[Key(ArrowLeft), Key(Minus)],
    ),
    (SpecClosest, "spectate_closest", &[]),
    (SpecAuto, "spectate_multiview auto", &[]),
    (SpecLock, "spec_lock", &[Key(KeyF)]),
    (Dummy, "dummy_toggle", &[Key(F7)]),
    (DummyConnect, "dummy_connect", &[]),
    (DummyDisconnect, "dummy_disconnect", &[]),
    (DummyReset, "dummy_reset", &[]),
    (Teleport, "tp_to_cursor", &[]),
    (TeleportPartner, "tp_dummy_to_cursor", &[]),
    (Swap, "toggle cl_dummy 0 1", &[Key(KeyX)]),
    (Action::Copy, "toggle cl_dummy_copy_moves 0 1", &[Key(KeyC)]),
    (Hammer, "toggle cl_dummy_hammer 0 1", &[Key(KeyH)]),
    (ZoomIn, "zoom+", &[Key(NumpadAdd)]),
    (ZoomOut, "zoom-", &[Key(NumpadSubtract)]),
    (ZoomReset, "zoom", &[Key(Digit0), Key(NumpadMultiply)]),
    (Mute, "mute", &[Key(KeyM)]),
    (Louder, "volume+", &[Key(Period)]),
    (Quieter, "volume-", &[Key(Comma)]),
    (GhostMenu, "ghost_menu", &[Key(KeyG)]),
    (Voting, "vote_menu", &[Key(KeyV)]),
    (SoundPanel, "sound_settings", &[Key(F9)]),
    (Entities, "toggle cl_overlay_entities 0 100", &[Key(F5)]),
    (Screenshot, "screenshot", &[Key(PrintScreen)]),
    (SaveReplay, "save_replay", &[Key(F12)]),
    (SensUp, "sens+", &[Key(BracketRight)]),
    (SensDown, "sens-", &[Key(BracketLeft)]),
];

pub(super) fn parse_team(arg: &str) -> Result<i32> {
    Ok(match arg.trim() {
        "red" | "0" => 0,
        "blue" | "1" => 1,
        "spec" | "spectators" | "-1" => -1,
        _ => bail!("team <red|blue|spec|0|1|-1>"),
    })
}

impl Action {
    pub(super) const CONVERSE: Self = ChatDraft(Cow::Borrowed("/c "), false);
    pub(super) const CHAT_COMMAND: Self = ChatDraft(Cow::Borrowed("/"), false);

    pub(super) fn parse(command: &str) -> Result<Self> {
        let raw = unquote_binding(command);
        let cmd = raw.trim_end();
        if let Some((action, _, _)) = ACTIONS
            .iter()
            .find(|(_, name, _)| cmd.eq_ignore_ascii_case(name))
        {
            return Ok(action.clone());
        }
        if let Some(setting) = ConfigSetting::parse(cmd)? {
            return Ok(Setting(setting));
        }
        for (prefix, team) in [("chat all ", false), ("chat team ", true)] {
            if let Some(arg) = raw.strip_prefix(prefix) {
                // DDNet's unquoted `chat all /c ` includes a final space.
                let text = if arg.trim_start().starts_with('"') {
                    decode_argument(arg)
                } else {
                    arg.trim_start().to_owned()
                };
                return Ok(ChatDraft(valid_chat_text(text)?.into(), team));
            }
        }
        for prefix in ["say ", "say_team ", "echo "] {
            if let Some(arg) = cmd.strip_prefix(prefix) {
                let message = chat_text(arg)?;
                return Ok(match prefix {
                    "echo " => Echo(message),
                    _ => Say(message, prefix == "say_team "),
                });
            }
        }
        if let Some(id) = cmd.strip_prefix("emote ") {
            let id = id.trim().parse()?;
            ensure!((0..16).contains(&id), "emote 0..15");
            return Ok(Icon(id));
        }
        if let Some((kind, value)) = cmd.split_once(' ')
            && matches!(kind, "zoom" | "zoom+" | "zoom-")
        {
            super::camera::target(1., &Default::default(), kind, value.trim())?;
            return Ok(ZoomValue(kind.into(), value.trim().into()));
        }
        if let Some((kind, arg)) = cmd.split_once(' ')
            && matches!(kind, "spectate" | "spectate_multiview")
        {
            if kind == "spectate" {
                return Ok(SpecPlayer(super::spectator::parse_target(arg)?));
            }
            let id = arg.trim().parse()?;
            ensure!((-1..128).contains(&id), "invalid spectator id");
            return Ok(SpecGroup(id));
        }
        if let Some(id) = cmd.strip_prefix("team ") {
            return Ok(SwitchTeam(parse_team(id)?));
        }
        bail!("Unknown action '{cmd}'")
    }
    fn opens_chat(&self) -> bool {
        matches!(self, Chat | TeamChat | ChatDraft(..))
    }

    pub(super) fn binding_command(&self) -> String {
        if self.opens_chat() {
            format!("+show_chat; {}", self.command())
        } else {
            self.command()
        }
    }

    pub fn command(&self) -> String {
        if let Setting(setting) = self {
            return setting.command();
        }
        match self {
            Say(message, team) => {
                return format!(
                    "{} {}",
                    if *team { "say_team" } else { "say" },
                    quote(message)
                );
            }
            ZoomValue(cmd, value) => return format!("{cmd} {value}"),
            SpecPlayer(id) => return super::spectator::target_command(*id),
            SpecGroup(id) => return format!("spectate_multiview {id}"),
            Echo(text) => return format!("echo {}", quote(text)),
            DdnetLogin(key) => return format!("DDNet /login {}", key.name()),
            Unavailable(cmd) => return format!("[!] {cmd}"),
            Icon(id) => return format!("emote {id}"),
            SwitchTeam(id) => return format!("team {id}"),
            ChatDraft(message, false) if self == &Self::CONVERSE || self == &Self::CHAT_COMMAND => {
                return format!("chat all {message}");
            }
            ChatDraft(message, team) => {
                return format!(
                    "chat {} {}",
                    if *team { "team" } else { "all" },
                    quote(message)
                );
            }
            _ => {}
        }
        ACTIONS.iter().find(|(a, _, _)| a == self).unwrap().1.into()
    }
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}
pub(super) fn decode_argument(arg: &str) -> String {
    let inner = unquote(arg);
    let mut chars = inner.chars().peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '\\' && inner.len() != arg.trim().len() && matches!(chars.peek(), Some('\\' | '"'))
        {
            out.push(chars.next().unwrap());
        } else {
            out.push(c)
        }
    }
    out
}
pub fn chat_text(arg: &str) -> Result<String> {
    valid_chat_text(decode_argument(arg))
}
fn valid_chat_text(out: String) -> Result<String> {
    ensure!(
        !out.is_empty() && out.len() <= 255 && !out.chars().any(char::is_control),
        "Invalid chat message"
    );
    Ok(out)
}

pub fn unquote(value: &str) -> &str {
    unquote_binding(value.trim())
}

fn unquote_binding(value: &str) -> &str {
    let v = value.trim();
    v.strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or_else(|| value.trim_start())
}

pub fn actions() -> impl Iterator<Item = &'static str> {
    ACTIONS
        .iter()
        .map(|(_, name, _)| *name)
        .chain([
            "say", "say_team", "echo", "emote", "team", "toggle", "+toggle",
        ])
        .chain(super::settings_bind::names())
}

const MODIFIERS: [&str; 4] = ["shift", "ctrl", "alt", "gui"];
pub fn modifier(b: Button) -> u8 {
    match b {
        Key(ShiftLeft | ShiftRight) => 1,
        Key(ControlLeft | ControlRight) => 2,
        Key(AltLeft | AltRight) => 4,
        Key(SuperLeft | SuperRight) => 8,
        _ => 0,
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(super) struct Chord(Button, u8);
impl Chord {
    fn parse(name: &str) -> Result<Self> {
        let mut parts = name.rsplit('+');
        let key = button(parts.next().unwrap())?;
        let mut mask = 0;
        for part in parts {
            let Some(i) = MODIFIERS.iter().position(|v| part.eq_ignore_ascii_case(v)) else {
                bail!("unknown modifier '{part}'")
            };
            ensure!(mask & (1 << i) == 0, "repeated modifier");
            mask |= 1 << i;
        }
        ensure!(mask & modifier(key) == 0, "modifier matches primary key");
        ensure!(
            !(key == Key(F9) && mask & 2 != 0),
            "Ctrl+F9 opens HUD settings"
        );
        ensure!(
            !(key == Key(F10) && mask & 2 != 0),
            "Ctrl+F10 toggles mouse capture"
        );
        ensure!(
            !(key == Key(F11) && mask & 2 != 0),
            "Ctrl+F11 toggles fullscreen"
        );
        Ok(Self(key, mask))
    }
    pub(super) fn name(self) -> String {
        let key = KEYS.iter().find(|(_, b)| *b == self.0).unwrap().0;
        MODIFIERS
            .iter()
            .enumerate()
            .filter_map(|(i, name)| (self.1 & (1 << i) != 0).then_some(*name))
            .chain([key])
            .collect::<Vec<_>>()
            .join("+")
    }
}

// Parse all actions before replacing a binding. Chat text inside quotes can
// contain a semicolon, and loading an old single-action binding stays valid.
fn sequence(line: &str) -> Result<Vec<Action>> {
    parse_sequence(line, Action::parse)
}

fn parse_sequence(line: &str, parse: fn(&str) -> Result<Action>) -> Result<Vec<Action>> {
    let line = unquote_binding(line);
    ensure!(line.len() <= 1024, "binding too long");
    let mut actions = Vec::new();
    let mut quoted = false;
    let mut escaped = false;
    let mut start = 0;
    for (i, c) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ';' if !quoted => {
                actions.push(parse(&line[start..i])?);
                start = i + 1;
            }
            _ => {}
        }
    }
    ensure!(!quoted, "missing closing quote");
    if !line[start..].trim().is_empty() {
        actions.push(parse(&line[start..])?);
    }
    ensure!(
        !actions.is_empty() && actions.len() <= 16,
        "expected 1 to 16 actions"
    );
    Ok(actions)
}
fn commands(actions: &[Action]) -> String {
    actions
        .iter()
        .map(Action::command)
        .collect::<Vec<_>>()
        .join("; ")
}

// HUD hints can refer to a single action within a longer binding.
fn contains_action(actions: &[Action], action: &Action) -> bool {
    actions.iter().enumerate().any(|(i, a)| {
        a == action && !(a == &ShowChat && actions.get(i + 1).is_some_and(Action::opens_chat))
    })
}

pub struct Bindings(HashMap<Chord, Vec<Action>>);

// DDNet's ConfigSaveCallback writes one quoted, escaped argument per bind.
// Reject trailing console commands and never dispatch the file as a script.
fn ddnet_bind(args: &str) -> Result<(Chord, String)> {
    ensure!(args.len() <= 2200, "binding too long");
    let (key, value) = args
        .split_once(char::is_whitespace)
        .context("missing action")?;
    let chord = Chord::parse(unquote(key))?;
    let mut chars = value
        .trim()
        .strip_prefix('"')
        .context("missing quote")?
        .chars();
    let mut command = String::new();
    loop {
        match chars.next() {
            Some('"') if chars.as_str().is_empty() => break,
            Some('\\') => match chars.next() {
                Some(c @ ('\\' | '"')) => command.push(c),
                _ => bail!("invalid escape"),
            },
            Some(c) if c != '"' && !c.is_control() => command.push(c),
            _ => bail!("invalid quoted action"),
        }
    }
    Ok((chord, command))
}

// Keep simple extension names and numeric switches visible and editable.
// Never turn arbitrary script text into a callable command or store its arguments.
fn extension(cmd: &str) -> bool {
    let identifier = |s: &str| {
        let name = s.strip_prefix('+').unwrap_or(s);
        !name.is_empty()
            && name.len() <= 96
            && (s.starts_with('+') || name.contains('_'))
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    if cmd.len() > 200 || cmd.chars().any(char::is_control) || super::console::private_command(cmd)
    {
        return false;
    }
    let parts: Vec<_> = cmd.split_ascii_whitespace().collect();
    match parts.as_slice() {
        [name] => identifier(name),
        ["toggle" | "+toggle", name, a, b] => {
            identifier(name)
                && !super::settings_bind::names().any(|key| key.eq_ignore_ascii_case(name))
                && a.parse::<i32>().is_ok()
                && b.parse::<i32>().is_ok()
        }
        _ => false,
    }
}

fn login_text(actions: &[Action]) -> Option<&str> {
    let [Say(text, false)] = actions else {
        return None;
    };
    let argument = text.strip_prefix("/login ")?;
    (!argument.trim().is_empty() && !argument.contains(';')).then_some(text)
}

fn ddnet_action(command: &str) -> Result<Action> {
    // DDNet 20.4 clamps direct cl_dummy assignments to 0..1. Some
    // extended clients save selections of a second or third dummy.
    let (cmd, value) = super::console::split(command);
    if cmd.eq_ignore_ascii_case("cl_dummy")
        && let Ok(n) = value.parse::<i32>()
    {
        return Action::parse(&format!("cl_dummy {}", n.clamp(0, 1)));
    }
    Action::parse(command)
}

fn imported_actions(chord: Chord, command: &str) -> Result<Vec<Action>> {
    let actions = match parse_sequence(command, ddnet_action) {
        Ok(actions) => actions,
        Err(_) if extension(command) => vec![Unavailable(command.into())],
        Err(e) => return Err(e),
    };
    if login_text(&actions).is_some() {
        return Ok(vec![DdnetLogin(chord)]);
    }
    for action in &actions {
        let text = match action {
            Say(s, _) | Echo(s) => s.as_str(),
            ChatDraft(s, _) => s.as_ref(),
            _ => continue,
        };
        let (verb, rest) = super::console::split(text);
        ensure!(
            !super::console::private_command(text)
                && !(verb.eq_ignore_ascii_case("/mc") && super::console::private_command(rest)),
            "private command"
        );
    }
    ensure!(commands(&actions).len() <= 1024, "binding too long to save");
    Ok(actions)
}

// Recheck the effective declaration after confirmation. A changed binding
// or unbind in autoexec must invalidate an old reference.
pub(super) fn login_from_files<'a>(
    key: Chord,
    files: impl Iterator<Item = &'a String>,
) -> Option<String> {
    let mut login = None;
    for text in files {
        for line in text.trim_start_matches('\u{feff}').lines() {
            for part in super::console::statements(line).ok()? {
                let (cmd, args) = super::console::split(part);
                if cmd.eq_ignore_ascii_case("unbindall") {
                    login = None;
                    continue;
                }
                if !cmd.eq_ignore_ascii_case("bind") && !cmd.eq_ignore_ascii_case("unbind") {
                    continue;
                }
                let (name, value) = super::console::split(args);
                if Chord::parse(unquote(name)).ok() != Some(key) {
                    continue;
                }
                login = None;
                if cmd.eq_ignore_ascii_case("bind") && !value.is_empty() {
                    let command = if value.starts_with('"') {
                        ddnet_bind(args).ok()?.1
                    } else {
                        value.to_owned()
                    };
                    login = login_text(&sequence(&command).ok()?).map(str::to_owned);
                }
            }
        }
    }
    login
}

#[derive(Default)]
pub(super) struct BindSync {
    pub keys: Vec<String>,
    pub occupied: usize,
    pub invalid: usize,
    pub unavailable: Vec<String>,
}

impl Default for Bindings {
    fn default() -> Self {
        let mut map = HashMap::new();
        for (action, _, keys) in ACTIONS {
            for b in *keys {
                // Arrow keys move the local tee in play and cycle targets in spec.
                let actions = map.entry(Chord(*b, 0)).or_insert_with(Vec::new);
                if action.opens_chat() {
                    actions.push(ShowChat);
                }
                actions.push(action.clone());
            }
        }
        map.insert(Chord(Key(KeyQ), 0), vec![Say("/spec".into(), false)]);
        map.insert(Chord(Key(KeyI), 0), vec![ShowChat, Action::CONVERSE]);
        map.insert(Chord(Key(Slash), 0), vec![ShowChat, Action::CHAT_COMMAND]);
        Self(map)
    }
}
pub(super) fn ddnet_settings() -> Result<String> {
    let path = super::ddnet::directory()
        .context("Missing DDNet data directory")?
        .join("settings_ddnet.cfg");
    let read = || -> Result<_> {
        let meta = path.symlink_metadata()?;
        ensure!(
            meta.is_file() && super::ddnet::ordinary(&meta),
            "expected regular file"
        );
        read_settings(fs::File::open(&path)?)
    };
    read().with_context(|| format!("Cannot import {}", path.display()))
}
pub(super) fn read_settings(source: impl Read) -> Result<String> {
    const LIMIT: u64 = 4 * 1024 * 1024;
    let mut text = String::new();
    source.take(LIMIT + 1).read_to_string(&mut text)?;
    ensure!(
        text.len() as u64 <= LIMIT && !text.contains('\0'),
        "invalid DDNet config"
    );
    Ok(text)
}
impl Bindings {
    // Unlike the manual, additive sync, a saved DDNet profile is a complete
    // key map. Apply only binding declarations in their original order.
    pub(super) fn profile_binding(&mut self, cmd: &str, args: &str) -> Result<()> {
        match cmd {
            "unbindall" if args.is_empty() => self.clear(),
            "unbind" => self.bind(unquote(args), "")?,
            "bind" => {
                let (key, value) = super::console::split(args);
                ensure!(!value.is_empty() && value.len() <= 2200, "invalid binding");
                if value == "\"\"" {
                    return self.bind(unquote(key), "");
                }
                let (chord, command) = if value.starts_with('"') {
                    ddnet_bind(args)?
                } else {
                    (Chord::parse(unquote(key))?, value.to_owned())
                };
                let actions = imported_actions(chord, &command)?;
                self.0.insert(chord, actions);
            }
            _ => bail!("invalid binding"),
        }
        Ok(())
    }

    pub(super) fn add_missing(&mut self, imported: Self) -> BindSync {
        let mut report = BindSync::default();
        for (key, actions) in imported.0 {
            if let std::collections::hash_map::Entry::Vacant(slot) = self.0.entry(key) {
                if matches!(actions.as_slice(), [Unavailable(_)]) {
                    report.unavailable.push(key.name());
                }
                report.keys.push(key.name());
                slot.insert(actions);
            } else {
                report.occupied += 1;
            }
        }
        report.keys.sort();
        report.unavailable.sort();
        report
    }

    pub(super) fn sync_ddnet(&mut self, preview: bool, replace: bool) -> Result<BindSync> {
        Ok(self.import_ddnet(&ddnet_settings()?, preview, replace))
    }
    fn import_ddnet(&mut self, text: &str, preview: bool, replace: bool) -> BindSync {
        let mut report = BindSync::default();
        let mut pending = HashMap::new();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((verb, args)) = line.trim().split_once(char::is_whitespace) else {
                continue;
            };
            if !verb.eq_ignore_ascii_case("bind") {
                continue;
            }
            if args
                .trim()
                .eq_ignore_ascii_case("f1 \"toggle_local_console\"")
            {
                report.occupied += 1;
                continue;
            }
            let Ok((key, actions)) = ddnet_bind(args.trim_start())
                .and_then(|(key, cmd)| Ok((key, imported_actions(key, &cmd)?)))
            else {
                report.invalid += 1;
                continue;
            };
            if (!replace && self.0.contains_key(&key)) || pending.contains_key(&key) {
                report.occupied += 1;
                continue;
            }
            report.keys.push(key.name());
            if matches!(actions.as_slice(), [Unavailable(_)]) {
                report.unavailable.push(key.name());
            }
            pending.insert(key, actions);
        }
        if !preview {
            self.0.extend(pending);
        }
        report
    }

    pub fn key_name(b: Button, mask: u8) -> Result<String> {
        ensure!(KEYS.iter().any(|(_, key)| *key == b), "reserved key");
        let name = Chord(b, mask).name();
        Chord::parse(&name)?;
        Ok(name)
    }
    // The controls menu edits a complete command, including all its actions.
    // A chain that contains +jump must not also appear in the Jump row.
    pub fn by_command(&self) -> BTreeMap<String, Vec<String>> {
        // Sort by modifier mask first, then key order (letters before
        // space/return and arrows), independent of HashMap iteration order.
        let mut slots: Vec<_> = self.0.iter().collect();
        slots.sort_by_cached_key(|(key, _)| (key.1, KEYS.iter().position(|(_, b)| *b == key.0)));
        let mut rows = BTreeMap::<_, Vec<_>>::new();
        for (key, actions) in slots {
            rows.entry(commands(actions)).or_default().push(key.name());
        }
        rows
    }
    #[cfg(test)]
    pub fn assigned(&self, action: &Action) -> Vec<String> {
        self.by_command()
            .remove(&action.binding_command())
            .unwrap_or_default()
    }
    pub fn remove_command(&mut self, key: &str, command: &str) {
        if let Ok(chord) = Chord::parse(key)
            && self.0.get(&chord).is_some_and(|a| commands(a) == command)
        {
            self.0.remove(&chord);
        }
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn resolve(&self, key: Button, mask: u8) -> u8 {
        let mask = mask & !modifier(key);
        // As in CBinds, Ctrl+Shift and GUI+Shift have no implicit fallback.
        if self.0.contains_key(&Chord(key, mask))
            || matches!(mask, 3 | 9)
            || matches!(key, Key(F10 | F11)) && mask & 2 != 0
        {
            mask
        } else {
            0
        }
    }
    pub fn get(&self, key: Button, mask: u8) -> &[Action] {
        self.0.get(&Chord(key, mask)).map_or(&[], Vec::as_slice)
    }
    pub fn bind(&mut self, name: &str, command: &str) -> Result<()> {
        let b = Chord::parse(name)?;
        if unquote(command).is_empty() {
            self.0.remove(&b);
        } else if let Some(key) = command.strip_prefix("DDNet /login ") {
            self.0.insert(b, vec![DdnetLogin(Chord::parse(key)?)]);
        } else if let Some(cmd) = command.strip_prefix("[!] ")
            && extension(cmd)
        {
            self.0.insert(b, vec![Unavailable(cmd.into())]);
        } else {
            self.0.insert(b, sequence(command)?);
        }
        Ok(())
    }
    pub(super) fn unavailable_keys(&self) -> Vec<String> {
        let mut keys = self
            .0
            .iter()
            .filter(|(_, actions)| matches!(actions.as_slice(), [Unavailable(_)]))
            .map(|(key, _)| key.name())
            .collect::<Vec<_>>();
        keys.sort();
        keys
    }
    pub fn label(&self, action: Action, locale: crate::desktop::Locale) -> String {
        match KEYS
            .iter()
            .find(|(_, key)| contains_action(self.get(*key, 0), &action))
            .map(|(name, _)| *name)
        {
            Some("mouse1") => if locale.is_russian() { "ЛКМ" } else { "LMB" }.into(),
            Some("mouse2") => if locale.is_russian() { "ПКМ" } else { "RMB" }.into(),
            Some("mousewheelup") => "Wheel ↑".into(),
            Some("mousewheeldown") => "Wheel ↓".into(),
            Some("mousewheelleft") => "Wheel ←".into(),
            Some("mousewheelright") => "Wheel →".into(),
            Some(name) => name.to_ascii_uppercase(),
            None => self
                .0
                .iter()
                .filter(|(_, a)| contains_action(a, &action))
                .map(|(chord, _)| chord.name().to_ascii_uppercase())
                .min()
                .unwrap_or_else(|| "—".into()),
        }
    }
    pub fn describe(&self, name: &str) -> Result<String> {
        let chord = Chord::parse(name)?;
        let action = self
            .0
            .get(&chord)
            .map_or_else(|| "—".into(), |a| commands(a));
        Ok(format!("{name}  →  {action}"))
    }
    pub fn list(&self) -> impl Iterator<Item = String> {
        let mut list = self
            .0
            .iter()
            .map(|(k, a)| format!("{}  →  {}", k.name(), commands(a)))
            .collect::<Vec<_>>();
        list.sort();
        list.into_iter()
    }
    // Profiles store only differences. Missing keys in a saved object still
    // mean the original defaults; a new profile has no binds object at all.
    fn apply_profile_defaults(&mut self) {
        for key in [KeyT, Enter, NumpadEnter] {
            self.0.insert(Chord(Key(key), 0), vec![Chat]);
        }
        self.0.insert(Chord(Key(KeyY), 0), vec![TeamChat]);
        self.0.insert(Chord(Key(Minus), 0), vec![ZoomOut]);
        self.0.insert(Chord(Key(KeyI), 0), vec![Statboard]);
        self.0.insert(Chord(Key(Equal), 0), vec![ZoomIn]);
        self.0
            .insert(Chord(Key(Slash), 0), vec![Action::CHAT_COMMAND]);
    }
    pub fn save(&self) -> Value {
        let mut base = Self::default();
        base.apply_profile_defaults();
        let mut entries = serde_json::Map::new();
        for chord in self.0.keys().chain(base.0.keys()) {
            if base.0.get(chord) != self.0.get(chord) {
                entries.insert(
                    chord.name(),
                    Value::String(commands(self.get(chord.0, chord.1))),
                );
            }
        }
        Value::Object(entries)
    }
    pub fn load(&mut self, data: &Value) {
        if let Some(map) = data.as_object() {
            self.apply_profile_defaults();
            for (key, value) in map {
                if let Some(command) = value.as_str() {
                    let _ = self.bind(key, command);
                }
            }
        }
    }

    pub fn upgrade_race_binds(&mut self, level: i32) {
        let mut free = |key, action| {
            self.0
                .entry(Chord(Key(key), 0))
                .or_insert_with(|| vec![action]);
        };
        if level < 1 {
            for (key, action) in [
                (NumpadAdd, ZoomIn),
                (NumpadSubtract, ZoomOut),
                (NumpadMultiply, ZoomReset),
                (ArrowUp, Jump),
                (ArrowLeft, Left),
                (ArrowRight, Right),
                (BracketLeft, Previous),
                (BracketRight, Next),
                (KeyS, Preview),
                (KeyX, Swap),
                (KeyH, Hammer),
                (Minus, SpecPrevious),
                (Equal, SpecNext),
            ] {
                free(key, action);
            }
            for (key, msg) in [
                (Pause, "/pause"),
                (KeyC, "/rank"),
                (KeyV, "/info"),
                (KeyB, "/top5"),
            ] {
                free(key, Say(msg.into(), false));
            }
            for (key, eye) in [
                (Numpad0, "normal"),
                (Numpad1, "happy"),
                (Numpad2, "angry"),
                (Numpad3, "pain"),
                (Numpad4, "surprise"),
                (Numpad5, "blink"),
            ] {
                free(key, Say(format!("/emote {eye} 999999"), false));
            }
        }
        if level < 2 {
            free(AltLeft, ScoreCursor);
        }
        if level < 3 {
            free(KeyW, Jump);
        }
        if level < 1 {
            self.0
                .entry(Chord(Key(Slash), 0))
                .or_insert_with(|| vec![ShowChat, Action::CHAT_COMMAND]);
        }
        if level < 2 {
            let middle = self
                .0
                .entry(Chord(Mouse(MouseButton::Middle), 0))
                .or_default();
            if middle.is_empty() || middle.as_slice() == [SpecMenu] {
                *middle = vec![ScoreCursor, SpecMenu];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_defaults_and_legacy_profile_deltas() {
        let mut b = Bindings::default();
        b.load(&Value::Null);
        b.upgrade_race_binds(0);
        assert_eq!(b.get(Key(KeyI), 0), &[ShowChat, Action::CONVERSE]);
        assert_eq!(b.get(Key(Slash), 0), &[ShowChat, Action::CHAT_COMMAND]);
        assert_eq!(b.assigned(&ShowChat), ["u"]);
        assert!(b.assigned(&Statboard).is_empty());
        assert_eq!(b.get(Key(Equal), 0), &[SpecNext]);
        assert_eq!(b.get(Key(Minus), 0), &[SpecPrevious]);
        assert_eq!(b.assigned(&Chat), ["t", "return"]);
        assert_eq!(b.assigned(&Jump), ["w", "space", "up"]);
        assert_eq!(b.get(Key(Enter), 0), &[ShowChat, Chat]);
        assert_eq!(b.get(Key(KeyY), 0), &[ShowChat, TeamChat]);
        assert_eq!(b.assigned(&ZoomIn), ["kp_plus"]);
        let saved = b.save();
        assert_eq!(saved["i"], "+show_chat; chat all /c ");
        assert_eq!(saved["slash"], "+show_chat; chat all /");
        assert_eq!(saved["equals"], "spectate_next");
        assert_eq!(saved["kp_enter"], "");
        let mut restored = Bindings::default();
        restored.load(&saved);
        assert_eq!(restored.0, b.0);

        let mut legacy = Bindings::default();
        legacy.load(&serde_json::json!({}));
        assert_eq!(legacy.get(Key(KeyI), 0), &[Statboard]);
        assert_eq!(legacy.get(Key(Equal), 0), &[ZoomIn]);
        assert_eq!(legacy.get(Key(Minus), 0), &[ZoomOut]);
        assert_eq!(legacy.get(Key(NumpadEnter), 0), &[Chat]);
        assert_eq!(legacy.get(Key(Slash), 0), &[Action::CHAT_COMMAND]);
        assert_eq!(legacy.save(), serde_json::json!({}));
        legacy.load(&serde_json::json!({"i": "+jump", "slash": "", "equals": "kill"}));
        legacy.upgrade_race_binds(3);
        assert_eq!(legacy.get(Key(KeyI), 0), &[Jump]);
        assert_eq!(legacy.get(Key(Equal), 0), &[Kill]);
        assert!(legacy.get(Key(Slash), 0).is_empty());
        let mut restored = Bindings::default();
        restored.load(&legacy.save());
        assert_eq!(restored.0, legacy.0);
    }

    #[test]
    fn ddnet_chat_shortcuts_keep_prefills_and_edit_as_pairs() -> Result<()> {
        let mut b = Bindings::default();
        b.clear();
        let cfg = r#"bind i "+show_chat; chat all /c "
bind slash "+show_chat; chat all /"
bind t "+show_chat; chat all"
bind y "+show_chat; chat team"
bind u "+show_chat"
bind j "+show_chat; chat all /w Blue "
bind l "+show_chat; chat team \"/c \""
bind ctrl+p "+jump; +show_chat; chat all \"/c \"; +hook"
bind r "chat all \"/\"""#;
        let report = b.import_ddnet(cfg, false, false);
        assert_eq!(report.keys.len(), 9);
        assert_eq!(b.assigned(&Action::CONVERSE), ["i"]);
        assert_eq!(b.assigned(&Action::CHAT_COMMAND), ["slash"]);
        assert_eq!(b.by_command()["chat all /"], ["r"]);
        assert_eq!(b.assigned(&ShowChat), ["u"]);
        assert_eq!(b.assigned(&Chat), ["t"]);
        assert_eq!(b.assigned(&TeamChat), ["y"]);
        for (key, action) in [(KeyT, Chat), (KeyY, TeamChat)] {
            assert_eq!(sequence(&action.binding_command())?, b.get(Key(key), 0));
        }
        assert_eq!(
            b.get(Key(KeyJ), 0),
            &[ShowChat, ChatDraft("/w Blue ".into(), false)]
        );
        assert_eq!(
            b.get(Key(KeyL), 0),
            &[ShowChat, ChatDraft("/c ".into(), true)]
        );
        let mut restored = Bindings::default();
        restored.load(&b.save());
        assert_eq!(restored.0, b.0);
        b.remove_command("u", "+show_chat");
        assert!(b.get(Key(KeyU), 0).is_empty());
        assert_eq!(b.get(Key(KeyI), 0), &[ShowChat, Action::CONVERSE]);
        b.remove_command("ctrl+p", &Action::CONVERSE.binding_command());
        assert_eq!(
            b.get(Key(KeyP), 2),
            &[Jump, ShowChat, Action::CONVERSE, Hook]
        );
        b.remove_command("slash", &Action::CHAT_COMMAND.binding_command());
        assert!(b.get(Key(Slash), 0).is_empty());
        assert!(!b.get(Key(KeyR), 0).is_empty());
        b.remove_command("r", "chat all /");
        assert!(b.get(Key(KeyR), 0).is_empty());
        assert_eq!(b.get(Key(KeyJ), 0), restored.get(Key(KeyJ), 0));
        assert_eq!(b.get(Key(KeyL), 0), restored.get(Key(KeyL), 0));
        Ok(())
    }

    #[test]
    fn race_bind_upgrade_keeps_custom_hammer_and_only_adds_missing_levels() -> Result<()> {
        let mut b = Bindings::default();
        b.clear();
        b.bind("w", "+toggle cl_dummy_hammer 1 0")?;
        b.bind("mouse3", "+spectate")?;
        let hammer = b.describe("w")?;
        b.upgrade_race_binds(1);
        assert_eq!(b.describe("w")?, hammer);
        assert_eq!(
            b.get(Mouse(MouseButton::Middle), 0),
            &[ScoreCursor, SpecMenu]
        );
        assert!(b.get(Key(KeyB), 0).is_empty());
        b.upgrade_race_binds(0);
        assert_eq!(b.get(Key(KeyB), 0), &[Say("/top5".into(), false)]);
        let saved = b.save();
        let mut restored = Bindings::default();
        restored.load(&saved);
        assert_eq!(restored.save(), saved);
        Ok(())
    }
    #[test]
    fn sync_never_stores_passwords_and_reports_inactive_keys() -> Result<()> {
        let mut b = Bindings::default();
        let cfg = r#"bind f7 "say /login placeholder"
bind lalt "+voicechat"
bind kp_3 "cl_dummy 3; +hook"
bind g "say /login placeholder; +jump"
bind v "say /mc login placeholder"
bind b "say_team /login placeholder"
bind n "chat all /login placeholder""#;
        let report = b.import_ddnet(cfg, false, true);
        assert_eq!(report.keys, ["f7", "lalt", "kp_3"]);
        assert_eq!(b.by_command()["cl_dummy 1; +hook"], ["kp_3"]);
        assert_eq!(report.invalid, 4);
        assert_eq!(report.unavailable, ["lalt"]);
        assert_eq!(b.unavailable_keys(), ["lalt"]);
        assert!(!b.save().to_string().contains("placeholder"));
        assert!(!b.describe("f7")?.contains("placeholder"));
        b.bind("lalt", "+fire")?;
        assert!(b.unavailable_keys().is_empty());
        Ok(())
    }

    #[test]
    fn ddnet_sync_is_additive_and_repeatable() -> Result<()> {
        let mut b = Bindings::default();
        b.bind("mouse4", "+fire")?;
        let before = b.save();
        let cfg = concat!(
            "\u{feff}unbindall\r\nexec autoexec.cfg\nunbind mouse4\n",
            "bind a \"kill\"\nbind mouse4 \"+jump\"\n",
            r#"bind ctrl+shift+j "+hook; say \"Привет; мир\"""#,
            "\r\n",
            "bind shift+ctrl+j \"kill\"\nbind mouse5 \"+jump\"\n",
            "bind f1 \"kill\"\nbind j \"+jump; exec bad.cfg\"\n",
            "bind r \"kill\"; quit\nbind n \"\"\nbind b \"+fire\n"
        )
        .as_bytes();
        let cfg = std::str::from_utf8(cfg)?;
        let preview = b.import_ddnet(cfg, true, false);
        assert_eq!(preview.keys, ["shift+ctrl+j", "mouse5"]);
        assert_eq!((preview.occupied, preview.invalid), (3, 5));
        assert_eq!(b.save(), before);
        assert_eq!(b.import_ddnet(cfg, false, false).keys, preview.keys);
        assert_eq!(b.get(Key(KeyA), 0), &[Left]);
        assert_eq!(b.get(Mouse(MouseButton::Back), 0), &[Fire]);
        assert_eq!(
            b.get(Key(KeyJ), 3),
            &[Hook, Say("Привет; мир".into(), false)]
        );
        assert!(b.import_ddnet(cfg, false, false).keys.is_empty());
        b.import_ddnet("bind a \"+jump\"", false, true);
        assert_eq!(b.get(Key(KeyA), 0), &[Jump]);
        let mut restored = Bindings::default();
        restored.load(&b.save());
        assert_eq!(restored.0, b.0);
        Ok(())
    }

    #[test]
    fn ddnet_sync_rejects_bad_files_before_merging() {
        for tail in [vec![0xff], vec![0], vec![b' '; 4 * 1024 * 1024]] {
            let mut cfg = b"bind j \"+jump\"\n".to_vec();
            cfg.extend(tail);
            assert!(read_settings(cfg.as_slice()).is_err());
        }
    }

    #[test]
    fn team_commands_and_ready_binds() -> Result<()> {
        for (alias, team) in [("spec", -1), ("red", 0), ("blue", 1)] {
            let action = Action::parse(&format!("team {alias}"))?;
            assert_eq!(action, SwitchTeam(team));
            assert_eq!(Action::parse(&action.command())?, action);
        }
        assert!(Action::parse("team 2").is_err());
        assert_eq!(Action::parse("ready_change")?, Ready);
        Ok(())
    }
    #[test]
    fn quoted_chat_and_prefill_survive_restart() -> Result<()> {
        let mut b = Bindings::default();
        b.bind("j", r#"+show_chat; chat team "/w Синий ""#)?;
        b.bind("l", r#"echo "A; \"B\" \\ C"; emote 12; team -1"#)?;
        let saved = b.save();
        let mut loaded = Bindings::default();
        loaded.load(&saved);
        assert_eq!(
            loaded.get(Key(KeyJ), 0),
            &[ShowChat, ChatDraft("/w Синий ".into(), true)]
        );
        assert_eq!(
            loaded.get(Key(KeyL), 0),
            &[Echo(r#"A; "B" \ C"#.into()), Icon(12), SwitchTeam(-1)]
        );
        assert_eq!(loaded.save(), saved);
        for bad in ["emote -1", "emote 16", "team 2", "chat xyz nope"] {
            assert!(b.bind("j", bad).is_err());
        }
        Ok(())
    }
    #[test]
    fn remove_only_the_matching_chain_and_key() -> Result<()> {
        let mut b = Bindings::default();
        b.bind("ctrl+shift+mouse4", "+jump; +hook")?;
        b.bind("b", "+jump; +hook")?;
        b.remove_command("ctrl+shift+mouse4", "+jump");
        assert_eq!(b.by_command()["+jump; +hook"], ["b", "shift+ctrl+mouse4"]);
        assert!(b.assigned(&Jump).iter().any(|key| key == "space"));
        b.remove_command("ctrl+shift+mouse4", "+jump; +hook");
        assert_eq!(b.by_command()["+jump; +hook"], ["b"]);
        assert!(b.get(Mouse(MouseButton::Back), 3).is_empty());
        Ok(())
    }

    #[test]
    fn chord_sequences_are_atomic_and_quotes_preserve_chat() -> Result<()> {
        let mut b = Bindings::default();
        b.bind(
            "ctrl+shift+mouse4",
            r#"+jump; +hook; say_team "hi; go"; toggle cl_showhud 0 1"#,
        )?;
        let m = Mouse(MouseButton::Back);
        assert!(b.get(m, 0).is_empty());
        assert_eq!(
            b.get(m, 3),
            &[
                Jump,
                Hook,
                Say("hi; go".into(), true),
                Setting(ConfigSetting::parse("toggle cl_showhud 0 1")?.unwrap())
            ]
        );
        let before = b.save();
        for line in [
            "+hook; unknown",
            "say_team \"unterminated",
            "snd_volume 101",
            "toggle cl_showhud 8 9",
            "+fire; bind q kill",
        ] {
            assert!(b.bind("shift+ctrl+mouse4", line).is_err());
        }
        assert!(b.bind("ctrl+ctrl+j", "+hook").is_err());
        assert_eq!(before, b.save());
        let mut copy = Bindings::default();
        copy.load(&before);
        assert_eq!(copy.0, b.0);
        copy.bind("shift+ctrl+mouse4", "")?;
        assert!(copy.get(m, 3).is_empty());
        Ok(())
    }
    #[test]
    fn overrides_round_trip_and_bad_entries_leave_defaults() -> Result<()> {
        let mut b = Bindings::default();
        assert_eq!(b.list().count(), b.0.len());
        assert_eq!(
            b.save(),
            serde_json::json!({
                "t": "+show_chat; chat all",
                "return": "+show_chat; chat all",
                "kp_enter": "",
                "y": "+show_chat; chat team",
                "i": "+show_chat; chat all /c ",
                "slash": "+show_chat; chat all /",
                "equals": "spectate_next",
                "minus": "spectate_previous"
            })
        );
        b.bind("space", "")?;
        b.bind("MOUSE4", "\"+jump\"")?;
        b.bind("r", "say_team Привет!")?;
        b.bind("mouse2", "+fire")?;
        assert!(b.bind("mouse2", "invalid").is_err());
        assert!(b.bind("f1", "kill").is_err());
        let mut copy = Bindings::default();
        copy.load(&b.save());
        assert_eq!(b.0, copy.0);
        assert!(copy.get(Key(Space), 0).is_empty());
        assert_eq!(copy.get(Mouse(MouseButton::Back), 0), &[Jump]);
        assert_eq!(copy.get(Mouse(MouseButton::Right), 0), &[Fire]);
        Ok(())
    }
}
