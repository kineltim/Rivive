//! Shared message layout for live chat and the appearance preview.
use super::*;
use std::fmt::Write;

pub(super) fn team_name(hsl: i32) -> Color {
    let part = |shift: u32| ((hsl >> shift) & 255) as f32 / 255.;
    skin::hsl(part(16), part(8) * 0.68, part(0) * 0.81)
}

// Keep the text stored for the console intact. Only the HUD uses separate
// formatting for private messages, names and repetition counts.
pub(super) fn body<'a>(s: &'a str, name: &str, channel: i32) -> &'a str {
    let prefix = match channel {
        1 => "[Team] ",
        2 => "[→] ",
        3 => "[←] ",
        _ => "",
    };
    let s = s.strip_prefix(prefix).unwrap_or(s);
    if name.is_empty() || name == " " {
        return s;
    }
    s.strip_prefix(name)
        .and_then(|v| v.strip_prefix(": "))
        .unwrap_or(s)
}

pub(super) struct Style {
    pub font: u16,
    pub name: Color,
    pub body: Color,
    pub friend: Color,
    pub alpha: f32,
}

pub(super) struct Line {
    text: String,
    heart_end: usize,
    name_end: usize,
    count_end: usize,
    body_start: usize,
}

impl Line {
    pub(super) fn new(
        highest_id: Option<i32>,
        id: i32,
        name: &str,
        friend: bool,
        channel: i32,
        count: u32,
        body: &str,
    ) -> Self {
        let mut text = String::new();
        if friend {
            text.push_str("♥ ");
        }
        let heart_end = text.len();
        let named = id >= 0 && !name.is_empty() && name != " ";
        if named && let Some(highest) = highest_id {
            for threshold in [100, 10] {
                if id < threshold && highest >= threshold {
                    text.push('\u{2007}');
                }
            }
            let _ = write!(text, "{id}: ");
        }
        if id == -2 {
            text.push_str("— ");
        } else if id < 0 {
            text.push_str("*** ");
        } else {
            if channel == 2 {
                text.push_str("→ ");
            }
            if channel == 3 {
                text.push_str("← ");
            }
            if named {
                text.push_str(name);
            }
        }
        let name_end = text.len();
        if count > 1 {
            if named {
                let _ = write!(text, " [{count}]");
            } else {
                let _ = write!(text, "[{count}] ");
            }
        }
        let count_end = text.len();
        if named {
            text.push_str(": ");
        }
        let body_start = text.len();
        text.push_str(body);
        Self {
            text,
            heart_end,
            name_end,
            count_end,
            body_start,
        }
    }
    pub(super) fn wrap(&self, c: &Canvas, font: u16, width: f32, modern: bool) -> (Vec<&str>, f32) {
        let width = width.max(30.);
        let head = c.width(&self.text[..self.body_start], font);
        let indent = if modern && head + 30. <= width {
            head
        } else {
            0.
        };
        (
            wrap_indented(&self.text, width, indent, |s| c.width(s, font)),
            indent,
        )
    }
    pub(super) fn draw(&self, c: &Canvas, part: &str, p: Vec2, style: &Style) {
        let offset = part.as_ptr() as usize - self.text.as_ptr() as usize;
        let mut x = p.x;
        let mut start = 0;
        for (end, tint) in [
            (self.heart_end, style.friend),
            (self.name_end, style.name),
            (self.count_end, WHITE.with_alpha(0.3)),
            (self.body_start, style.name),
            (self.text.len(), style.body),
        ] {
            let stop = end.saturating_sub(offset).min(part.len());
            if stop > start {
                let run = &part[start..stop];
                c.outlined(
                    run,
                    x,
                    p.y,
                    style.font,
                    tint.with_alpha(tint.0[3] * style.alpha),
                );
                if stop == part.len() {
                    break;
                }
                x += c.width(run, style.font);
                start = stop;
            }
        }
    }
}

fn visible(app: &App) -> [bool; 6] {
    let all = app.hud.cl_show_chat_friends == 0;
    let outside = app.hud.cl_show_chat_team_members_only == 0;
    [
        app.hud.cl_show_chat_system != 0,
        all && outside,
        all,
        outside,
        all && outside,
        true,
    ]
}

pub(in crate::desktop) fn preview(renderer: &Renderer, app: &App, area: Rect) {
    let c = &renderer.canvas;
    let o = &app.options;
    let tr = language(app.locale);
    let player = app.config.player_name();
    let system = format!(
        "'{player}' {}",
        tr("entered and joined the game", "вошёл в игру")
    );
    let highlight = format!("{} {player}?", tr("Hey, how are you", "Как дела,"));
    let examples = [
        (-1, "", "", system.as_str(), o.cl_message_system_color),
        (
            7,
            "Random Tee",
            "pinky",
            highlight.as_str(),
            o.cl_message_highlight_color,
        ),
        (
            11,
            tr("Your Teammate", "Союзник"),
            "default",
            tr("Let's speedrun this!", "Погнали!"),
            o.cl_message_team_color,
        ),
        (
            8,
            tr("Friend", "Друг"),
            "cammostripes",
            tr("Hello there", "Привет"),
            o.cl_message_color,
        ),
        (
            9,
            tr("Spammer", "Спамер"),
            "beast",
            tr("Hey fools, I'm spamming here!", "Эй, я тут спамлю!"),
            o.cl_message_color,
        ),
        (
            -2,
            "",
            "",
            tr("Echo command executed", "Команда echo выполнена"),
            o.cl_message_client_color,
        ),
    ];
    let modern = app.hud.cl_chat_old == 0;
    let font = (app.keys.chat.size as f32 * 0.24).round().max(3.) as u16;
    let h = f32::from(font);
    let pad = if modern { h / 6. } else { 0. };
    let tee = h * 7. / 6.;
    let width = (area.w - 12.).min(app.keys.chat.width as f32 * 2.4);
    let mut y = area.y + 6.;
    c.menu_clip(Some(area));
    for ((id, name, skin, body, tint), show) in examples.into_iter().zip(visible(app)) {
        if !show {
            continue;
        }
        let line = Line::new(
            (app.hud.cl_show_ids != 0).then_some(64),
            id,
            name,
            id == 8 && o.cl_message_friend != 0,
            i32::from(id == 11),
            if id == 9 { 6 } else { 1 },
            body,
        );
        let avatar = modern && id >= 0;
        let indent = if avatar { tee + 1.2 } else { 0. };
        let (parts, hang) = line.wrap(c, font, width - indent - pad * 7.5, modern);
        let size = h * parts.len() as f32 + pad;
        let x = area.x + 6. + pad * 2.5;
        if modern {
            let w = parts
                .iter()
                .enumerate()
                .map(|(i, s)| c.width(s, font) + if i == 0 { 0. } else { hang })
                .fold(0., f32::max);
            c.rounded(
                Rect::new(area.x + 6., y, w + indent + 7.5 * pad, size),
                h * 0.5,
                app.hud.chat_background(1.),
            );
        }
        if avatar {
            renderer.tee(
                (skin, None, 1.),
                vec2(x + tee * 0.5, y + tee * 0.5),
                tee / 48.,
                0.1,
                Default::default(),
                0,
            );
        }
        let body = settings::color(tint);
        let name = match id {
            11 => team_name(tint),
            0.. => name_tint(None, None, false),
            _ => body,
        };
        let style = Style {
            font,
            name,
            body,
            friend: settings::color(o.cl_message_friend_color),
            alpha: 1.,
        };
        for (i, part) in parts.iter().enumerate() {
            line.draw(
                c,
                part,
                vec2(
                    x + indent + if i == 0 { 0. } else { hang },
                    y + pad * 0.5 + h * (0.85 + i as f32),
                ),
                &style,
            );
        }
        y += size;
    }
    c.menu_clip(None);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_filters_and_name_runs() {
        let mut app = App::new(vec2(1280., 800.), Config::default(), None, true);
        let message = body("[Team] Кот: привет", "Кот", 1);
        let line = Line::new(Some(64), 7, "Кот", true, 1, 6, message);
        assert_eq!(line.text, "♥ \u{2007}7: Кот [6]: привет");
        let whisper = Line::new(Some(127), 3, "A", false, 3, 1, body("[←] A: hi", "A", 3));
        assert_eq!(whisper.text, "\u{2007}\u{2007}3: ← A: hi");
        assert_eq!(
            Line::new(None, -2, "", false, 0, 2, "echo").text,
            "— [2] echo"
        );
        assert_eq!(&line.text[line.body_start..], "привет");
        app.options.cl_message_friend = 0;
        assert!(visible(&app)[3]);
        app.hud.cl_show_chat_friends = 1;
        assert_eq!(visible(&app), [true, false, false, true, false, true]);
        app.hud.cl_show_chat_team_members_only = 1;
        assert_eq!(visible(&app), [true, false, false, false, false, true]);
        app.hud.cl_show_chat_friends = 0;
        assert_eq!(visible(&app), [true, false, true, false, false, true]);
    }
}
