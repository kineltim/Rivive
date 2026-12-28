use super::*;
use std::sync::OnceLock;

const EN: &str = include_str!("../../../assets/news/en.txt");
const RU: &str = include_str!("../../../assets/news/ru.txt");

pub(in crate::desktop) fn revision() -> u64 {
    static REVISION: OnceLock<u64> = OnceLock::new();
    *REVISION.get_or_init(|| (u64::from(flate2_crc(EN)) << 32) | u64::from(flate2_crc(RU)))
}
fn flate2_crc(s: &str) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(s.as_bytes());
    crc.sum()
}

pub(super) fn show(c: &Canvas, app: &mut App) {
    app.options.ui_unread_news = 0;
    let k = &app.keys;
    if k.pressed(KeyCode::Escape) {
        app.news_scroll = None;
        return;
    }
    let edge = (360. * c.size.x / c.size.y).max(512.) - 12.;
    c.rounded(
        Rect::new(512. - edge, 40., edge * 2., 668.),
        12.,
        BLACK.with_alpha(0.5),
    );
    let content = if app.locale.is_russian() { RU } else { EN };
    let mut rows = Vec::new();
    let mut y = 0.;
    for line in content.lines() {
        let heading = line.strip_prefix('|').and_then(|s| s.strip_suffix('|'));
        let (size, h) = if heading.is_some() {
            (24, 36.)
        } else {
            (18, 24.)
        };
        if line.is_empty() {
            y += 12.;
            continue;
        }
        for s in chat::wrap(heading.unwrap_or(line), edge * 2. - 36., |s| {
            c.width(s, size)
        }) {
            rows.push((y, h, size, s));
            y += h;
        }
    }
    let scroll = app.news_scroll.get_or_insert(0);
    let max = (y - 644f32).max(0.).ceil() as usize;
    let step = |a, b| isize::from(k.pressed(a)) - isize::from(k.pressed(b));
    *scroll = scroll
        .saturating_add_signed(
            step(KeyCode::ArrowDown, KeyCode::ArrowUp) * 24
                + step(KeyCode::PageDown, KeyCode::PageUp) * 600
                - (k.wheel * 72.) as isize,
        )
        .min(max);
    if k.pressed(KeyCode::Home) {
        *scroll = 0;
    }
    if k.pressed(KeyCode::End) {
        *scroll = max;
    }
    for (y, h, size, s) in rows {
        let top = 52. + y - *scroll as f32;
        if top >= 48. && top + h <= 702. {
            c.outlined(
                s,
                512. - edge + 18.,
                top + h * 0.5 + f32::from(size) * 0.36,
                size,
                WHITE,
            );
        }
    }
}
