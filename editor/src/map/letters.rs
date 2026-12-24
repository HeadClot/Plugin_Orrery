//! Letters for the map: the UI's own font, drawn once each into one texture.
//! (The engine's other graphics-card editors keep their letters the same way.)

use gpui::{Font, FontId, GlyphId, ShapedLine, SharedString, TextRun, Window};
use std::collections::HashMap;

/// Width and height of the texture.
pub const SIZE: u32 = 1024;
/// The size of all text on the map, in logical pixels.
const TEXT_PX: f32 = 12.0;
/// Names kept ready before starting over.
const MOST_LINES: usize = 10_000;

/// Where a letter is in the texture, and where it goes from the pen.
#[derive(Clone, Copy)]
pub struct Slot {
    pub texel: (u32, u32),
    pub size: (u32, u32),
    pub offset: (i32, i32),
}

/// A letter still to be copied to the texture.
pub struct Upload {
    pub texel: (u32, u32),
    pub size: (u32, u32),
    pub alpha: Vec<u8>,
}

/// Free room in the texture, handed out in rows.
#[derive(Default)]
struct Rows {
    x: u32,
    y: u32,
    height: u32,
}

impl Rows {
    /// `None` when the texture is full.
    fn place(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        if self.x + width + 1 > SIZE {
            self.y += self.height + 1;
            self.x = 0;
            self.height = 0;
        }
        if width + 1 > SIZE || self.y + height + 1 > SIZE {
            return None;
        }
        let at = (self.x, self.y);
        self.x += width + 1;
        self.height = self.height.max(height);
        Some(at)
    }
}

#[derive(Default)]
pub struct Letters {
    font: Option<Font>,
    /// Real pixels for one logical pixel.
    scale: f32,
    lines: HashMap<String, ShapedLine>,
    slots: HashMap<(FontId, GlyphId, u8), Option<Slot>>,
    rows: Rows,
    pub uploads: Vec<Upload>,
    /// The texture ran out of room: this frame misses some letters.
    pub full: bool,
}

impl Letters {
    /// Call while the window paints: only then is its text style the UI's.
    pub fn prepare(&mut self, window: &Window) {
        let (font, scale) = (window.text_style().font(), window.scale_factor());
        if self.font.as_ref() != Some(&font) || self.scale != scale {
            self.font = Some(font);
            self.scale = scale;
            self.lines.clear();
            self.forget();
        }
    }

    /// Forgets what is in the texture.
    pub fn forget(&mut self) {
        self.slots.clear();
        self.uploads.clear();
        self.rows = Rows::default();
        self.full = false;
    }

    pub fn width(&mut self, window: &Window, text: &str) -> f32 {
        self.line(window, text)
            .map_or(0.0, |line| f32::from(line.width))
    }

    fn line(&mut self, window: &Window, text: &str) -> Option<ShapedLine> {
        if let Some(line) = self.lines.get(text) {
            return Some(line.clone());
        }
        let shown: SharedString = text.replace(['\n', '\r'], " ").into();
        let run = TextRun {
            len: shown.len(),
            font: self.font.clone()?,
            color: gpui::black().into(),
            background_color: None,
            underline: None,
            strikethrough: None,
            letter_spacing: None,
        };
        let size = gpui::px(TEXT_PX);
        let system = window.text_system();
        let line = system.shape_line(shown, size, &[run], None);
        if self.lines.len() >= MOST_LINES {
            self.lines.clear();
        }
        self.lines.insert(text.to_owned(), line.clone());
        Some(line)
    }

    /// Hands every letter of `text` to `emit`, with its left top corner in real
    /// pixels. `x` is the left edge and `middle` the middle height, in logical
    /// pixels.
    pub fn place(
        &mut self,
        window: &Window,
        text: &str,
        (x, middle): (f32, f32),
        emit: &mut dyn FnMut([f32; 2], Slot),
    ) {
        let Some(line) = self.line(window, text) else {
            return;
        };
        let baseline = middle + (f32::from(line.ascent) - f32::from(line.descent)) / 2.0;
        for run in &line.runs {
            for glyph in run.glyphs.iter().filter(|glyph| !glyph.is_emoji) {
                // A whole pixel, and a step within it.
                let pen_x = (x + f32::from(glyph.position.x)) * self.scale;
                let pen_y = (baseline + f32::from(glyph.position.y)) * self.scale;
                let steps = f32::from(gpui::GLYPH_SUBPIXEL_STEPS);
                let step = ((pen_x - pen_x.floor()) * steps).floor() as u8;
                let Some(slot) = self.slot(window, run.font_id, glyph.id, step) else {
                    continue;
                };
                let corner = [
                    pen_x.floor() + slot.offset.0 as f32,
                    pen_y.floor() + slot.offset.1 as f32,
                ];
                emit(corner, slot);
            }
        }
    }

    fn slot(&mut self, window: &Window, font: FontId, glyph: GlyphId, step: u8) -> Option<Slot> {
        if let Some(slot) = self.slots.get(&(font, glyph, step)) {
            return *slot;
        }
        let system = window.text_system();
        let mask = system
            .glyph_coverage(font, glyph, gpui::px(TEXT_PX), self.scale, step)
            .ok()
            .flatten();
        let mut found = None;
        if let Some(mask) = mask {
            let size = (mask.size.width.0 as u32, mask.size.height.0 as u32);
            // Other than one byte a pixel, the copy to the texture would fail.
            if mask.alpha.len() == size.0 as usize * size.1 as usize {
                let Some(texel) = self.rows.place(size.0, size.1) else {
                    self.full = true;
                    return None;
                };
                self.uploads.push(Upload {
                    texel,
                    size,
                    alpha: mask.alpha,
                });
                found = Some(Slot {
                    texel,
                    size,
                    offset: (mask.offset.x.0, mask.offset.y.0),
                });
            }
        }
        self.slots.insert((font, glyph, step), found);
        found
    }
}
