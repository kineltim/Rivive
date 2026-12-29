use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    New,
    SaveAs,
    Copy,
    Details,
}

pub(super) struct Dialog {
    mode: Mode,
    fields: [String; 4],
    focused: usize,
    cursor: usize,
    selected: bool,
    error: String,
}

pub(super) enum Outcome {
    Continue,
    Done,
    Create(Box<Editor>),
}

impl Dialog {
    pub(super) fn is_popup(&self) -> bool {
        self.mode == Mode::Details
    }

    pub(super) fn new(editor: &Editor, mode: Mode) -> Self {
        let mut title = if mode != Mode::New {
            editor.name.clone()
        } else {
            String::new()
        };
        if mode == Mode::Copy {
            while title.len() > 55 {
                title.pop();
            }
            title.push_str("_copy");
        }
        let fields = if mode == Mode::Details {
            editor.doc.map_details().map(str::to_owned)
        } else {
            [title, "36".into(), "16".into(), String::new()]
        };
        Self {
            mode,
            cursor: fields[0].len(),
            fields,
            focused: 0,
            selected: true,
            error: String::new(),
        }
    }

    fn focus(&mut self, field: usize) {
        self.focused = field;
        self.selected = true;
        self.cursor = self.fields[field].len();
    }

    fn submit(&self, e: &mut Editor, tabs: &Tabs, reload: Option<&mut Client>) -> Result<Outcome> {
        if self.mode == Mode::Details {
            let values = self.fields.each_ref().map(String::as_str);
            if values != e.doc.map_details() {
                e.edit_art(|doc| doc.set_map_details(values))?;
            }
            return Ok(Outcome::Done);
        }
        let title = self.fields[0].trim();
        ensure!(!title.is_empty(), "enter a map name");
        ensure!(!tabs.contains(name(title)?), "map already open");
        if self.mode != Mode::New {
            e.write_map(Some(title), self.mode == Mode::Copy, reload)?;
            return Ok(Outcome::Done);
        }
        let title = name(title)?;
        ensure!(!path(title)?.try_exists()?, "map already exists");
        let w = self.fields[1].parse::<usize>()?;
        let h = self.fields[2].parse::<usize>()?;
        ensure!(
            (16..=2048).contains(&w) && (8..=2048).contains(&h),
            "16–2048 × 8–2048"
        );
        ensure!(e.name != title, "map already open");
        Ok(Outcome::Create(Box::new(Editor::new(
            Document::new(w, h)?,
            title.to_owned(),
            None,
        ))))
    }

    pub(super) fn show(
        &mut self,
        c: &Canvas,
        k: &Keys,
        mouse: Vec2,
        e: &mut Editor,
        (locale, tabs): (crate::desktop::Locale, &Tabs),
        reload: Option<&mut Client>,
    ) -> Outcome {
        let tr = language(locale);
        if self.mode == Mode::Details {
            return self.details(c, k, mouse, e, locale, tabs);
        }
        c.rounded(Rect::new(227., 172., 570., 376.), 14., INK);
        let title = match self.mode {
            Mode::New => tr("New map", "Новая карта"),
            Mode::SaveAs => tr("Save as", "Сохранить как"),
            Mode::Copy => tr("Save a copy", "Сохранить копию"),
            Mode::Details => unreachable!(),
        };
        text(c, title, 259., 218., 26, WHITE);
        let count = if self.mode == Mode::New { 3 } else { 1 };
        if k.pressed(KeyCode::Tab) {
            let step = if k.shift_pressed(KeyCode::Tab) {
                count - 1
            } else {
                1
            };
            self.focus((self.focused + step) % count);
        }
        for (i, (x, y, w, label)) in [
            (259., 264., 506., tr("Name", "Имя")),
            (259., 347., 244., tr("Width", "Ширина")),
            (521., 347., 244., tr("Height", "Высота")),
        ]
        .into_iter()
        .take(count)
        .enumerate()
        {
            let rect = Rect::new(x, y, w, 42.);
            if k.clicked() && rect.contains(mouse) {
                self.focus(i);
            }
            let active = self.focused == i;
            text(c, label, x, y - 9., 16, if active { MINT } else { MUTED });
            c.rounded(rect, 5., WHITE.with_alpha(if active { 0.15 } else { 0.07 }));
            if active {
                let old = self.fields[i].clone();
                k.edit_at(
                    &mut self.fields[i],
                    &mut self.cursor,
                    if i == 0 { 60 } else { 4 },
                    &mut self.selected,
                );
                if self.fields[i] != old {
                    self.error.clear();
                }
            }
            let value = &self.fields[i];
            if active
                && k.draw_ime(
                    c,
                    value,
                    self.cursor,
                    self.selected,
                    false,
                    (x + 11., y + 28., w - 22.),
                    19,
                )
            {
                continue;
            }
            let (line, offset) = c.visible_input(
                value,
                if active { self.cursor } else { value.len() },
                19,
                w - 22.,
            );
            if active && self.selected {
                c.draw_rectangle(
                    x + 11.,
                    y + 7.,
                    c.width(line, 19),
                    27.,
                    MINT.with_alpha(0.3),
                );
            } else if active && c.start.elapsed().as_millis() % 1000 < 650 {
                c.draw_rectangle(x + 11. + offset, y + 9., 2., 24., MINT);
            }
            text(c, line, x + 11., y + 28., 19, WHITE);
        }
        if self.mode == Mode::Copy {
            text(
                c,
                tr(
                    "Keep editing the original map.",
                    "Редактор останется на исходной карте.",
                ),
                259.,
                353.,
                17,
                MUTED,
            );
        }
        text(c, &fit(c, &self.error, 506., 17), 259., 432., 17, PINK);
        if button(
            k,
            c,
            Rect::new(259., 469., 200., 46.),
            tr("Cancel   Esc", "Отмена   Esc"),
            mouse,
            false,
        ) || k.pressed(KeyCode::Escape)
        {
            return Outcome::Done;
        }
        let confirm = if self.mode == Mode::New {
            tr("Create   Enter", "Создать   Enter")
        } else {
            tr("Save   Enter", "Сохранить   Enter")
        };
        if button(k, c, Rect::new(471., 469., 294., 46.), confirm, mouse, true) || k.enter() {
            match self.submit(e, tabs, reload) {
                Ok(outcome) => return outcome,
                Err(err) => self.error = format!("{err:#}"),
            }
        }
        Outcome::Continue
    }

    fn details(
        &mut self,
        c: &Canvas,
        k: &Keys,
        mouse: Vec2,
        e: &mut Editor,
        locale: Locale,
        tabs: &Tabs,
    ) -> Outcome {
        let tr = language(locale);
        let panel = Rect::new(272., 258., 480., 204.);
        c.rounded(panel, 4., Color::from_hex(0x181818).with_alpha(0.94));
        center(
            c,
            tr("Map details", "Сведения о карте"),
            512.,
            297.,
            24,
            WHITE,
        );
        if k.pressed(KeyCode::Escape) || k.clicked() && !panel.contains(mouse) {
            return Outcome::Done;
        }
        if k.pressed(KeyCode::Tab) {
            self.focus((self.focused + if k.shift_pressed(KeyCode::Tab) { 3 } else { 1 }) % 4);
        }
        let labels = [
            tr("Author:", "Автор:"),
            tr("Version:", "Версия:"),
            tr("Credits:", "Благодарности:"),
            tr("License:", "Лицензия:"),
        ];
        let x = 290.
            + labels
                .iter()
                .map(|label| c.width(label, 12) + 10.)
                .fold(72., f32::max);
        for (i, label) in labels.into_iter().enumerate() {
            let y = 316. + i as f32 * 24.;
            let rect = Rect::new(x, y, 734. - x, 17.);
            if k.clicked() && rect.contains(mouse) {
                self.focus(i);
            }
            let active = self.focused == i;
            text(c, label, 292., y + 13., 12, WHITE);
            c.rounded(
                rect,
                3.,
                WHITE.with_alpha(if rect.contains(mouse) { 0.65 } else { 0.5 }),
            );
            let field = &mut self.fields[i];
            if active {
                k.edit_at(
                    field,
                    &mut self.cursor,
                    Document::DETAIL_LIMITS[i],
                    &mut self.selected,
                );
                if k.draw_ime(
                    c,
                    field,
                    self.cursor,
                    self.selected,
                    false,
                    (x + 4., y + 13., rect.w - 8.),
                    12,
                ) {
                    continue;
                }
            }
            let (line, offset) =
                c.visible_input(field, if active { self.cursor } else { 0 }, 12, rect.w - 8.);
            if active && self.selected {
                c.draw_rectangle(
                    x + 4.,
                    y + 2.,
                    c.width(line, 12),
                    15.,
                    MINT.with_alpha(0.35),
                );
            } else if active {
                c.draw_rectangle(x + 4. + offset, y + 2., 1., 15., WHITE);
            }
            c.outlined(line, x + 4., y + 13., 12, WHITE);
        }
        text(c, &self.error, 286., 417., 12, PINK);
        let choice = |x, label: &str| {
            let rect = Rect::new(x, 420., 132., 24.);
            let hot = rect.contains(mouse);
            c.rounded(rect, 3., WHITE.with_alpha(if hot { 0.7 } else { 0.5 }));
            center(c, label, x + 66., 437., 12, WHITE);
            hot && k.clicked()
        };
        if choice(290., tr("Cancel", "Отмена")) {
            return Outcome::Done;
        }
        if choice(602., tr("Confirm", "Применить")) || k.enter() {
            match self.submit(e, tabs, None) {
                Ok(outcome) => return outcome,
                Err(err) => self.error = err.to_string(),
            }
        }
        Outcome::Continue
    }
}
