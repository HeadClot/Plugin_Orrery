//! Turns the shapes of a picture into what the shader reads.

use super::letters::Letters;
use glam::DVec2;
use gpui::Window;
use orrery_design::picture::{Name, Shape};

/// One shape, in real pixels. See `shader.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Instance {
    pub place: [f32; 4],
    pub color: [f32; 4],
    pub extra: [f32; 4],
}

const LINE: f32 = 0.0;
const LETTER: f32 = 1.0;
const BALL: f32 = 2.0;
const STAR: f32 = 3.0;
const GLOW: f32 = 4.0;
const RING: f32 = 5.0;
const DIAMOND: f32 = 6.0;
const SQUARE: f32 = 7.0;
const OVAL: f32 = 8.0;

/// Drawn round names, so that they can be read on top of lines.
const OUTLINE: [f32; 4] = [0.02, 0.027, 0.047, 0.8];

/// `scale` is how many real pixels a logical one has.
pub fn instance(shape: &Shape, scale: f32) -> Instance {
    let px = |logical: f64| logical as f32 * scale;
    let round = |at: DVec2, radius: f64| [px(at.x), px(at.y), px(radius), 0.0];
    let (place, color, extra) = match *shape {
        Shape::Line {
            from,
            to,
            width,
            color,
        } => (
            [px(from.x), px(from.y), px(to.x), px(to.y)],
            color,
            [LINE, px(width), 0.0, 0.0],
        ),
        Shape::Ball {
            at,
            radius,
            color,
            light,
        } => (
            round(at, radius),
            color,
            [BALL, light.x as f32, light.y as f32, 0.0],
        ),
        Shape::Star { at, radius, color } => (round(at, radius), color, [STAR, 0.0, 0.0, 0.0]),
        Shape::Glow { at, radius, color } => (round(at, radius), color, [GLOW, 0.0, 0.0, 0.0]),
        Shape::Ring {
            at,
            radius,
            width,
            color,
        } => (round(at, radius), color, [RING, px(width), 0.0, 0.0]),
        Shape::Diamond { at, radius, color } => {
            (round(at, radius), color, [DIAMOND, 0.0, 0.0, 0.0])
        }
        Shape::Square { at, radius, color } => (round(at, radius), color, [SQUARE, 0.0, 0.0, 0.0]),
        Shape::Oval {
            at,
            radius,
            inner,
            squash,
            color,
        } => (
            [px(at.x), px(at.y), px(radius), squash as f32],
            color,
            [OVAL, px(inner), 0.0, 0.0],
        ),
    };
    Instance {
        place,
        color,
        extra,
    }
}

/// Adds a name with a dark outline.
pub fn add_name(out: &mut Vec<Instance>, letters: &mut Letters, window: &Window, name: &Name) {
    let mut ink = Vec::new();
    let at = (name.at.x as f32, name.at.y as f32);
    letters.place(window, &name.text, at, &mut |[x, y], slot| {
        ink.push(Instance {
            place: [x, y, slot.size.0 as f32, slot.size.1 as f32],
            color: name.color,
            extra: [LETTER, slot.texel.0 as f32, slot.texel.1 as f32, 0.0],
        });
    });
    for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        out.extend(ink.iter().map(|letter| Instance {
            place: [
                letter.place[0] + x,
                letter.place[1] + y,
                letter.place[2],
                letter.place[3],
            ],
            color: OUTLINE,
            ..*letter
        }));
    }
    out.append(&mut ink);
}
