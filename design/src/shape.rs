//! The plain shapes, names and places a picture of the map is made of.

use glam::DVec2;
use orrery_core::BodyId;

/// Red, green, blue and how solid, from 0 to 1, as screens show them.
pub type Color = [f32; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Line {
        from: DVec2,
        to: DVec2,
        width: f64,
        color: Color,
    },
    /// A ball lit from the direction `light` points to. Zero lights all of it.
    Ball {
        at: DVec2,
        radius: f64,
        color: Color,
        light: DVec2,
    },
    /// A star: white in the middle, with a glow round it.
    Star {
        at: DVec2,
        radius: f64,
        color: Color,
    },
    /// Soft light without an edge.
    Glow {
        at: DVec2,
        radius: f64,
        color: Color,
    },
    /// The line of a circle that lies flat on the screen.
    Ring {
        at: DVec2,
        radius: f64,
        width: f64,
        color: Color,
    },
    Diamond {
        at: DVec2,
        radius: f64,
        color: Color,
    },
    /// A square with sides twice `radius` long.
    Square {
        at: DVec2,
        radius: f64,
        color: Color,
    },
    /// A flat disc seen from the side: `squash` is its height over its width. It has
    /// a hole as big as `inner`, which may be 0.
    Oval {
        at: DVec2,
        radius: f64,
        inner: f64,
        squash: f64,
        color: Color,
    },
}

/// How a line is drawn.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stroke {
    pub width: f64,
    pub color: Color,
    pub dashed: bool,
}

impl Stroke {
    pub fn solid(width: f64, color: Color) -> Self {
        Self {
            width,
            color,
            dashed: false,
        }
    }

    pub fn dashed(width: f64, color: Color) -> Self {
        Self {
            width,
            color,
            dashed: true,
        }
    }
}

/// Text with its left edge and middle height at `at`.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub at: DVec2,
    pub text: String,
    pub color: Color,
}

/// A place that can be clicked.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub id: BodyId,
    pub at: DVec2,
    pub radius: f64,
}

/// Cuts the pieces of one line into dashes that go on from piece to piece.
#[derive(Default)]
pub(crate) struct Dashes {
    /// How far along the current dash and its gap the line is.
    along: f64,
}

impl Dashes {
    const DASH: f64 = 6.0;
    const BOTH: f64 = 11.0;

    pub fn add(&mut self, from: DVec2, to: DVec2, emit: &mut dyn FnMut(DVec2, DVec2)) {
        let length = from.distance(to);
        let ahead = (to - from) / length.max(f64::MIN_POSITIVE);
        let mut done = 0.0;
        while done < length {
            let inside = self.along < Self::DASH;
            let end = if inside { Self::DASH } else { Self::BOTH };
            let next = (done + end - self.along).min(length);
            if inside {
                emit(from + ahead * done, from + ahead * next);
            }
            self.along += next - done;
            if self.along >= Self::BOTH - 1e-9 {
                self.along = 0.0;
            } else if (self.along - Self::DASH).abs() < 1e-9 {
                self.along = Self::DASH;
            }
            done = next.max(done + 1e-9);
        }
    }
}
