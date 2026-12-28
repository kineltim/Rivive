//! Country codes are DDNet's numeric identifiers, including subdivisions.
//! Use one atlas so drawing a grid of flags never loads textures per frame.
use super::{ui::center, *};
use anyhow::ensure;
use std::collections::BTreeMap;

const COLUMNS: usize = 8;
const ROW: f32 = 60.;
const VIEW: f32 = 4. * ROW;
const MARGIN: f32 = 6.;
const TILE_W: usize = 128;
const TILE_H: usize = 64;

struct Index {
    names: BTreeMap<&'static str, i32>,
    slots: BTreeMap<i32, usize>,
}
impl Index {
    fn load() -> Result<Self> {
        let mut names = BTreeMap::new();
        let mut slots = BTreeMap::new();
        let mut lines = include_str!("../../assets/countryflags/index.txt")
            .lines()
            .filter(|s| !s.is_empty() && !s.starts_with('#'));
        while let Some(name) = lines.next() {
            let code = lines
                .next()
                .and_then(|s| s.strip_prefix("== "))
                .context("missing country code")?
                .parse::<i32>()?;
            let slot = assets::COUNTRYFLAGS
                .binary_search_by_key(&name, |a| a.0)
                .map_err(|_| anyhow::anyhow!("missing flag {name}"))?;
            ensure!(
                (-1..=999).contains(&code) && (code == -1) == (name == "default"),
                "invalid country {name}"
            );
            ensure!(
                names.insert(name, code).is_none() && slots.insert(code, slot).is_none(),
                "duplicate flag {name}"
            );
        }
        ensure!(
            slots.contains_key(&-1) && slots.len() == assets::COUNTRYFLAGS.len(),
            "incomplete flag index"
        );
        Ok(Self { names, slots })
    }
    fn slot(&self, code: i32) -> usize {
        self.slots.get(&code).copied().unwrap_or(self.slots[&-1])
    }
    fn matching(&self, query: &str) -> impl Iterator<Item = (&'static str, i32)> {
        let query = query.trim().to_ascii_uppercase();
        let number = query.parse::<i32>().ok();
        self.names.iter().filter_map(move |(&name, &code)| {
            (query.is_empty() || name.to_ascii_uppercase().contains(&query) || Some(code) == number)
                .then_some((name, code))
        })
    }
}
pub(super) struct Flags {
    index: Index,
    atlas: Texture,
}
impl Flags {
    pub(super) fn load(c: &Canvas) -> Result<Self> {
        let index = Index::load()?;
        let width = (TILE_W * 16) as u32;
        let height = (TILE_H * assets::COUNTRYFLAGS.len().div_ceil(16)) as u32;
        let mut atlas = image::RgbaImage::new(width, height);
        for (i, (_, bytes)) in assets::COUNTRYFLAGS.iter().enumerate() {
            let pixels =
                image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?.into_rgba8();
            ensure!(
                pixels.dimensions() == (TILE_W as u32, TILE_H as u32),
                "unexpected flag size"
            );
            image::imageops::replace(
                &mut atlas,
                &pixels,
                ((i % 16) * TILE_W) as i64,
                ((i / 16) * TILE_H) as i64,
            );
        }
        Ok(Self {
            index,
            atlas: c.gpu.texture(width, height, Some(&atlas), false),
        })
    }
    pub(super) fn code(&self, name: &str) -> Option<i32> {
        self.index.names.get(name).copied()
    }
    pub(super) fn matching(&self, query: &str) -> impl Iterator<Item = (&'static str, i32)> {
        self.index.matching(query)
    }
    pub(super) fn draw(&self, c: &Canvas, code: i32, center: Vec2, width: f32) {
        self.draw_alpha(c, code, center, width, 1.);
    }
    pub(super) fn draw_alpha(&self, c: &Canvas, code: i32, center: Vec2, width: f32, alpha: f32) {
        let i = self.index.slot(code);
        let src = Rect::new(
            ((i % 16) * TILE_W) as f32 + 0.5,
            ((i / 16) * TILE_H) as f32 + 0.5,
            TILE_W as f32 - 1.,
            TILE_H as f32 - 1.,
        );
        c.sprite(
            &self.atlas,
            src,
            center,
            vec2(width, width * 0.5),
            0.,
            false,
            WHITE.with_alpha(alpha),
        );
    }
}

pub(super) struct Picker {
    selection: usize,
    scroll: scroll::Region,
    anchor: Vec2,
    pressed: Option<usize>,
    outside: bool,
}
impl Picker {
    pub(super) fn browser(flags: &Flags, code: i32, flag: Rect) -> Self {
        Self::new(&flags.index, code, vec2(flag.x, flag.y + flag.h))
    }
    fn new(index: &Index, code: i32, anchor: Vec2) -> Self {
        // The atlas and the C++ list both use country code string order.
        let selection = index.slot(code);
        let mut scroll = scroll::Region::default();
        scroll.reveal((selection / COLUMNS) as f32 * ROW, ROW, VIEW);
        Self {
            selection,
            scroll,
            anchor,
            pressed: None,
            outside: false,
        }
    }
    fn bounds(&self, half_width: f32) -> Rect {
        // DoPopupMenu opens left/up if the popup would run off the screen.
        let w = 588.;
        let h = VIEW + MARGIN * 2.;
        let place = |start: f32, size: f32, min: f32, max: f32| {
            if start + size > max - MARGIN {
                (start - size).min(max - size - MARGIN)
            } else {
                start
            }
            .max(min + MARGIN)
        };
        Rect::new(
            place(self.anchor.x, w, 512. - half_width, 512. + half_width),
            place(self.anchor.y, h, 0., 720.),
            w,
            h,
        )
    }
    fn navigate(&mut self, keys: &Keys) {
        let key = |k| {
            keys.pressed(k)
                && !keys.ctrl_pressed(k)
                && !keys.shift_pressed(k)
                && !keys.alt_pressed(k)
        };
        let last = assets::COUNTRYFLAGS.len() - 1;
        let rows = isize::from(key(KeyCode::ArrowDown)) - isize::from(key(KeyCode::ArrowUp))
            + scroll::page_step(keys) as isize;
        let delta = isize::from(key(KeyCode::ArrowRight)) - isize::from(key(KeyCode::ArrowLeft))
            + rows * COLUMNS as isize;
        if key(KeyCode::Home) {
            self.selection = 0;
        } else if key(KeyCode::End) {
            self.selection = last;
        } else if delta != 0 {
            self.selection = self.selection.saturating_add_signed(delta).min(last);
        } else {
            return;
        }
        self.scroll
            .reveal((self.selection / COLUMNS) as f32 * ROW, ROW, VIEW);
    }
    pub(super) fn show(&mut self, app: &mut App, renderer: &Renderer, m: Vec2) -> bool {
        let k = &app.keys;
        let c = &renderer.canvas;
        let frame = self.bounds((360. * c.size.x / c.size.y).max(512.));
        if k.clicked() {
            self.outside = !frame.contains(m);
        }
        if k.pressed(KeyCode::Escape)
            || (!k.left_down() && std::mem::take(&mut self.outside) && !frame.contains(m))
        {
            return false;
        }
        self.navigate(k);
        let inset =
            |d: f32| Rect::new(frame.x + d, frame.y + d, frame.w - 2. * d, frame.h - 2. * d);
        c.rounded(frame, 3.6, Color([0.5, 0.5, 0.5, 0.75]));
        c.rounded(inset(1.2), 3.6, BLACK.with_alpha(0.75));
        let mut grid = inset(MARGIN);
        let items = &renderer.flags.index.names;
        let total = items.len().div_ceil(COLUMNS) as f32 * ROW;
        let offset = self.scroll.list(c, k, m, &mut grid, total, ROW);
        let w = grid.w / COLUMNS as f32;
        let mut hovered = None;
        c.menu_clip(Some(grid));
        for (i, (&name, &code)) in items.iter().enumerate() {
            let y = grid.y + (i / COLUMNS) as f32 * ROW - offset;
            if y + ROW <= grid.y || y >= grid.y + grid.h {
                continue;
            }
            let rect = Rect::new(grid.x + (i % COLUMNS) as f32 * w, y, w, ROW);
            if i == self.selection {
                c.rounded(rect, 6., WHITE.with_alpha(0.5));
            }
            if grid.contains(m) && rect.contains(m) {
                hovered = Some(i);
                if offset == self.scroll.offset {
                    c.rounded(rect, 6., WHITE.with_alpha(0.33));
                }
            }
            let x = rect.x + w / 2.;
            renderer.flags.draw(c, code, vec2(x, y + 22.8), 67.2);
            center(c, name, x, y + 52., 12, WHITE);
        }
        c.menu_clip(None);
        if k.clicked() {
            self.pressed = hovered;
        }
        let chosen = if k.enter() {
            Some(self.selection)
        } else if !k.left_down() {
            self.pressed.take().filter(|i| Some(*i) == hovered)
        } else {
            None
        };
        if let Some(i) = chosen {
            app.browser.filters.br_filter_country_index = *items.values().nth(i).unwrap();
            app.browser.filters.br_filter_country = true;
            app.browser.search();
            return false;
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_flag_index_and_search() -> Result<()> {
        let index = Index::load()?;
        assert_eq!(index.slots.len(), 251);
        for (code, name) in [
            (-1, "default"),
            (643, "RU"),
            (804, "UA"),
            (901, "GB-ENG"),
            (905, "EU"),
            (999, "default"),
        ] {
            assert_eq!(assets::COUNTRYFLAGS[index.slot(code)].0, name);
        }
        assert_eq!(index.matching("643").collect::<Vec<_>>(), [("RU", 643)]);
        assert_eq!(index.matching("gb-").count(), 4);
        assert_eq!(index.matching("").last(), Some(("default", -1)));
        assert_eq!(index.matching("zzzzz").count(), 0);
        for (i, (_, code)) in index.matching("").enumerate() {
            assert_eq!(index.slot(code), i);
        }
        Ok(())
    }
    #[test]
    fn browser_popup_reveals_current_flag_and_tracks_keyboard_selection() -> Result<()> {
        let index = Index::load()?;
        let mut p = Picker::new(&index, -1, vec2(1000., 436.));
        let frame = p.bounds(576.);
        assert_eq!(
            (frame.x, frame.y, frame.w, frame.h),
            (412., 436., 588., 252.)
        );
        assert_eq!(p.scroll.offset, 28. * ROW);
        let mut k = Keys::new(vec2(1280., 800.));
        for (key, selected, first_row) in [
            (KeyCode::Home, 0, 0),
            (KeyCode::ArrowRight, 1, 0),
            (KeyCode::PageDown, 33, 1),
            (KeyCode::ArrowDown, 41, 2),
            (KeyCode::End, 250, 28),
        ] {
            k.press(key, false, None);
            p.navigate(&k);
            assert_eq!(
                (p.selection, p.scroll.offset),
                (selected, first_row as f32 * ROW)
            );
            k.reset();
        }
        p.anchor = vec2(14., 700.);
        let frame = p.bounds(512.);
        assert_eq!((frame.x, frame.y), (14., 448.));
        Ok(())
    }
}
