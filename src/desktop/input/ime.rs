use super::Keys;
use crate::desktop::canvas::{BLUE, Canvas, WHITE};
use std::{borrow::Cow, cell::Cell, ops::Range};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::Ime,
    keyboard::{KeyCode, PhysicalKey},
    window::{ImePurpose, Window},
};

#[derive(Default)]
pub(super) struct InputMethod {
    field: Cell<Option<usize>>,
    owner: Option<usize>,
    allowed: bool,
    native: bool,
    restart: bool,
    awaiting_enable: bool,
    cleared: bool,
    pub(super) committed: bool,
    draft: String,
    cursor: Option<(usize, usize)>,
    area: Cell<Option<(i32, i32, u32)>>,
    password: Cell<bool>,
    last_area: Option<(i32, i32, u32)>,
    last_password: bool,
}

impl InputMethod {
    pub(super) fn register(&self, text: &mut String) -> bool {
        // Identify the field slot, not its reallocatable UTF-8 buffer. No pointer
        // is dereferenced. A commit must never follow focus to another field.
        let id = std::ptr::from_mut(text).addr();
        self.field.set(Some(id));
        !self.committed || self.owner.is_none_or(|owner| owner == id)
    }

    pub(super) fn reset(&mut self) {
        self.field.take();
        self.restart |= self.allowed;
        self.draft.clear();
        self.cursor = None;
        self.cleared = false;
        self.area.take();
        self.password.take();
    }

    fn update(&mut self, enabled: bool, gameplay_chat: Option<bool>) -> bool {
        let field = self.field.take();
        // Chat can open or close after the last edit call in a gameplay frame.
        let allowed = enabled && gameplay_chat.unwrap_or(field.is_some());
        self.cleared = false;
        if self.owner.is_some() && self.owner != field && !self.draft.is_empty() {
            self.restart = true;
        }
        self.owner = field.filter(|_| allowed);
        if !allowed || self.restart {
            self.draft.clear();
            self.cursor = None;
        }
        std::mem::replace(&mut self.allowed, allowed) != allowed || self.restart
    }

    pub(super) fn event(&mut self, event: &Ime, text: &mut String) {
        if !self.allowed || self.restart {
            return;
        }
        if self.awaiting_enable && !matches!(event, Ime::Enabled) {
            return;
        }
        self.cleared |= !self.draft.is_empty();
        self.draft.clear();
        self.cursor = None;
        match event {
            Ime::Preedit(value, cursor) => {
                self.draft.push_str(value);
                self.cursor = *cursor;
            }
            Ime::Commit(value) => {
                self.committed = true;
                text.push_str(value);
            }
            Ime::Enabled => {
                self.awaiting_enable = false;
                self.last_area = None;
            }
            Ime::Disabled => self.awaiting_enable = true,
        }
    }
}

pub(in crate::desktop) struct DisplayLine<'a> {
    pub text: Cow<'a, str>,
    pub caret: usize,
    draft: Range<usize>,
    selection: Range<usize>,
    hidden: bool,
}

impl DisplayLine<'_> {
    pub fn composing(&self) -> bool {
        !self.draft.is_empty()
    }

    pub fn mask_from(&mut self, start: usize) {
        let map = |i| start.min(i) + self.text[start..i.max(start)].chars().count();
        self.caret = map(self.caret);
        self.draft = map(self.draft.start)..map(self.draft.end);
        self.selection = map(self.selection.start)..map(self.selection.end);
        self.text = Cow::Owned(format!(
            "{}{}",
            &self.text[..start],
            "*".repeat(self.text[start..].chars().count())
        ));
    }

    // `part` is a visible slice of the line, possibly wrapped or scrolled.
    pub fn decorate(&self, c: &Canvas, part: &str, x: f32, y: f32, font: u16) {
        if !self.composing() {
            return;
        }
        let base = part.as_ptr() as usize - self.text.as_ptr() as usize;
        let pos = |i: usize| x + c.width(&part[..i.saturating_sub(base).min(part.len())], font);
        let h = f32::from(font);
        for (range, top, height, color) in [
            (&self.selection, y - h * 0.85, h, BLUE),
            (&self.draft, y + h * 0.12, (h * 0.08).max(1.), WHITE),
        ] {
            let left = pos(range.start);
            let right = pos(range.end);
            if right > left {
                c.draw_rectangle(left, top, right - left, height, color);
            }
        }
    }

    pub fn show_caret(&self, c: &Canvas) -> bool {
        !self.hidden && (self.composing() || c.start.elapsed().as_millis() % 1000 < 650)
    }
}

impl Keys {
    pub(in crate::desktop) fn ime_prompt_changed(&mut self) {
        if self.ime.committed {
            self.text.clear();
        }
        self.ime.reset();
    }

    pub(in crate::desktop) fn composing(&self) -> bool {
        !self.ime.draft.is_empty()
    }

    pub(in crate::desktop) fn ime_press(&mut self, key: PhysicalKey) -> bool {
        // Some backends clear preedit immediately before the confirming key.
        let confirm = matches!(
            key,
            PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape)
        );
        if !self.composing() {
            return self.ime.cleared && confirm;
        }
        if key == PhysicalKey::Code(KeyCode::Escape) {
            self.ime.reset();
            self.ime.cleared = true;
        }
        true
    }

    pub(in crate::desktop) fn ime_line<'a>(
        &self,
        text: &'a str,
        cursor: usize,
        selected: bool,
    ) -> DisplayLine<'a> {
        let ime = &self.ime;
        let cursor = text.floor_char_boundary(cursor);
        let mut line = DisplayLine {
            text: Cow::Borrowed(text),
            caret: cursor,
            draft: 0..0,
            selection: 0..0,
            hidden: false,
        };
        if ime.native || !self.composing() || ime.owner.is_some() && ime.owner != ime.field.get() {
            return line;
        }
        let start = if selected { 0 } else { cursor };
        let mut display = if selected {
            String::new()
        } else {
            text.to_owned()
        };
        display.insert_str(start, &ime.draft);
        line.text = Cow::Owned(display);
        line.draft = start..start + ime.draft.len();
        let at = |i| start + ime.draft.floor_char_boundary(i);
        if let Some((a, b)) = ime.cursor {
            line.caret = at(a);
            line.selection = at(a.min(b))..at(a.max(b));
        } else {
            line.caret = line.draft.end;
            line.hidden = true;
        }
        line
    }

    pub(in crate::desktop) fn ime_area(
        &self,
        c: &Canvas,
        x: f32,
        y: f32,
        font: u16,
        password: bool,
    ) {
        self.ime.area.set(Some(c.ime_area(x, y, font)));
        self.ime.password.set(password);
    }

    pub(in crate::desktop) fn draw_ime_tail(
        &self,
        c: &Canvas,
        text: &str,
        selected: bool,
        area: (f32, f32, f32),
        font: u16,
    ) -> bool {
        self.draw_ime(c, text, text.len(), selected, false, area, font)
    }

    /// Call for the active field after edit_at. Returns true if the inline
    /// composition replaced the normal text, selection and caret this frame.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::desktop) fn draw_ime(
        &self,
        c: &Canvas,
        text: &str,
        cursor: usize,
        selected: bool,
        password: bool,
        (x, y, width): (f32, f32, f32),
        font: u16,
    ) -> bool {
        let mut line = self.ime_line(text, cursor, selected);
        if password {
            line.mask_from(0);
        }
        let (part, dx) = c.visible_input(&line.text, line.caret, font, width);
        self.ime_area(c, x + dx, y, font, password);
        if !line.composing() {
            return false;
        }
        line.decorate(c, part, x, y, font);
        c.outlined(part, x, y, font, WHITE);
        if line.show_caret(c) {
            let h = f32::from(font);
            c.draw_rectangle(x + dx, y - h * 0.85, 1., h, WHITE);
        }
        true
    }

    pub(in crate::desktop) fn update_ime(
        &mut self,
        window: &Window,
        enabled: bool,
        gameplay_chat: Option<bool>,
        native: bool,
    ) {
        let ime = &mut self.ime;
        // winit 0.30 has no SDL_IME_SHOW_UI equivalent. Disabling IME here
        // would also disable composition and commits.
        ime.native = native;
        let changed = ime.update(enabled && self.focused, gameplay_chat);
        let password = ime.password.take() && ime.allowed;
        let area = ime.area.take();
        if changed && (!ime.allowed || ime.restart) {
            window.set_ime_allowed(false);
            ime.awaiting_enable = true;
        }
        ime.restart = false;
        if password != ime.last_password {
            window.set_ime_purpose(if password {
                ImePurpose::Password
            } else {
                ImePurpose::Normal
            });
            ime.last_password = password;
        }
        if changed && ime.allowed {
            window.set_ime_allowed(true);
        }
        if ime.allowed
            && !ime.awaiting_enable
            && (changed || area != ime.last_area)
            && let Some((x, y, h)) = area
        {
            window.set_ime_cursor_area(PhysicalPosition::new(x, y), PhysicalSize::new(1u32, h));
        }
        ime.last_area = area;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;
    use winit::event::WindowEvent;

    #[test]
    fn inline_draft_tracks_both_utf8_offsets_and_masks_secrets() {
        let mut keys = Keys::new(Vec2::ONE);
        keys.focused = true;
        keys.ime.update(true, Some(true));
        for (a, b) in [(3, 5), (5, 3), (3, 3)] {
            keys.event(&WindowEvent::Ime(Ime::Preedit("你й".into(), Some((a, b)))));
            let mut display = keys.ime_line("ю!", 2, false);
            assert_eq!(display.text, "ю你й!");
            assert_eq!(display.caret, 2 + a);
            assert_eq!(display.selection, 2 + a.min(b)..2 + a.max(b));
            display.mask_from(0);
            assert_eq!(display.text, "****");
            assert_eq!(display.caret, if a == 3 { 2 } else { 3 });
            assert_eq!(display.draft, 1..3);
            assert_eq!(display.selection, 2..if a == b { 2 } else { 3 });
        }
        keys.event(&WindowEvent::Ime(Ime::Preedit("中".into(), None)));
        let display = keys.ime_line("selected", 8, true);
        assert_eq!(display.text, "中");
        assert!(display.hidden);
        keys.ime.native = true;
        assert_eq!(keys.ime_line("ab", 1, false).text, "ab");
        assert!(keys.composing());
    }

    #[test]
    fn composing_keys_never_submit_or_toggle_the_console() {
        let mut keys = Keys::new(Vec2::ONE);
        keys.focused = true;
        keys.ime.update(true, Some(true));
        let draft = WindowEvent::Ime(Ime::Preedit("ni".into(), Some((2, 2))));
        keys.event(&draft);
        for code in [
            KeyCode::F1,
            KeyCode::KeyD,
            KeyCode::NumpadEnter,
            KeyCode::Enter,
        ] {
            assert!(keys.ime_press(code.into()));
        }
        assert!(keys.composing());
        keys.event(&WindowEvent::Ime(Ime::Preedit(String::new(), None)));
        keys.event(&WindowEvent::Ime(Ime::Commit("你".into())));
        assert!(keys.ime_press(KeyCode::Enter.into()));
        keys.ime.update(true, Some(true));
        assert!(!keys.ime_press(KeyCode::Enter.into()));
        keys.event(&draft);
        assert!(keys.ime_press(KeyCode::Escape.into()));
        assert!(!keys.composing());
        keys.event(&WindowEvent::Ime(Ime::Commit("late".into())));
        assert_eq!(keys.text, "你");
    }

    #[test]
    fn console_commit_is_consumed_once_without_submitting() {
        use crate::desktop::{App, Config};
        let mut app = App::new(Vec2::ONE, Config::default(), None, true);
        app.keys.focused = true;
        app.keys.console_open = true;
        app.console_input();
        assert!(app.keys.ime.update(true, None));
        app.keys
            .event(&WindowEvent::Ime(Ime::Preedit("zo".into(), Some((2, 2)))));
        assert!(app.keys.ime_press(KeyCode::Enter.into()));
        app.keys
            .event(&WindowEvent::Ime(Ime::Preedit(String::new(), None)));
        app.keys
            .event(&WindowEvent::Ime(Ime::Commit("zoom -28".into())));
        app.console_key_input();
        assert!(app.keys.text.is_empty());
        assert!(app.keys.ime_press(KeyCode::Enter.into()));
        assert!(app.zoom < 230.);
        app.keys.ime.update(true, None);
        app.keys.press(KeyCode::Enter, false, None);
        app.console_key_input();
        assert!(app.zoom > 230.);
    }

    #[test]
    fn field_switch_never_transfers_draft_or_commit() {
        let mut keys = Keys::new(Vec2::ONE);
        keys.focused = true;
        let mut first = String::new();
        let mut second = String::new();
        keys.edit(&mut first, 32, &mut false);
        keys.ime.update(true, None);
        keys.event(&WindowEvent::Ime(Ime::Preedit("secret".into(), None)));
        keys.edit(&mut second, 32, &mut false);
        assert!(!keys.ime_line(&second, 0, false).composing());
        keys.event(&WindowEvent::Ime(Ime::Commit("secret".into())));
        keys.edit(&mut second, 32, &mut false);
        assert!(second.is_empty());
    }

    #[test]
    fn only_commit_edits_the_field_and_respects_utf8_limits() {
        let mut keys = Keys::new(Vec2::ONE);
        keys.focused = true;
        let mut line = "ab".to_owned();
        let mut cursor = 1;
        keys.edit_at(&mut line, &mut cursor, 5, &mut false);
        assert!(keys.ime.update(true, None));
        keys.event(&WindowEvent::Ime(Ime::Enabled));
        keys.event(&WindowEvent::Ime(Ime::Preedit("ni".into(), Some((2, 2)))));
        keys.edit_at(&mut line, &mut cursor, 5, &mut false);
        assert_eq!(line, "ab");
        assert!(!keys.ime.update(true, None));
        keys.finish();
        assert!(keys.composing());
        keys.event(&WindowEvent::Ime(Ime::Preedit(String::new(), None)));
        assert!(!keys.composing());
        keys.event(&WindowEvent::Ime(Ime::Commit("你\n好".into())));
        keys.edit_at(&mut line, &mut cursor, 5, &mut false);
        assert_eq!(line, "a你b");
        assert_eq!(cursor, 4);
    }

    #[test]
    fn requires_a_current_field_or_open_gameplay_chat() {
        let mut keys = Keys::new(Vec2::ONE);
        keys.focused = true;
        keys.edit(&mut String::new(), 32, &mut false);
        assert!(!keys.ime.update(false, None));
        assert!(!keys.ime.update(true, None));
        assert!(keys.ime.update(true, Some(true)));
        keys.event(&WindowEvent::Ime(Ime::Preedit("x".into(), None)));
        assert!(keys.composing());
        keys.edit(&mut String::new(), 32, &mut false);
        assert!(keys.ime.update(true, Some(false)));
        assert!(!keys.composing());
        keys.event(&WindowEvent::Ime(Ime::Commit("late".into())));
        assert!(keys.text.is_empty());
    }

    #[test]
    fn disable_and_focus_loss_cancel_composition() {
        let mut keys = Keys::new(Vec2::ONE);
        keys.focused = true;
        keys.ime.update(true, Some(true));
        let draft = WindowEvent::Ime(Ime::Preedit("a".into(), None));
        keys.event(&draft);
        keys.event(&WindowEvent::Ime(Ime::Disabled));
        assert!(!keys.composing());
        keys.event(&WindowEvent::Ime(Ime::Commit("late".into())));
        assert!(keys.text.is_empty());
        keys.event(&WindowEvent::Ime(Ime::Enabled));
        keys.event(&draft);
        assert!(keys.composing());
        keys.event(&WindowEvent::Focused(false));
        assert!(!keys.composing());
        keys.event(&WindowEvent::Ime(Ime::Commit("late".into())));
        assert!(keys.text.is_empty());
    }
}
