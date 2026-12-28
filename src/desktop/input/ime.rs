use super::Keys;
use std::cell::Cell;
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::Ime,
    window::Window,
};

#[derive(Default)]
pub(super) struct InputMethod {
    // Immediate-mode fields register through Keys::edit_at, which borrows &Keys.
    pub(super) field: Cell<bool>,
    allowed: bool,
    composing: bool,
}

impl InputMethod {
    pub(super) fn reset(&mut self) {
        self.field.set(false);
        self.composing = false;
    }

    fn update(&mut self, enabled: bool, gameplay_chat: Option<bool>) -> bool {
        let field = self.field.take();
        // Chat can open or close after the last edit call in a gameplay frame.
        let allowed = enabled && gameplay_chat.unwrap_or(field);
        if !allowed {
            self.composing = false;
        }
        std::mem::replace(&mut self.allowed, allowed) != allowed
    }

    pub(super) fn event(&mut self, event: &Ime, text: &mut String) {
        if !self.allowed {
            return;
        }
        // Native UI owns the draft. Only committed text enters the edit buffer.
        self.composing = matches!(event, Ime::Preedit(draft, _) if !draft.is_empty());
        if let Ime::Commit(value) = event {
            text.push_str(value);
        }
    }
}

impl Keys {
    pub(in crate::desktop) fn composing(&self) -> bool {
        self.ime.composing
    }

    pub(in crate::desktop) fn update_ime(
        &mut self,
        window: &Window,
        enabled: bool,
        gameplay_chat: Option<bool>,
    ) {
        if self.ime.update(enabled && self.focused, gameplay_chat) {
            window.set_ime_allowed(self.ime.allowed);
            if self.ime.allowed {
                window.set_ime_cursor_area(
                    PhysicalPosition::new(self.cursor.x as i32, self.cursor.y as i32),
                    PhysicalSize::new(1u32, 18),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;
    use winit::event::WindowEvent;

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
        keys.event(&draft);
        keys.event(&WindowEvent::Focused(false));
        assert!(!keys.composing());
        keys.event(&WindowEvent::Ime(Ime::Commit("late".into())));
        assert!(keys.text.is_empty());
    }
}
