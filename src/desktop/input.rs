mod ime;
mod keyboard;
use super::binds::{Action, Bindings, Button, modifier};
use glam::{Vec2, vec2};
use std::collections::{HashMap, HashSet};
use winit::{
    event::{DeviceId, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window},
};

// DDNet config_variables.h permits numeric input above the slider's 500%.
pub(super) const MOUSE_SENS_MAX: i32 = 100_000;
pub(super) const MOUSE_SENS_DEFAULT: i32 = 200;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Capture {
    Free,
    Chat,
    Menu,
    Game,
}

pub struct Keys {
    ime: ime::InputMethod,
    pub(super) keyboard: keyboard::Keyboard,
    pub bindings: Bindings,
    pub(super) board: super::scoreboard::Cursor,
    pub console_open: bool,
    pub demo_keys: bool,
    pub(super) binding: Option<super::controls::KeyReader>,
    pub game_menu: bool,
    pub(super) confirmation: Option<super::confirmation::Request>,
    pub captured: Option<(Button, u8)>,
    // Resolve a chord once, at the press event. Releasing a modifier ends
    // the action until the primary key is pressed again.
    masks: HashMap<Button, u8>,
    ended: HashSet<Button>,
    ignored_hooks: HashSet<Button>,
    down: HashSet<KeyCode>,
    pressed: HashSet<KeyCode>,
    ctrl_pressed: HashSet<KeyCode>,
    shift_pressed: HashSet<KeyCode>,
    buttons: HashSet<MouseButton>,
    pad_down: HashSet<u8>,
    pad_click: bool,
    pad_drag: bool,
    pad_pressed: HashSet<u8>,
    pub(super) controller_guid: String,
    pub(super) controller_names: Vec<String>,
    clicks: HashSet<MouseButton>,
    pub(super) ctrl_right_click: bool,
    alt_pressed: HashSet<KeyCode>,
    text: String,
    pub wheel: f32,
    horizontal_wheel: f32,
    pub dt: f32,
    pub(super) scroll_ms: i32,
    pub focused: bool,
    pub released: bool,
    grab: CursorGrabMode,
    menu_grab: bool,
    x11_motion: Option<(DeviceId, (f64, f64))>,
    x11_wheel_release: Option<(DeviceId, f32, f32)>,
    failed: bool,
    fallback_offset: Vec2,
    emote_stick: bool,
    pub drawable: Vec2,
    pub size: Vec2,
    pub cursor: Vec2,
    pub(super) aim: Vec2,
    pub(super) touch: super::touch::Panel,
    pub motion_delta: Vec2,
    mouse_frame: Option<(Vec2, Vec2)>,
    pub action_target: Option<Vec2>,
    pub sub_tick_aiming: bool,
    pub(super) swap_input: Option<super::dummy::Holds>,
    pub(super) released_actions: Vec<Action>,
    pub sensitivity: f32,
    pub emote_cursor: Vec2,
    pub camera: super::camera::Settings,
    pub chat: super::chat::Settings,
}
impl Keys {
    // DDNet CGraphics_Threaded::AdjustViewport anchors a minimum 5:4
    // viewport at the top left. The window itself retains its full size.
    fn viewport(drawable: Vec2) -> Vec2 {
        vec2(drawable.x, drawable.y.min((4. * drawable.x / 5.).floor())).max(Vec2::ONE)
    }
    pub fn new(drawable: Vec2) -> Self {
        let size = Self::viewport(drawable);
        Self {
            bindings: Bindings::default(),
            ime: Default::default(),
            keyboard: Default::default(),
            board: Default::default(),
            console_open: false,
            demo_keys: false,
            binding: None,
            game_menu: false,
            confirmation: None,
            captured: None,
            masks: HashMap::new(),
            ended: HashSet::new(),
            ignored_hooks: HashSet::new(),
            down: HashSet::new(),
            pressed: HashSet::new(),
            ctrl_pressed: HashSet::new(),
            shift_pressed: HashSet::new(),
            buttons: HashSet::new(),
            pad_down: Default::default(),
            pad_click: false,
            pad_drag: false,
            pad_pressed: Default::default(),
            controller_guid: String::new(),
            controller_names: Vec::new(),
            clicks: HashSet::new(),
            ctrl_right_click: false,
            alt_pressed: HashSet::new(),
            text: String::new(),
            wheel: 0.,
            horizontal_wheel: 0.,
            dt: 0.,
            scroll_ms: 0,
            focused: false,
            released: false,
            grab: CursorGrabMode::None,
            menu_grab: false,
            x11_motion: None,
            x11_wheel_release: None,
            failed: false,
            fallback_offset: Vec2::ZERO,
            emote_stick: false,
            drawable,
            size,
            cursor: size * 0.5,
            aim: vec2(100., 0.),
            touch: Default::default(),
            motion_delta: Vec2::ZERO,
            mouse_frame: None,
            action_target: None,
            sub_tick_aiming: true,
            swap_input: None,
            released_actions: Vec::new(),
            sensitivity: MOUSE_SENS_DEFAULT as f32 / 100.,
            emote_cursor: Vec2::ZERO,
            camera: Default::default(),
            chat: Default::default(),
        }
    }
    pub fn pressed(&self, k: KeyCode) -> bool {
        self.pressed.contains(&k)
    }
    pub(super) fn touch_menu(&mut self) {
        self.pressed.insert(KeyCode::Escape);
    }
    pub(super) fn take_escape(&mut self) -> bool {
        self.pressed.remove(&KeyCode::Escape)
    }
    pub fn down(&self, k: KeyCode) -> bool {
        self.down.contains(&k)
    }
    pub(super) fn pressed_names(&self) -> Vec<String> {
        let mut names: Vec<_> = self
            .down
            .iter()
            .map(|&code| {
                Bindings::key_name(Button::Key(code), 0)
                    .unwrap_or_else(|_| format!("{code:?}"))
                    .to_uppercase()
            })
            .collect();
        names.sort();
        for (button, label) in [
            (MouseButton::Left, "LMB"),
            (MouseButton::Right, "RMB"),
            (MouseButton::Middle, "MMB"),
        ] {
            if self.button_down(button) || self.button_pressed(button) {
                names.push(label.into());
            }
        }
        if self.wheel != 0. {
            names.push(
                if self.wheel > 0. {
                    "Wheel ↑"
                } else {
                    "Wheel ↓"
                }
                .into(),
            );
        }
        if self.horizontal_wheel != 0. {
            names.push(
                if self.horizontal_wheel > 0. {
                    "Wheel ←"
                } else {
                    "Wheel →"
                }
                .into(),
            );
        }
        names
    }
    pub fn enter(&self) -> bool {
        self.pressed(KeyCode::Enter) || self.pressed(KeyCode::NumpadEnter)
    }
    pub fn overlay_open(&self) -> bool {
        self.console_open || self.other_overlay_open()
    }
    pub(super) fn other_overlay_open(&self) -> bool {
        self.confirmation.is_some() || self.game_menu || self.binding.is_some()
    }
    pub fn left_down(&self) -> bool {
        self.button_down(MouseButton::Left)
    }
    pub fn clicked(&self) -> bool {
        self.button_pressed(MouseButton::Left)
    }
    pub fn button_down(&self, b: MouseButton) -> bool {
        self.buttons.contains(&b)
            || b == MouseButton::Left && (self.pad_drag || self.touch.dragging())
    }
    pub fn button_pressed(&self, b: MouseButton) -> bool {
        self.clicks.contains(&b) || b == MouseButton::Left && (self.pad_click || self.touch.click)
    }
    // Clicks in chat or /spec must not become a fresh +hook on return.
    // Keep other commands on the same chord and other hook bindings usable.
    pub(super) fn ignore_held_hooks(&mut self) {
        for (&button, &mask) in &self.masks {
            if self.bindings.get(button, mask).contains(&Action::Hook) {
                self.ignored_hooks.insert(button);
            }
        }
    }
    pub fn held(&self, action: Action) -> bool {
        self.touch.held(&action)
            || self
                .down
                .iter()
                .copied()
                .map(Button::Key)
                .chain(self.buttons.iter().copied().map(Button::Mouse))
                .chain(self.pad_down.iter().copied().map(Button::Pad))
                .any(|b| {
                    !self.ended.contains(&b)
                        && (action != Action::Hook || !self.ignored_hooks.contains(&b))
                        && self.bound(b).contains(&action)
                })
    }
    pub fn actions(&self) -> impl Iterator<Item = &Action> {
        self.pressed
            .iter()
            .copied()
            // Keep demo shortcuts out of the live-game bind dispatcher.
            // The spectator picker still reads physical keys directly.
            .filter(|key| !self.demo_keys || !super::demos::reserved(*key))
            .map(Button::Key)
            .chain(self.clicks.iter().copied().map(Button::Mouse))
            .chain(self.pad_pressed.iter().copied().map(Button::Pad))
            .chain((self.wheel > 0.).then_some(Button::WheelUp))
            .chain((self.wheel < 0.).then_some(Button::WheelDown))
            .chain((self.horizontal_wheel > 0.).then_some(Button::WheelLeft))
            .chain((self.horizontal_wheel < 0.).then_some(Button::WheelRight))
            .flat_map(|b| self.bound(b))
            .chain(self.touch.pressed.iter())
    }
    pub fn hit(&self, action: Action) -> bool {
        self.actions().any(|a| a == &action)
    }
    pub(super) fn fullscreen_pressed(&self) -> bool {
        self.pressed(KeyCode::F11) && self.bound(Button::Key(KeyCode::F11)).is_empty()
    }
    pub(super) fn mouse_capture_pressed(&self) -> bool {
        // DDNet binds F10 to screenshot. Keep the existing shortcut on
        // unbound layouts and reserve Ctrl+F10 on every layout.
        self.pressed(KeyCode::F10)
            && (self.released || self.bound(Button::Key(KeyCode::F10)).is_empty())
    }
    pub(super) fn remote_console_pressed(&self) -> bool {
        if !self.console_open {
            return self.hit(Action::RemoteConsole);
        }
        // A printable binding must remain ordinary text in a command or password.
        use KeyCode::*;
        self.pressed.iter().any(|&key| {
            (F2..=F24).contains(&key)
                && self
                    .bound(Button::Key(key))
                    .contains(&Action::RemoteConsole)
        })
    }
    fn bound(&self, b: Button) -> &[Action] {
        self.bindings
            .get(b, self.masks.get(&b).copied().unwrap_or_default())
    }
    fn release_button(&mut self, b: Button) {
        // Opening the reader clears masks, so the click that opened it
        // cannot become the new binding when the mouse is released.
        if self.binding.is_some() && self.masks.contains_key(&b) {
            let mods = self
                .down
                .iter()
                .fold(0, |mask, &key| mask | modifier(Button::Key(key)));
            self.captured.get_or_insert((b, mods & !modifier(b)));
        }
        let mask = self.masks.get(&b).copied().unwrap_or_default();
        self.released_actions.extend(
            self.bindings
                .get(b, mask)
                .iter()
                .filter(|a| {
                    matches!(
                        a,
                        Action::Left | Action::Right | Action::Hook | Action::Jump | Action::Fire
                    )
                })
                .cloned(),
        );
    }
    pub(super) fn release_key(&mut self, code: KeyCode) {
        self.release_button(Button::Key(code));
        self.down.remove(&code);
        let mask = modifier(Button::Key(code));
        if mask != 0 {
            self.ended.extend(
                self.masks
                    .iter()
                    .filter_map(|(&k, &m)| (m & mask != 0).then_some(k)),
            );
        }
    }
    fn board_press(&mut self, b: Button) -> bool {
        if !self.board.active {
            return false;
        }
        let mods = self
            .down
            .iter()
            .fold(0, |mask, &key| mask | modifier(Button::Key(key)));
        let actions = self.bindings.get(b, self.bindings.resolve(b, mods));
        if actions.contains(&Action::ScoreCursor) {
            self.board.toggle = true;
        } else if let Button::Mouse(button) = b {
            if matches!(button, MouseButton::Left | MouseButton::Right) {
                self.board.click = Some(button);
            }
        } else if let Button::Key(code) = b
            && (matches!(code, KeyCode::Escape | KeyCode::PageUp | KeyCode::PageDown)
                || actions.contains(&Action::Screenshot))
        {
            self.pressed.insert(code);
        }
        true
    }
    fn press_button(&mut self, b: Button) {
        let mods = self
            .down
            .iter()
            .fold(0, |mask, &key| mask | modifier(Button::Key(key)));
        if self.binding.is_some()
            && matches!(
                b,
                Button::WheelUp | Button::WheelDown | Button::WheelLeft | Button::WheelRight
            )
        {
            self.captured.get_or_insert((b, mods));
        }
        self.masks.insert(b, self.bindings.resolve(b, mods));
        self.ended.remove(&b);
        self.ignored_hooks.remove(&b);
        if self.bound(b).iter().any(|a| {
            matches!(a, Action::Swap) || matches!(a,Action::Setting(s) if s.switches_player())
        }) {
            self.swap_input = Some(super::dummy::Holds::read(self));
        }
        if self.grab != CursorGrabMode::None
            && !self.menu_grab
            && self
                .bound(b)
                .iter()
                .any(|a| matches!(a, Action::Fire | Action::Hook))
        {
            self.action_target = Some(self.aim);
        }
    }
    pub fn finish(&mut self) {
        self.board.finish();
        self.touch.finish();
        self.masks.retain(|b, _| match b {
            Button::Key(k) => self.down.contains(k),
            Button::Mouse(m) => self.buttons.contains(m),
            Button::Pad(i) => self.pad_down.contains(i),
            _ => false,
        });
        self.ended.retain(|b| self.masks.contains_key(b));
        self.ignored_hooks.retain(|b| self.masks.contains_key(b));
        self.captured = None;
        self.swap_input = None;
        self.released_actions.clear();
        self.pressed.clear();
        self.pad_pressed.clear();
        self.pad_click = false;
        self.ctrl_pressed.clear();
        self.shift_pressed.clear();
        self.ctrl_right_click = false;
        self.alt_pressed.clear();
        self.clicks.clear();
        self.text.clear();
        self.ime.committed = false;
        self.wheel = 0.;
        self.horizontal_wheel = 0.;
        self.motion_delta = Vec2::ZERO;
        self.mouse_frame = None;
        self.action_target = None;
    }
    pub(super) fn reset_key_reader(&mut self) {
        // Keep the keyboard's physical-to-logical mapping until key-up.
        // Only a new press can populate masks and finish the capture.
        self.clear_buttons();
        self.down.retain(|&code| modifier(Button::Key(code)) != 0);
    }
    pub fn reset(&mut self) {
        self.clear_buttons();
        self.keyboard.clear();
        self.down.clear();
    }
    fn clear_buttons(&mut self) {
        self.x11_motion = None;
        self.x11_wheel_release = None;
        self.ime.reset();
        self.board.close();
        self.touch.clear();
        self.finish();
        self.pad_down.clear();
        self.pad_drag = false;
        self.masks.clear();
        self.ended.clear();
        self.ignored_hooks.clear();
        self.buttons.clear();
    }
    pub fn swap_aim(&mut self, aim: &mut Vec2) {
        self.mouse_frame = None;
        std::mem::swap(&mut self.aim, aim);
        self.touch.clear();
        // A button held through the swap belongs to the previous player.
        self.pad_pressed.clear();
        self.pad_down.clear();
        self.buttons.clear();
        self.clicks.clear();
        self.released_actions.clear();
        self.swap_input = None;
        let keep = |key: &KeyCode| {
            let b = Button::Key(*key);
            !self
                .bindings
                .get(b, self.masks.get(&b).copied().unwrap_or_default())
                .iter()
                .any(|a| {
                    matches!(
                        a,
                        Action::Hook | Action::Fire | Action::Jump | Action::Left | Action::Right
                    )
                })
        };
        self.down.retain(keep);
        self.pressed.retain(keep);
        self.action_target = None;
    }
    pub fn sampled_target(&self, pending: Option<Vec2>) -> Option<Vec2> {
        if self.sub_tick_aiming {
            self.action_target.or(pending)
        } else {
            None
        }
    }
    pub fn target(&self) -> Vec2 {
        if self.pointer_fallback() {
            self.cursor - self.fallback_offset - self.size * 0.5
        } else {
            self.aim
        }
    }
    pub fn pointer_fallback(&self) -> bool {
        self.failed && !self.menu_grab
    }
    pub(super) fn menu_cursor(&self) -> bool {
        self.menu_grab && self.grab != CursorGrabMode::None
    }
    pub fn clamp_aim(&mut self) {
        self.aim = self.camera.clamp(self.aim);
    }
    #[cfg(test)]
    pub fn pointer(&self, scale: f32) -> Vec2 {
        self.screen_pointer(scale, Vec2::ZERO)
    }
    pub fn screen_pointer(&self, scale: f32, offset: Vec2) -> Vec2 {
        let v = self.target() - offset;
        let delta = if self.pointer_fallback() {
            v
        } else {
            v * scale
        };
        let extent = (self.size * 0.5 - Vec2::splat(18.)).max(Vec2::ONE);
        self.size * 0.5 + delta / (delta.abs() / extent).max_element().max(1.)
    }
    pub fn cancel_emote(&mut self) {
        for (&button, &mask) in &self.masks {
            if self.bindings.get(button, mask).contains(&Action::Emote) {
                self.ended.insert(button);
            }
        }
    }
    pub fn selected_icon(&self) -> Option<i32> {
        super::draw::emote::selected_icon(self.emote_cursor)
    }
    pub fn selected_eye(&self) -> Option<u8> {
        super::draw::emote::selected_eye(self.emote_cursor)
    }
    pub(super) fn capture(&mut self, w: &Window, mode: Capture) {
        let enabled =
            matches!(mode, Capture::Game | Capture::Menu) && self.focused && !self.released;
        let menu = enabled && mode == Capture::Menu;
        if menu != self.menu_grab {
            self.menu_grab = menu;
            self.failed = false;
            self.fallback_offset = Vec2::ZERO;
            self.buttons.clear();
            self.clicks.clear();
            self.action_target = None;
        }
        if !enabled {
            self.failed = false;
            self.fallback_offset = Vec2::ZERO;
            if self.grab != CursorGrabMode::None {
                let _ = w.set_cursor_grab(CursorGrabMode::None);
                w.set_cursor_visible(true);
                self.grab = CursorGrabMode::None;
                if mode == Capture::Chat && self.focused && !self.released {
                    // Dropping the cursor grab is not a physical hook release.
                    self.buttons.retain(|&mouse| {
                        let button = Button::Mouse(mouse);
                        let mask = self.masks.get(&button).copied().unwrap_or_default();
                        self.bindings.get(button, mask).contains(&Action::Hook)
                    });
                } else {
                    self.buttons.clear();
                }
                self.clicks.clear();
            }
        } else if self.grab == CursorGrabMode::None && !self.failed {
            // Wayland supports pointer locking, X11 confines while XI2 supplies raw motion.
            for mode in [CursorGrabMode::Locked, CursorGrabMode::Confined] {
                if w.set_cursor_grab(mode).is_ok() {
                    self.grab = mode;
                    w.set_cursor_visible(false);
                    return;
                }
            }
            eprintln!(
                "Mouse grab unavailable, using absolute pointer position. Press Ctrl+F10 twice to retry."
            );
            self.failed = true;
        }
    }
    pub(super) fn pad_menu(&mut self, index: u8, down: bool) {
        if index == 0 {
            self.pad_drag = down;
            self.pad_click |= down;
        }
        if index == 1 && down {
            self.pressed.insert(KeyCode::Escape);
        }
    }
    pub(super) fn pad_button(&mut self, index: u8, down: bool) {
        let b = Button::Pad(index);
        if index == 0 && !down {
            self.pad_drag = false;
        }
        if down {
            if self.focused && !self.pad_down.contains(&index) && !self.board_press(b) {
                self.press_button(b);
                self.pad_down.insert(index);
                self.pad_pressed.insert(index);
            }
        } else if self.pad_down.remove(&index) {
            self.release_button(b);
        }
    }
    pub(super) fn release_pad(&mut self) {
        self.emote_stick = false;
        self.pad_drag = false;
        self.pad_click = false;
        for index in std::mem::take(&mut self.pad_down) {
            self.release_button(Button::Pad(index));
        }
        self.pad_pressed.clear();
    }
    pub(super) fn move_emote(&mut self, delta: Vec2) {
        self.emote_cursor = (self.emote_cursor + delta).clamp_length_max(170.);
    }
    pub(super) fn center_stick(&mut self) {
        self.emote_stick = false;
    }
    pub(super) fn stick(&mut self, raw: Vec2, delta: Vec2, playing: bool, spec: bool) {
        if !self.focused || self.released {
            return;
        }
        let ui = delta * self.camera.ui_controller_sens as f32 * 0.01;
        if self.board.active {
            self.board
                .move_by(ui / (self.size / vec2(1024., 720.)).min_element().max(0.01));
        } else if !playing || self.overlay_open() {
            self.cursor = (self.cursor + ui).clamp(Vec2::ZERO, self.size);
        } else if self.held(Action::Emote) {
            self.emote_stick = true;
            self.move_emote(delta);
        } else if !self.emote_stick {
            // Wait for the stick to center after releasing the wheel button.
            self.aim_stick(raw, delta, spec);
        }
    }
    fn aim_stick(&mut self, raw: Vec2, delta: Vec2, spec: bool) {
        self.mouse_frame = None;
        if !spec && self.camera.inp_controller_absolute != 0 {
            self.aim = self.camera.absolute_aim(raw);
        } else {
            let movement = delta
                * self
                    .camera
                    .sensitivity(self.camera.inp_controller_sens as f32 * 0.01);
            self.motion_delta += movement;
            self.aim = self.camera.clamp(self.aim + movement);
        }
    }
    pub(super) fn sample_pad_aim(&mut self) {
        if self.pad_pressed.iter().any(|&i| {
            self.bound(Button::Pad(i))
                .iter()
                .any(|a| matches!(a, Action::Fire | Action::Hook))
        }) {
            self.action_target = Some(self.aim);
        }
    }
    // winit 0.30 translates both XI_ButtonPress and XI_ButtonRelease for
    // buttons 4 through 7 into identical scrolls. Only the raw event has state.
    pub(super) fn x11_button(&mut self, id: DeviceId, button: u32, pressed: bool) {
        self.x11_wheel_release = match (button, pressed) {
            (4, false) => Some((id, 0., 1.)),
            (5, false) => Some((id, 0., -1.)),
            (6, false) => Some((id, 1., 0.)),
            (7, false) => Some((id, -1., 0.)),
            _ => None,
        };
    }
    pub(super) fn raw_motion(&mut self, id: DeviceId, delta: (f64, f64), x11: bool) {
        // Xorg delivers XI_RawMotion twice for winit's owner_events grab:
        // first to the grabbing client, then to the root window (X.Org 71609).
        // Both precede the corresponding window event. Consume a pair once;
        // never halve a single sample or combine consecutive physical moves.
        if x11 && self.grab == CursorGrabMode::Confined {
            if self.x11_motion.take() == Some((id, delta)) {
                return;
            }
            self.x11_motion = Some((id, delta));
        }
        self.motion(delta);
    }
    pub fn motion(&mut self, delta: (f64, f64)) {
        if self.focused && self.grab != CursorGrabMode::None && !self.released {
            let v = vec2(delta.0 as f32, delta.1 as f32);
            if v.is_finite() {
                if self.menu_grab {
                    let movement = v * (self.camera.ui_mousesens as f32 * 0.01);
                    self.cursor = (self.cursor + movement).clamp(Vec2::ZERO, self.size - Vec2::ONE);
                    return;
                }
                if self.board.active {
                    let scale = (self.size / vec2(1024., 720.)).min_element();
                    self.board
                        .move_by(v * self.camera.ui_mousesens as f32 * 0.01 / scale);
                    return;
                }
                let movement = v * self.camera.sensitivity(self.sensitivity);
                if !movement.is_finite() || !movement.length_squared().is_finite() {
                    return;
                }
                if self.held(Action::Emote) {
                    self.move_emote(v);
                    return;
                }
                self.motion_delta += movement;
                // SDL_GetRelativeMouseState sums raw deltas before DDNet
                // applies sensitivity and clamps. Keep a preview for clicks.
                let (origin, sum) = self.mouse_frame.get_or_insert((self.aim, Vec2::ZERO));
                *sum += v;
                self.aim = self
                    .camera
                    .clamp(*origin + *sum * self.camera.sensitivity(self.sensitivity));
            }
        }
    }
    pub fn event(&mut self, event: &WindowEvent) {
        // winit may dispatch an IME update or request a redraw between
        // the two copies of one XI_RawMotion. Neither ends a pointer move.
        if !matches!(event, WindowEvent::Ime(_) | WindowEvent::RedrawRequested) {
            self.x11_motion = None;
        }
        match event {
            WindowEvent::Focused(f) => {
                self.focused = *f;
                self.reset();
            }
            WindowEvent::Resized(s) => {
                self.drawable = vec2(s.width as f32, s.height as f32).max(Vec2::ONE);
                self.size = Self::viewport(self.drawable);
                self.cursor = self.cursor.clamp(Vec2::ZERO, self.size - Vec2::ONE);
            }
            WindowEvent::CursorMoved { position, .. } if self.grab == CursorGrabMode::None => {
                let cursor = vec2(position.x as f32, position.y as f32);
                if self.pointer_fallback() && self.focused && self.held(Action::Emote) {
                    // Keep the system pointer for menus, excluding wheel travel from aim.
                    let delta = cursor - self.cursor;
                    self.fallback_offset += delta;
                    self.move_emote(delta);
                } else if self.pointer_fallback() {
                    // Keep the virtual pointer within the window across repeated selections.
                    self.fallback_offset = self.fallback_offset.clamp(cursor - self.size, cursor);
                }
                self.cursor = cursor;
            }
            _ if !self.focused => {}
            WindowEvent::Ime(event) => self.ime.event(event, &mut self.text),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                if let PhysicalKey::Code(physical) = event.physical_key
                    && let Some(code) = self.keyboard.route(physical, event)
                {
                    if event.state.is_pressed() {
                        self.press(code, event.repeat, event.text.as_deref());
                    } else {
                        self.release_key(code);
                    }
                }
            }
            WindowEvent::MouseInput { button, state, .. } => {
                if state.is_pressed() {
                    if self.board_press(Button::Mouse(*button)) {
                        return;
                    }
                    self.press_button(Button::Mouse(*button));
                    if *button == MouseButton::Right {
                        self.ctrl_right_click =
                            self.down(KeyCode::ControlLeft) || self.down(KeyCode::ControlRight);
                    }
                    self.buttons.insert(*button);
                    self.clicks.insert(*button);
                } else if self.buttons.remove(button) || !self.board.active {
                    self.release_button(Button::Mouse(*button));
                }
            }
            WindowEvent::MouseWheel {
                device_id, delta, ..
            } => {
                let release = self.x11_wheel_release.take();
                if let MouseScrollDelta::LineDelta(x, y) = delta
                    && release == Some((*device_id, *x, *y))
                {
                    return;
                }
                let (x, movement) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (*x, *y),
                    MouseScrollDelta::PixelDelta(p) => (p.x as f32 / 32., p.y as f32 / 32.),
                };
                if self.board.active {
                    if movement != 0. {
                        self.board.scroll = movement.signum() as isize;
                    }
                    return;
                }
                if movement != 0. {
                    self.press_button(if movement > 0. {
                        Button::WheelUp
                    } else {
                        Button::WheelDown
                    });
                    self.wheel += movement;
                } else if x != 0. {
                    // DDNet prioritizes vertical scrolling for diagonal events.
                    // winit's horizontal sign is opposite to SDL's.
                    self.press_button(if x > 0. {
                        Button::WheelLeft
                    } else {
                        Button::WheelRight
                    });
                    self.horizontal_wheel += x;
                }
            }
            _ => {}
        }
    }
    pub(super) fn press(&mut self, code: KeyCode, repeat: bool, text: Option<&str>) {
        if self.board.active {
            if !repeat {
                self.board_press(Button::Key(code));
            }
            return;
        }
        if !repeat {
            self.press_button(Button::Key(code));
            self.down.insert(code);
        }
        let ctrl = self.down(KeyCode::ControlLeft) || self.down(KeyCode::ControlRight);
        if !repeat || code == KeyCode::Backspace {
            self.pressed.insert(code);
            // The modifier can be released before the next rendered frame.
            if ctrl {
                self.ctrl_pressed.insert(code);
            }
            if self.down(KeyCode::AltLeft) || self.down(KeyCode::AltRight) {
                self.alt_pressed.insert(code);
            }
            if self.down(KeyCode::ShiftLeft) || self.down(KeyCode::ShiftRight) {
                self.shift_pressed.insert(code);
            }
        }
        if !ctrl && let Some(text) = text {
            self.text.push_str(text);
        }
    }
    pub fn shift_pressed(&self, code: KeyCode) -> bool {
        self.shift_pressed.contains(&code)
    }
    pub(super) fn alt_pressed(&self, code: KeyCode) -> bool {
        self.alt_pressed.contains(&code)
    }
    pub fn ctrl_pressed(&self, code: KeyCode) -> bool {
        self.ctrl_pressed.contains(&code)
    }
    pub fn edit(&self, text: &mut String, max: usize, selected: &mut bool) {
        let mut end = text.len();
        self.edit_at(text, &mut end, max, selected);
    }
    pub fn edit_at(&self, text: &mut String, cursor: &mut usize, max: usize, selected: &mut bool) {
        if !self.ime.register(text) {
            return;
        }
        if self.pressed(KeyCode::Home) || self.pressed(KeyCode::ArrowLeft) {
            *cursor = if *selected || self.pressed(KeyCode::Home) {
                0
            } else {
                text.floor_char_boundary(cursor.saturating_sub(1))
            };
            *selected = false;
        }
        if self.pressed(KeyCode::End) || self.pressed(KeyCode::ArrowRight) {
            *cursor = if *selected || self.pressed(KeyCode::End) {
                text.len()
            } else {
                text.ceil_char_boundary(*cursor + 1)
            };
            *selected = false;
        }
        if self.ctrl_pressed(KeyCode::KeyA) {
            *selected = !text.is_empty();
        }
        if *selected && (self.pressed(KeyCode::Delete) || self.pressed(KeyCode::Backspace)) {
            text.clear();
            *cursor = 0;
            *selected = false;
        } else if self.pressed(KeyCode::Backspace) && *cursor > 0 {
            *cursor = text.floor_char_boundary(*cursor - 1);
            text.remove(*cursor);
        } else if self.pressed(KeyCode::Delete) && *cursor < text.len() {
            text.remove(*cursor);
        }
        let mut append = |c: char| {
            if c.is_control() {
                return;
            }
            if *selected {
                text.clear();
                *cursor = 0;
                *selected = false;
            }
            if text.len() + c.len_utf8() <= max {
                text.insert(*cursor, c);
                *cursor += c.len_utf8();
            }
        };
        if self.ctrl_pressed(KeyCode::KeyV)
            && let Ok(s) = arboard::Clipboard::new().and_then(|mut c| c.get_text())
        {
            s.chars().take(max).for_each(&mut append);
        }
        self.text.chars().for_each(append);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ddnet_f11_binding_leaves_ctrl_f11_for_fullscreen() -> anyhow::Result<()> {
        let mut keys = Keys::new(Vec2::ONE);
        keys.press(KeyCode::F11, false, None);
        assert!(keys.fullscreen_pressed());
        keys.reset();
        keys.bindings.bind("f11", "screenshot")?;
        keys.press(KeyCode::F11, false, None);
        assert!(!keys.fullscreen_pressed());
        assert!(keys.hit(Action::Screenshot));
        keys.reset();
        keys.press(KeyCode::ControlLeft, false, None);
        keys.press(KeyCode::F11, false, None);
        assert!(keys.fullscreen_pressed());
        assert!(!keys.hit(Action::Screenshot));
        Ok(())
    }

    #[test]
    fn ddnet_screenshot_and_mouse_capture_are_independent() {
        let mut keys = Keys::new(Vec2::ONE);
        keys.press(KeyCode::F10, false, None);
        assert!(keys.mouse_capture_pressed());
        keys.reset();
        keys.bindings.bind("f10", "screenshot").unwrap();
        assert!(keys.bindings.bind("ctrl+f10", "+jump").is_err());
        keys.press(KeyCode::F10, false, None);
        assert!(!keys.mouse_capture_pressed());
        assert!(keys.hit(Action::Screenshot));
        keys.reset();
        keys.press(KeyCode::ControlLeft, false, None);
        keys.press(KeyCode::F10, false, None);
        keys.release_key(KeyCode::ControlLeft);
        assert!(keys.mouse_capture_pressed());
        assert!(!keys.hit(Action::Screenshot));
    }

    #[test]
    fn narrow_window_uses_ddnet_viewport_after_resize() {
        let mut keys = Keys::new(vec2(1280., 800.));
        for (w, h, expected) in [
            (320, 1216, 256),
            (641, 920, 512),
            (800, 640, 640),
            (1280, 720, 720),
            (0, 0, 1),
        ] {
            keys.event(&WindowEvent::Resized(winit::dpi::PhysicalSize::new(w, h)));
            assert_eq!(keys.drawable, vec2(w.max(1) as f32, h.max(1) as f32));
            assert_eq!(keys.size, vec2(w.max(1) as f32, expected as f32));
            assert!(keys.cursor.cmplt(keys.size).all());
        }
    }
    #[test]
    fn spectator_hook_only_blocks_the_original_button_until_repress() {
        let mut keys = Keys::new(Vec2::ONE);
        keys.bindings.bind("r", "+hook; +jump").unwrap();
        keys.bindings.bind("f", "+hook").unwrap();
        keys.press(KeyCode::KeyR, false, None);
        keys.ignore_held_hooks();
        keys.finish();
        assert!(!keys.held(Action::Hook) && keys.held(Action::Jump));
        keys.press(KeyCode::KeyF, false, None);
        assert!(keys.held(Action::Hook));
        keys.release_key(KeyCode::KeyF);
        assert!(!keys.held(Action::Hook));
        keys.release_key(KeyCode::KeyR);
        keys.press(KeyCode::KeyR, false, None);
        assert!(keys.held(Action::Hook));
    }
    #[test]
    fn horizontal_wheel_preserves_modifiers_and_ignores_x11_release() {
        let id = DeviceId::dummy();
        let mut keys = Keys::new(Vec2::ONE);
        keys.focused = true;
        let wheel = |delta| WindowEvent::MouseWheel {
            device_id: id,
            delta,
            phase: winit::event::TouchPhase::Moved,
        };
        for (number, x, name) in [(6, 1., "mousewheelleft"), (7, -1., "mousewheelright")] {
            keys.bindings
                .bind(&format!("shift+{name}"), "+weapon3")
                .unwrap();
            keys.press(KeyCode::ShiftLeft, false, None);
            let event = wheel(MouseScrollDelta::LineDelta(x, 0.));
            keys.x11_button(id, number, true);
            keys.event(&event);
            assert!(keys.hit(Action::Weapon(3)));
            assert_eq!(keys.wheel, 0.);
            keys.finish();
            keys.x11_button(id, number, false);
            keys.event(&event);
            assert!(!keys.hit(Action::Weapon(3)));
            keys.event(&wheel(MouseScrollDelta::PixelDelta(
                winit::dpi::PhysicalPosition::new(f64::from(x), 0.),
            )));
            assert!(keys.hit(Action::Weapon(3)));
            keys.finish();
            keys.event(&wheel(MouseScrollDelta::LineDelta(x, 1.)));
            assert_eq!(keys.wheel, 1.);
            assert!(!keys.hit(Action::Weapon(3)));
            keys.release_key(KeyCode::ShiftLeft);
            keys.finish();
        }
    }

    #[test]
    fn x11_wheel_ignores_only_matching_button_releases() {
        let id = DeviceId::dummy();
        let mut keys = Keys::new(vec2(1280., 800.));
        keys.focused = true;
        let wheel = |y| WindowEvent::MouseWheel {
            device_id: id,
            delta: MouseScrollDelta::LineDelta(0., y),
            phase: winit::event::TouchPhase::Moved,
        };
        for (button, y) in [(4, 1.), (5, -1.)] {
            keys.x11_button(id, button, true);
            keys.event(&wheel(y));
            assert_eq!(keys.wheel, y);
            keys.finish();
            keys.x11_button(id, button, false);
            keys.event(&wheel(y));
            assert_eq!(keys.wheel, 0.);
            keys.event(&wheel(y));
            keys.event(&wheel(y));
            keys.event(&wheel(0.25));
            assert_eq!(keys.wheel, 2. * y + 0.25);
            keys.finish();
        }
    }
    #[test]
    fn x11_grab_uses_each_physical_delta_once() {
        let id = DeviceId::dummy();
        let m = WindowEvent::CursorMoved {
            device_id: id,
            position: winit::dpi::PhysicalPosition::new(0., 0.),
        };
        let mut keys = Keys::new(vec2(1280., 800.));
        keys.focused = true;
        keys.grab = CursorGrabMode::Confined;
        keys.menu_grab = true;
        let origin = keys.cursor;
        for _ in 0..2 {
            keys.raw_motion(id, (10., 4.), true);
            keys.event(&WindowEvent::Ime(winit::event::Ime::Enabled));
            keys.event(&WindowEvent::RedrawRequested);
            keys.raw_motion(id, (10., 4.), true);
            keys.event(&m);
        }
        assert_eq!(keys.cursor - origin, vec2(40., 16.));
        for _ in 0..2 {
            keys.raw_motion(id, (10., 4.), true);
            keys.event(&m);
        }
        assert_eq!(keys.cursor - origin, vec2(80., 32.));
        keys.raw_motion(id, (10., 4.), false);
        keys.raw_motion(id, (10., 4.), false);
        assert_eq!(keys.cursor - origin, vec2(120., 48.));
    }
    #[test]
    fn menu_motion_scales_raw_input_without_moving_aim_or_emote() {
        let mut keys = Keys::new(vec2(1280., 800.));
        keys.focused = true;
        keys.grab = CursorGrabMode::Confined;
        keys.menu_grab = true;
        let aim = keys.target();
        let center = keys.cursor;
        keys.camera.ui_mousesens = 50;
        keys.motion((100., -50.));
        assert_eq!(keys.cursor - center, vec2(50., -25.));
        keys.camera.ui_mousesens = 200;
        keys.motion((100., -50.));
        assert_eq!(keys.cursor - center, vec2(250., -125.));
        keys.event(&WindowEvent::CursorMoved {
            device_id: winit::event::DeviceId::dummy(),
            position: winit::dpi::PhysicalPosition::new(0., 0.),
        });
        assert_eq!(keys.cursor - center, vec2(250., -125.));
        keys.motion((2000., -2000.));
        assert_eq!(keys.cursor, vec2(1279., 0.));
        assert_eq!(keys.motion_delta, Vec2::ZERO);
        assert_eq!(keys.target(), aim);
        keys.menu_grab = false;
        keys.press(KeyCode::ShiftLeft, false, None);
        keys.motion((70., 0.));
        assert_eq!(keys.emote_cursor, vec2(70., 0.));
        assert_eq!(keys.target(), aim);
        assert_eq!(keys.cursor, vec2(1279., 0.));
    }
    #[test]
    fn emote_reopens_at_last_mouse_position() {
        for cancel in [false, true] {
            let mut keys = Keys::new(vec2(1280., 800.));
            keys.focused = true;
            keys.grab = CursorGrabMode::Locked;
            let mut controls = crate::desktop::Controls::default();
            let aim = keys.target();
            keys.press(KeyCode::ShiftLeft, false, None);
            keys.motion((140., 0.));
            controls.movement(&keys);
            assert_eq!(controls.input.target, [100, 0]);
            keys.finish();
            if cancel {
                keys.cancel_emote();
                assert!(!keys.held(Action::Emote));
            }
            keys.release_key(KeyCode::ShiftLeft);
            controls.movement(&keys);
            assert_eq!(keys.target(), aim);
            assert_eq!(controls.input.target, [100, 0]);
            keys.finish();
            assert_eq!(keys.emote_cursor, vec2(140., 0.));
            keys.press(KeyCode::ShiftLeft, false, None);
            assert_eq!(keys.selected_icon(), Some(0));
            keys.motion((-60., 0.));
            assert_eq!(keys.selected_eye(), Some(0));
        }
    }

    #[test]
    fn emote_absolute_pointer_keeps_network_aim() {
        let mut keys = Keys::new(vec2(800., 600.));
        keys.focused = true;
        keys.failed = true;
        let mut controls = crate::desktop::Controls::default();
        let moved = |x| WindowEvent::CursorMoved {
            device_id: winit::event::DeviceId::dummy(),
            position: winit::dpi::PhysicalPosition::new(x, 310.),
        };
        keys.event(&moved(460.));
        keys.press(KeyCode::ShiftLeft, false, None);
        keys.event(&moved(600.));
        controls.movement(&keys);
        assert_eq!(controls.input.target, [60, 10]);
        assert_eq!(keys.selected_icon(), Some(0));
        keys.release_key(KeyCode::ShiftLeft);
        controls.movement(&keys);
        assert_eq!(controls.input.target, [60, 10]);
        keys.event(&moved(605.));
        assert_eq!(keys.target(), vec2(65., 10.));
    }

    #[test]
    fn left_shift_selects_emote_without_moving_aim_at_low_sensitivity() {
        let mut keys = Keys::new(vec2(1280., 800.));
        keys.focused = true;
        keys.grab = CursorGrabMode::Locked;
        keys.sensitivity = 0.01;
        let aim = keys.target();
        keys.press(KeyCode::ShiftLeft, false, None);
        assert_eq!(keys.selected_icon(), None);
        keys.motion((90., 0.));
        assert_eq!(keys.selected_eye(), Some(0));
        assert_eq!(keys.selected_icon(), None);
        keys.motion((50., 0.));
        assert_eq!(keys.selected_icon(), Some(0));
        assert_eq!(keys.selected_eye(), None);
        assert_eq!(keys.target(), aim);
        assert_eq!(keys.motion_delta, Vec2::ZERO);
    }
    #[test]
    fn wheel_sectors_and_dead_zones() {
        let mut keys = Keys::new(vec2(1024., 720.));
        for n in [6, 16] {
            for i in 0..n {
                let v = Vec2::from_angle(std::f32::consts::TAU * i as f32 / n as f32);
                if n == 6 {
                    keys.emote_cursor = v * 78.;
                    assert_eq!(keys.selected_eye(), Some(i as u8));
                    assert_eq!(keys.selected_icon(), None);
                } else {
                    keys.emote_cursor = v * 152.;
                    assert_eq!(keys.selected_eye(), None);
                    assert_eq!(keys.selected_icon(), Some(i));
                }
            }
        }
        keys.emote_cursor = vec2(0., 40.);
        assert_eq!(keys.selected_eye(), None);
        keys.emote_cursor = vec2(110., 0.);
        assert_eq!(keys.selected_eye(), Some(0));
        assert_eq!(keys.selected_icon(), None);
    }
    #[test]
    fn ctrl_a_and_delete_between_frames() {
        let mut keys = Keys::new(Vec2::ONE);
        let mut text = "bind v".to_string();
        let mut selected = false;
        keys.press(KeyCode::ControlLeft, false, None);
        keys.press(KeyCode::KeyA, false, Some("a"));
        keys.down.clear();
        keys.press(KeyCode::Backspace, false, None);
        keys.edit(&mut text, 512, &mut selected);
        assert!(text.is_empty());
        keys.finish();
        assert!(!keys.ctrl_pressed(KeyCode::KeyA));
    }
    #[test]
    fn edit_multibyte_text_at_cursor() {
        let mut keys = Keys::new(Vec2::ONE);
        let mut line = "абг".to_string();
        let mut cursor = "аб".len();
        let mut selected = false;
        keys.text = "в".into();
        keys.edit_at(&mut line, &mut cursor, 8, &mut selected);
        assert_eq!(line, "абвг");
        keys.finish();
        keys.pressed.insert(KeyCode::Backspace);
        keys.edit_at(&mut line, &mut cursor, 8, &mut selected);
        assert_eq!(line, "абг");
        assert_eq!(cursor, "аб".len());
        keys.finish();
        keys.pressed.insert(KeyCode::Delete);
        keys.edit_at(&mut line, &mut cursor, 8, &mut selected);
        assert_eq!(line, "аб");
    }
    #[test]
    fn releasing_modifiers_ends_chords_without_starting_plain_actions() {
        use KeyCode::*;
        let mut keys = Keys::new(Vec2::ONE);
        keys.bindings.bind("ctrl+d", "+jump; +hook").unwrap();
        keys.press(ControlLeft, false, None);
        keys.press(KeyD, false, None);
        assert!(keys.held(Action::Hook) && keys.held(Action::Jump) && !keys.held(Action::Right));
        keys.release_key(ControlLeft);
        assert!(keys.hit(Action::Jump) && keys.hit(Action::Hook));
        keys.finish();
        assert!(!keys.held(Action::Jump) && !keys.held(Action::Hook) && !keys.held(Action::Right));
        keys.press(ControlRight, false, None);
        assert!(!keys.held(Action::Jump));
        keys.release_key(ControlRight);
        keys.release_key(KeyD);
        keys.press(KeyD, false, None);
        keys.press(ControlLeft, false, None);
        assert!(keys.held(Action::Right) && !keys.held(Action::Hook));
        keys.reset();
        keys.press(ShiftLeft, false, None);
        keys.press(ControlRight, false, None);
        keys.press(KeyD, false, None);
        assert!(!keys.held(Action::Right) && !keys.held(Action::Hook));
    }
    #[test]
    fn modified_mouse_and_wheel_use_the_event_modifiers() {
        use KeyCode::*;
        let mut keys = Keys::new(Vec2::ONE);
        keys.bindings.bind("shift+mouse2", "+jump; +fire").unwrap();
        keys.bindings
            .bind("shift+mousewheelup", "+weapon3")
            .unwrap();
        keys.press(ShiftRight, false, None);
        keys.press_button(Button::Mouse(MouseButton::Right));
        keys.buttons.insert(MouseButton::Right);
        keys.press_button(Button::WheelUp);
        keys.wheel = 1.;
        assert!(keys.held(Action::Jump) && keys.held(Action::Fire) && !keys.held(Action::Hook));
        keys.release_key(ShiftRight);
        assert!(keys.hit(Action::Weapon(3)) && !keys.held(Action::Fire));
        keys.finish();
        assert!(!keys.hit(Action::Weapon(3)) && !keys.held(Action::Hook));
    }
    #[test]
    fn remap_fire_and_jump_with_independent_edges() {
        let mut keys = Keys::new(Vec2::ONE);
        let mut controls = crate::desktop::Controls::default();
        keys.bindings.bind("mouse1", "+jump").unwrap();
        keys.bindings.bind("q", "+fire").unwrap();
        keys.down.insert(KeyCode::KeyQ);
        keys.pressed.insert(KeyCode::KeyQ);
        keys.clicks.insert(MouseButton::Left);
        controls.movement(&keys);
        assert_eq!(controls.input.fire, 1);
        assert!(controls.input.jump);
        keys.finish();
        controls.commit_buttons();
        controls.movement(&keys);
        assert!(!controls.input.jump);
        assert_eq!(controls.input.fire, 1);
        keys.reset();
        controls.movement(&keys);
        assert_eq!(controls.input.fire, 2);
        keys.wheel = 1.;
        keys.bindings.bind("mousewheelup", "+hook").unwrap();
        controls.movement(&keys);
        assert!(controls.input.hook);
        assert_eq!(controls.input.prev_weapon, 0);
    }

    #[test]
    fn click_samples_aim_before_next_network_tick() {
        let mut keys = Keys::new(vec2(1024., 768.));
        keys.focused = true;
        keys.grab = CursorGrabMode::Confined;
        keys.sensitivity = 1.5;
        keys.motion((-40., 20.));
        keys.event(&WindowEvent::MouseInput {
            device_id: winit::event::DeviceId::dummy(),
            state: winit::event::ElementState::Pressed,
            button: MouseButton::Right,
        });
        keys.motion((0., -50.));
        assert_eq!(keys.action_target, Some(vec2(40., 30.)));
        assert_eq!(keys.target(), vec2(40., -45.));
        assert_eq!(keys.pointer(2.), vec2(592., 294.));
        keys.finish();
        assert_eq!(keys.action_target, None);
        assert!(keys.held(Action::Hook));
        keys.event(&WindowEvent::Focused(false));
        assert!(!keys.held(Action::Hook));
    }

    #[test]
    fn mouse_sensitivity_matches_ddnet_frame_delta() {
        let mut keys = Keys::new(vec2(1280., 800.));
        keys.focused = true;
        keys.grab = CursorGrabMode::Locked;
        keys.sensitivity = 0.35;
        keys.aim = vec2(399., 0.);
        keys.motion((20., 0.));
        keys.motion((-20., 0.));
        assert_eq!(keys.target(), vec2(399., 0.));
        keys.finish();
        keys.aim = Vec2::ZERO;
        keys.motion((5., -5.));
        assert_eq!(keys.target(), vec2(1.75, -1.75));
        let mut controls = super::super::Controls::default();
        controls.movement(&keys);
        assert_eq!(controls.input.target, [1, -1]);
    }

    #[test]
    fn relative_aim_and_release() {
        for (sensitivity, expected) in [(1., vec2(772., 250.)), (2., vec2(744., 200.))] {
            let mut keys = Keys::new(vec2(800., 600.));
            keys.sensitivity = sensitivity;
            keys.focused = true;
            keys.motion((100., 5.));
            assert_eq!(keys.pointer(1.), vec2(500., 300.));
            keys.grab = CursorGrabMode::Locked;
            keys.motion((1000., 0.));
            assert_eq!(keys.pointer(1.).x, 782.);
            keys.finish();
            keys.motion((-28., -50.));
            assert_eq!(keys.pointer(1.), expected);
            keys.event(&WindowEvent::Focused(false));
            keys.motion((-200., -50.));
            assert_eq!(keys.pointer(1.), expected);
            keys.event(&WindowEvent::Resized(winit::dpi::PhysicalSize::new(0, 0)));
            assert!(keys.pointer(1.).is_finite());
        }
    }
}

#[cfg(test)]
mod board_tests {
    use super::*;
    use winit::event::{DeviceId, ElementState};
    #[test]
    fn cursor_clicks_preserve_hook_and_aim_until_physical_release() {
        let mut keys = Keys::new(vec2(1280., 800.));
        keys.focused = true;
        keys.grab = CursorGrabMode::Locked;
        let mouse = |keys: &mut Keys, button, state| {
            keys.event(&WindowEvent::MouseInput {
                device_id: DeviceId::dummy(),
                button,
                state,
            })
        };
        mouse(&mut keys, MouseButton::Right, ElementState::Pressed);
        keys.finish();
        let aim = keys.target();
        keys.board.active = true;
        keys.motion((-42., 80.));
        mouse(&mut keys, MouseButton::Left, ElementState::Pressed);
        mouse(&mut keys, MouseButton::Left, ElementState::Released);
        assert_eq!(keys.board.click, Some(MouseButton::Left));
        assert_eq!(keys.target(), aim);
        assert!(keys.held(Action::Hook));
        assert!(!keys.hit(Action::Fire) && !keys.held(Action::Fire));
        assert!(keys.released_actions.is_empty() && keys.action_target.is_none());
        mouse(&mut keys, MouseButton::Right, ElementState::Released);
        assert_eq!(keys.released_actions, [Action::Hook]);
        assert!(!keys.held(Action::Hook));
        mouse(&mut keys, MouseButton::Middle, ElementState::Pressed);
        assert!(keys.board.toggle && !keys.hit(Action::SpecMenu));
        keys.event(&WindowEvent::Focused(false));
        assert!(!keys.board.active);
    }
}
