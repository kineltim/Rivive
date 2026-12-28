use super::*;

// Font Awesome Free 6.7.2 Solid, distributed under the SIL Open Font License.
#[derive(Clone, Copy)]
pub(in crate::desktop) enum Icon {
    Home,
    News,
    Internet,
    Lan,
    Star,
    Demos,
    Editor,
    Settings,
    Power,
    Refresh,
    Connect,
    List,
    Info,
    Friends,
    Lock,
    Key,
    Finish,
    Play,
    Pause,
    Stop,
    Back,
    Forward,
    PreviousFrame,
    NextFrame,
    PreviousMarker,
    NextMarker,
    Slower,
    Faster,
    Dropdown,
    CutStart,
    Save,
    Camera,
    Keyboard,
    Close,
    Record,
}

impl Icon {
    pub(in crate::desktop) fn draw(self, c: &Canvas, p: Vec2, size: u16, color: Color) {
        use Icon::*;
        let glyph = match self {
            Home => "\u{f015}",
            News => "\u{f1ea}",
            Internet => "\u{f57d}",
            Lan => "\u{f6ff}",
            Star => "\u{f005}",
            Demos => "\u{e131}",
            Editor => "\u{f044}",
            Settings => "\u{f013}",
            Power => "\u{f011}",
            Refresh => "\u{f01e}",
            Connect => "\u{f2f6}",
            List => "\u{f0ca}",
            Info => "\u{f129}",
            Friends => "\u{f004}",
            Lock => "\u{f023}",
            Key => "\u{f084}",
            Finish => "\u{f11e}",
            Play => "\u{f04b}",
            Pause => "\u{f04c}",
            Stop => "\u{f04d}",
            Back => "\u{f04a}",
            Forward => "\u{f04e}",
            PreviousFrame => "\u{f048}",
            NextFrame => "\u{f051}",
            PreviousMarker => "\u{f049}",
            NextMarker => "\u{f050}",
            Slower => "\u{f078}",
            Faster => "\u{f077}",
            Dropdown => "\u{f13a}",
            CutStart => "\u{f2f5}",
            Save => "\u{f08e}",
            Camera => "\u{f030}",
            Keyboard => "\u{f11c}",
            Close => "\u{f00d}",
            Record => "\u{f03d}",
        };
        c.outlined(
            glyph,
            p.x - c.width(glyph, size) * 0.5,
            p.y + size as f32 * 0.375,
            size,
            color,
        );
    }
}

pub(in crate::desktop) fn icon(c: &Canvas, kind: Icon, p: Vec2) {
    kind.draw(c, p, 15, WHITE);
}
