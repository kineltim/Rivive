use super::*;

// The active document lives in App::editor while visible. All other documents
// stay in display order, including the selected one while playing.
#[derive(Default)]
pub(in crate::desktop) struct Tabs {
    others: Vec<Editor>,
    selected: usize,
    pub(super) closing: bool,
    pub(in crate::desktop) playtesting: bool,
}

impl Tabs {
    pub(super) fn contains(&self, name: &str) -> bool {
        self.others.iter().any(|e| e.name == name)
    }

    fn park(&mut self, current: &mut Option<Editor>) {
        self.closing = false;
        if let Some(mut e) = current.take() {
            e.commit();
            e.drag = None;
            e.pan = None;
            e.visual.cancel();
            e.quads.cancel();
            e.toolbar.menu = None;
            e.picker = None;
            e.dialog = None;
            e.confirm = false;
            self.others.insert(self.selected, e);
        }
    }

    fn select(&mut self, current: &mut Option<Editor>, index: usize) {
        self.park(current);
        self.selected = index;
        *current = Some(self.others.remove(index));
    }

    fn close(&mut self, current: &mut Option<Editor>) {
        self.closing = false;
        self.selected = self.selected.saturating_sub(1);
        *current = (!self.others.is_empty()).then(|| self.others.remove(self.selected));
    }

    pub(super) fn bar(&self, e: &Editor, c: &Canvas, k: &Keys, m: Vec2) -> Option<(usize, bool)> {
        let count = self.others.len() + 1;
        let space = e.width - 362.;
        let visible = ((space / 124.) as usize).min(count);
        let first = self
            .selected
            .saturating_sub(visible / 2)
            .min(count - visible);
        let width = (space / visible as f32).min(178.);
        let mut action = None;
        for i in first..first + visible {
            let doc = match i.cmp(&self.selected) {
                std::cmp::Ordering::Less => &self.others[i],
                std::cmp::Ordering::Equal => e,
                std::cmp::Ordering::Greater => &self.others[i - 1],
            };
            let x = 330. + (i - first) as f32 * width;
            let rect = Rect::new(x, 2., width - 3., 20.);
            let hot = rect.contains(m) && e.toolbar.menu.is_none();
            let close = hot && m.x >= x + width - 26.;
            c.rounded(
                rect,
                3.,
                if i == self.selected {
                    Color::from_hex(0x800000)
                } else {
                    WHITE.with_alpha(if hot { 0.55 } else { 0.27 })
                },
            );
            c.outlined(&fit(c, &doc.name, width - 34., 14), x + 6., 17., 14, WHITE);
            c.outlined(
                if doc.dirty && !close { "*" } else { "×" },
                x + width - 20.,
                17.,
                15,
                if close { PINK } else { WHITE },
            );
            let middle = k.button_pressed(MouseButton::Middle);
            if hot && (k.clicked() || middle) {
                action = Some((i, close || middle));
            }
        }
        action
    }
}

impl App {
    pub(super) fn tab_named(&self, name: &str) -> bool {
        self.tabs.contains(name) || self.editor.as_ref().is_some_and(|e| e.name == name)
    }

    pub(in crate::desktop) fn hide_editor(&mut self) {
        if self.editor.is_some() && self.client.is_none() {
            self.local = None;
        }
        self.tabs.park(&mut self.editor);
        self.keys.reset();
    }

    pub(in crate::desktop) fn resume_editor(&mut self) -> bool {
        if self.editor.is_none() {
            if self.tabs.others.is_empty() {
                return false;
            }
            self.tabs.select(&mut self.editor, self.tabs.selected);
        }
        self.browsing = false;
        self.keys.game_menu = false;
        self.toggle_console(false, true);
        true
    }

    pub(super) fn focus_tab(&mut self, title: &str) -> bool {
        if !self.tab_named(title) {
            return false;
        }
        self.hide_editor();
        self.tabs.selected = self
            .tabs
            .others
            .iter()
            .position(|e| e.name == title)
            .unwrap();
        self.resume_editor()
    }

    pub(in crate::desktop) fn open_tab(&mut self, mut editor: Editor) {
        if editor.saved.is_some() && self.focus_tab(&editor.name) {
            return;
        }
        // Backups and packaged maps are independent copies. Their generated
        // filenames may already be reserved by another unsaved document.
        if self.tab_named(&editor.name) {
            let mut prefix = editor.name.clone();
            while prefix.len() > 48 {
                prefix.pop();
            }
            for n in 1.. {
                let candidate = format!("{prefix}_{n}");
                if !self.tab_named(&candidate) && !path(&candidate).is_ok_and(|p| p.exists()) {
                    editor.name = candidate;
                    break;
                }
            }
        }
        self.hide_editor();
        self.tabs.selected = self.tabs.others.len();
        self.tabs.others.push(editor);
        self.resume_editor();
    }

    pub(in crate::desktop) fn confirm_documents(&mut self) -> bool {
        if self.editor.as_ref().is_some_and(|e| e.confirm && e.dirty) {
            self.tabs.close(&mut self.editor);
        }
        if !self.editor.as_ref().is_some_and(Editor::unsaved) {
            let Some(i) = self.tabs.others.iter().position(Editor::unsaved) else {
                return true;
            };
            let index = i + usize::from(self.editor.is_some() && i >= self.tabs.selected);
            self.tabs.select(&mut self.editor, index);
        }
        self.tabs.closing = false;
        let e = self.editor.as_mut().unwrap();
        e.dialog = None;
        e.picker = None;
        e.confirm = true;
        self.resume_editor();
        false
    }

    // Closing a tab keeps the editor open. Quitting the client uses Tabs::close
    // directly so it never creates another document.
    fn finish_close_map(&mut self) {
        self.tabs.close(&mut self.editor);
        if self.editor.is_none()
            && let Err(err) = self.editor_command("editor", "")
        {
            self.notice = Some((err.to_string(), Instant::now()));
        }
    }

    pub(super) fn close_selected_map(&mut self) {
        let e = self.editor.as_mut().unwrap();
        e.commit();
        // A tab close supersedes any previous request to quit the client.
        e.confirm = false;
        if e.dirty {
            self.tabs.closing = true;
        } else {
            self.finish_close_map();
        }
        self.keys.reset();
    }

    pub(super) fn close_prompt(&mut self, c: &Canvas) {
        let tr = language(self.locale);
        let k = &self.keys;
        let mouse = dialog_layout(c, k.cursor);
        let e = self.editor.as_mut().unwrap();
        c.rounded(Rect::new(192., 265., 640., 190.), 12., INK);
        center(c, &fit(c, &e.name, 560., 23), 512., 307., 23, WHITE);
        center(
            c,
            tr(
                "Save changes before closing?",
                "Сохранить изменения перед закрытием?",
            ),
            512.,
            349.,
            19,
            WHITE,
        );
        let choice =
            |x, label, active| button(k, c, Rect::new(x, 384., 190., 42.), label, mouse, active);
        let cancel = choice(215., tr("Cancel   Esc", "Отмена   Esc"), false);
        let discard = choice(417., tr("Discard   Enter", "Сбросить   Enter"), false);
        let save = choice(619., tr("Save   Ctrl+S", "Сохранить   Ctrl+S"), true);
        if cancel || k.pressed(KeyCode::Escape) {
            self.tabs.closing = false;
        } else if save || k.ctrl_pressed(KeyCode::KeyS) {
            match e.write_map(
                None,
                false,
                reload_client(self.options.ed_auto_map_reload, self.client.as_mut()),
            ) {
                Ok(()) => self.finish_close_map(),
                Err(err) => {
                    e.status = format!("{err:#}");
                    self.tabs.closing = false;
                }
            }
        } else if discard || k.enter() {
            self.finish_close_map();
        } else {
            return;
        }
        self.keys.reset();
    }

    pub(super) fn tab_input(&mut self, click: Option<(usize, bool)>) {
        let k = &self.keys;
        let (index, close) = if k.ctrl_pressed(KeyCode::Tab) {
            let count = self.tabs.others.len() + 1;
            let step = if k.shift_pressed(KeyCode::Tab) {
                count - 1
            } else {
                1
            };
            ((self.tabs.selected + step) % count, false)
        } else if k.ctrl_pressed(KeyCode::F4) {
            (self.tabs.selected, true)
        } else if let Some(action) = click {
            action
        } else {
            return;
        };
        self.tabs.select(&mut self.editor, index);
        if close {
            self.close_selected_map();
        } else if k.ctrl_pressed(KeyCode::Tab) {
            self.keys.finish();
        } else {
            self.keys.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(name: &str) -> Editor {
        Editor::new(Document::new(36, 16).unwrap(), name.into(), None)
    }

    fn shortcut(app: &mut App, shift: bool, key: KeyCode) {
        app.keys.press(KeyCode::ControlLeft, false, None);
        if shift {
            app.keys.press(KeyCode::ShiftLeft, false, None);
        }
        app.keys.press(key, false, None);
        app.tab_input(None);
        app.keys.reset();
    }

    #[test]
    fn switching_commits_strokes_and_preserves_each_history() {
        let mut app = App::new(vec2(1280., 800.), Config::default(), None, true);
        for (i, title) in ["A", "B", "C"].into_iter().enumerate() {
            app.open_tab(map(title));
            app.editor
                .as_mut()
                .unwrap()
                .paint([5, 5], [i as u8 + 1, 0, 0, 0, 0, 0]);
        }
        shortcut(&mut app, false, KeyCode::Tab);
        let a = app.editor.as_mut().unwrap();
        assert_eq!(a.name, "A");
        a.history(false);
        assert_eq!(a.doc.map().tile(5, 5), 0);
        shortcut(&mut app, true, KeyCode::Tab);
        assert_eq!(app.editor.as_ref().unwrap().doc.map().tile(5, 5), 3);
        assert!(app.focus_tab("B"));
        assert_eq!(app.editor.as_ref().unwrap().doc.map().tile(5, 5), 2);
        shortcut(&mut app, false, KeyCode::F4);
        assert!(app.tabs.closing);
        assert_eq!(app.editor.as_ref().unwrap().name, "B");
        app.tabs.close(&mut app.editor);
        assert!(!app.tab_named("B"));
        assert_eq!(app.tabs.others.len(), 1);
        let a = app.editor.as_mut().unwrap();
        assert_eq!(a.name, "A");
        a.history(true);
        assert_eq!(a.doc.map().tile(5, 5), 1);
        shortcut(&mut app, false, KeyCode::Tab);
        assert_eq!(app.editor.as_ref().unwrap().name, "C");
    }

    #[test]
    fn closing_middle_document_selects_previous_tab() {
        let mut app = App::new(vec2(1280., 800.), Config::default(), None, true);
        for title in ["first", "middle", "last"] {
            app.open_tab(map(title));
        }
        app.tab_input(Some((1, true)));
        assert_eq!(app.editor.as_ref().unwrap().name, "first");
        app.close_selected_map();
        assert_eq!(app.editor.as_ref().unwrap().name, "last");
    }

    #[test]
    fn cancelled_file_close_requires_fresh_quit_confirmation() {
        let mut app = App::new(vec2(1280., 800.), Config::default(), None, true);
        app.open_tab(map("dirty"));
        app.editor
            .as_mut()
            .unwrap()
            .paint([5, 5], [1, 0, 0, 0, 0, 0]);
        assert!(!app.confirm_documents());
        app.close_selected_map();
        assert!(app.tabs.closing);
        app.tabs.closing = false;
        assert!(!app.confirm_documents());
        assert!(app.editor.as_ref().unwrap().dirty);
    }

    #[test]
    fn hidden_dirty_tabs_each_require_confirmation() {
        let mut app = App::new(vec2(1280., 800.), Config::default(), None, true);
        for title in ["A", "B"] {
            app.open_tab(map(title));
            app.editor
                .as_mut()
                .unwrap()
                .paint([5, 5], [1, 0, 0, 0, 0, 0]);
        }
        app.open_tab(map("clean"));
        app.hide_editor();
        app.disconnect();
        assert!(!app.confirm_documents());
        assert_eq!(app.editor.as_ref().unwrap().name, "A");
        assert!(!app.confirm_documents());
        assert_eq!(app.editor.as_ref().unwrap().name, "B");
        app.hide_editor();
        assert!(!app.confirm_documents());
        assert!(app.confirm_documents());
    }
}
