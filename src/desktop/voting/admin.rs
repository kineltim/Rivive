use super::*;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    #[default]
    Search,
    Reason,
    Description,
    Command,
}
impl Field {
    pub fn admin(self) -> bool {
        matches!(self, Self::Description | Self::Command)
    }
    pub fn next(self, manage: bool, back: bool) -> Self {
        use Field::*;
        match (self, back) {
            (Search, true) if manage => Command,
            (Search, _) => Reason,
            (Reason, false) if manage => Description,
            (Reason, _) => Search,
            (Description, true) => Reason,
            (Description, false) => Command,
            (Command, true) => Description,
            (Command, false) => Search,
        }
    }
}

pub(super) fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

impl Panel {
    pub(super) fn add_option(&self, client: &mut Client) -> Result<()> {
        let desc = self.description.trim();
        let cmd = self.command.trim();
        anyhow::ensure!(
            !desc.is_empty() && !cmd.is_empty(),
            "Missing description or command"
        );
        anyhow::ensure!(desc.len() < 64, "Description exceeds 63 bytes");
        client.rcon_command(&format!("add_vote {} {}", quote(desc), quote(cmd)))
    }
}
pub(super) fn remove_option(client: &mut Client, name: &str) -> Result<()> {
    anyhow::ensure!(
        client.vote_options.iter().any(|s| s == name),
        "Vote selection changed"
    );
    client.rcon_command(&format!("remove_vote {}", quote(name)))
}

pub(super) struct Controls {
    force: Rect,
    remove: Rect,
    add: Rect,
    description: Rect,
    command: Rect,
}
impl Controls {
    pub fn new(left: f32, right: f32, bottom: f32) -> Self {
        let x = left + 18.;
        let y = bottom + 48.;
        Self {
            force: Rect::new(x, y, 144., 24.),
            remove: Rect::new(right - 168., y, 144., 24.),
            add: Rect::new(right - 168., y + 54., 144., 24.),
            description: Rect::new(x, y + 54., 300., 24.),
            command: Rect::new(x + 324., y + 54., right - x - 516., 24.),
        }
    }
    pub fn edit(
        &self,
        p: &mut Panel,
        c: &Canvas,
        k: &Keys,
        m: Vec2,
        locale: crate::desktop::Locale,
    ) {
        let tr = language(locale);
        for (r, field, label, value, limit) in [
            (
                self.description,
                Field::Description,
                tr("Vote description:", "Описание голосования:"),
                &mut p.description,
                63,
            ),
            (
                self.command,
                Field::Command,
                tr("Vote command:", "Команда голосования:"),
                &mut p.command,
                511,
            ),
        ] {
            if k.clicked() && r.contains(m) {
                p.focus = field;
                p.select = false;
            }
            if p.focus == field {
                k.edit(value, limit, &mut p.select);
            }
            c.outlined(label, r.x, r.y - 6., 16, WHITE);
            c.rounded(
                r,
                4.,
                WHITE.with_alpha(if r.contains(m) { 0.6 } else { 0.4 }),
            );
            if p.focus == field
                && k.draw_ime_tail(c, value, p.select, (r.x + 4., r.y + 18., r.w - 10.), 16)
            {
                continue;
            }
            let (s, width) = c.visible_input(value, value.len(), 16, r.w - 10.);
            if p.focus == field {
                if p.select {
                    c.draw_rectangle(r.x + 4., r.y + 3., width, 18., BLUE);
                } else if c.start.elapsed().as_millis() % 1000 < 600 {
                    c.draw_rectangle(r.x + 4. + width, r.y + 3., 1., 18., WHITE);
                }
            }
            c.outlined(s, r.x + 4., r.y + 18., 16, WHITE);
        }
    }
    pub fn add(
        &self,
        c: &Canvas,
        k: &Keys,
        m: Vec2,
        locale: crate::desktop::Locale,
        focus: Field,
    ) -> bool {
        button(
            k,
            c,
            self.add,
            language(locale)("Add", "Добавить"),
            m,
            false,
        ) || focus.admin() && k.enter()
    }
    pub fn remove(&self, c: &Canvas, k: &Keys, m: Vec2, locale: crate::desktop::Locale) -> bool {
        button(
            k,
            c,
            self.remove,
            language(locale)("Remove", "Удалить"),
            m,
            false,
        )
    }
    pub fn force(&self, c: &Canvas, k: &Keys, m: Vec2, locale: crate::desktop::Locale) -> bool {
        button(
            k,
            c,
            self.force,
            language(locale)("Force vote", "Принудительно"),
            m,
            false,
        )
    }
}
