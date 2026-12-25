//! The shapes that come with the tool for stations and ships, as lists of simple
//! parts. The level makes meshes of them and the map draws them as signs, so both
//! show the same thing.
//!
//! Parts are given in a box from about -1 to 1. The front is -Z and the top is +Y.

use Axis::{X, Y, Z};
use Paint::{Dark, Hull, Lamp, Panel};

/// What a part is painted with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Paint {
    /// The body's own colour.
    Hull,
    Dark,
    /// Solar panels.
    Panel,
    /// Shines by itself.
    Lamp,
}

impl Paint {
    pub const ALL: [Self; 4] = [Self::Hull, Self::Dark, Self::Panel, Self::Lamp];

    /// Its colour on a structure whose own colour is `own`.
    pub fn color(self, own: [f32; 3]) -> [f32; 3] {
        match self {
            Self::Hull => own,
            Self::Dark => [0.39, 0.45, 0.55],
            Self::Panel => [0.23, 0.51, 0.96],
            Self::Lamp => [0.98, 0.75, 0.14],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// Its width, height and length.
    Block([f64; 3]),
    /// Along an axis. The two radii differ for a cone or a dish: `start` is the end
    /// towards the minus side.
    Tube {
        along: Axis,
        start: f64,
        end: f64,
        length: f64,
    },
    /// A ring round an axis: from its middle to the middle of its edge, and half the
    /// thickness of that edge.
    Hoop { round: Axis, radius: f64, edge: f64 },
}

/// One part of a shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub form: Form,
    pub at: [f64; 3],
    /// Degrees about X, for what is bent or broken.
    pub tilt_deg: f64,
    pub paint: Paint,
}

/// The side from which a sign shows a shape best.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// From its left, with the front to the right.
    Left,
    Front,
    Top,
}

#[derive(Clone, Copy, Debug)]
pub struct Craft {
    /// Its name in the file.
    pub key: &'static str,
    /// How long its longest side is, in metres, unless the designer says otherwise.
    pub made_m: f64,
    pub side: Side,
    pub parts: &'static [Part],
}

const fn block(size: [f64; 3], at: [f64; 3], paint: Paint) -> Part {
    part(Form::Block(size), at, paint)
}

const fn part(form: Form, at: [f64; 3], paint: Paint) -> Part {
    Part {
        form,
        at,
        tilt_deg: 0.0,
        paint,
    }
}

const fn tube(along: Axis, radius: f64, length: f64, at: [f64; 3], paint: Paint) -> Part {
    cone(along, [radius, radius], length, at, paint)
}

const fn cone(along: Axis, radii: [f64; 2], length: f64, at: [f64; 3], paint: Paint) -> Part {
    let form = Form::Tube {
        along,
        start: radii[0],
        end: radii[1],
        length,
    };
    part(form, at, paint)
}

const fn hoop(round: Axis, radius: f64, edge: f64, paint: Paint) -> Part {
    let form = Form::Hoop {
        round,
        radius,
        edge,
    };
    part(form, [0.0; 3], paint)
}

impl Part {
    const fn tilted(mut self, degrees: f64) -> Self {
        self.tilt_deg = degrees;
        self
    }
}

/// Every shape. The last one stands in for a look that is missing.
pub static ALL: &[Craft] = &[
    Craft {
        key: "station",
        made_m: 320.0,
        side: Side::Front,
        parts: &[
            block([2.0, 0.1, 0.1], [0.0; 3], Dark),
            block([0.2, 1.3, 0.03], [-0.88, 0.0, 0.0], Panel),
            block([0.2, 1.3, 0.03], [-0.56, 0.0, 0.0], Panel),
            block([0.2, 1.3, 0.03], [0.56, 0.0, 0.0], Panel),
            block([0.2, 1.3, 0.03], [0.88, 0.0, 0.0], Panel),
            tube(Z, 0.19, 1.1, [0.0; 3], Hull),
            tube(X, 0.15, 0.6, [0.0, 0.0, 0.3], Hull),
            tube(Y, 0.1, 0.8, [0.0, 0.1, -0.2], Hull),
            tube(Z, 0.08, 0.08, [0.0, 0.0, -0.58], Lamp),
        ],
    },
    Craft {
        key: "ring",
        made_m: 800.0,
        side: Side::Top,
        parts: &[
            hoop(Y, 0.86, 0.12, Hull),
            hoop(Y, 0.97, 0.03, Lamp),
            block([1.7, 0.07, 0.07], [0.0; 3], Dark),
            block([0.07, 0.07, 1.7], [0.0; 3], Dark),
            tube(Y, 0.2, 0.6, [0.0; 3], Hull),
            cone(Y, [0.2, 0.08], 0.12, [0.0, 0.36, 0.0], Dark),
        ],
    },
    Craft {
        key: "satellite",
        made_m: 12.0,
        side: Side::Top,
        parts: &[
            block([0.44, 0.44, 0.54], [0.0; 3], Hull),
            block([0.3, 0.05, 0.05], [-0.33, 0.0, 0.0], Dark),
            block([0.3, 0.05, 0.05], [0.33, 0.0, 0.0], Dark),
            block([0.55, 0.03, 0.4], [-0.72, 0.0, 0.0], Panel),
            block([0.55, 0.03, 0.4], [0.72, 0.0, 0.0], Panel),
            cone(Z, [0.3, 0.08], 0.16, [0.0, 0.0, -0.38], Hull),
            tube(Z, 0.03, 0.2, [0.0, 0.0, -0.5], Lamp),
        ],
    },
    Craft {
        key: "relay",
        made_m: 40.0,
        side: Side::Left,
        parts: &[
            cone(Z, [0.8, 0.15], 0.35, [0.0, 0.0, -0.6], Hull),
            tube(Z, 0.05, 1.5, [0.0, 0.0, 0.0], Dark),
            tube(Z, 0.09, 0.1, [0.0, 0.0, -0.95], Lamp),
            block([0.4, 0.4, 0.4], [0.0, 0.0, 0.4], Hull),
            block([1.6, 0.03, 0.35], [0.0, 0.0, 0.75], Panel),
        ],
    },
    Craft {
        key: "telescope",
        made_m: 25.0,
        side: Side::Top,
        parts: &[
            tube(Z, 0.27, 1.6, [0.0, 0.0, 0.1], Hull),
            tube(Z, 0.32, 0.14, [0.0, 0.0, -0.72], Dark),
            block([0.4, 0.03, 0.95], [-0.52, 0.0, 0.2], Panel),
            block([0.4, 0.03, 0.95], [0.52, 0.0, 0.2], Panel),
            block([0.3, 0.05, 0.5], [0.0, 0.42, -0.9], Dark).tilted(35.0),
            block([0.06, 0.06, 0.3], [0.0, 0.28, 0.4], Lamp),
        ],
    },
    Craft {
        key: "shipyard",
        made_m: 600.0,
        side: Side::Left,
        parts: &[
            block([0.9, 0.12, 2.0], [0.0, 0.62, 0.0], Hull),
            block([0.9, 0.12, 2.0], [0.0, -0.62, 0.0], Hull),
            block([0.08, 1.2, 0.08], [0.4, 0.0, 0.9], Dark),
            block([0.08, 1.2, 0.08], [0.4, 0.0, 0.3], Dark),
            block([0.08, 1.2, 0.08], [0.4, 0.0, -0.3], Dark),
            block([0.08, 1.2, 0.08], [0.4, 0.0, -0.9], Dark),
            block([0.08, 1.2, 0.08], [-0.4, 0.0, 0.9], Dark),
            block([0.08, 1.2, 0.08], [-0.4, 0.0, -0.9], Dark),
            tube(Z, 0.22, 0.8, [0.0, 0.0, 0.2], Panel),
            cone(Z, [0.05, 0.22], 0.4, [0.0, 0.0, -0.4], Panel),
            block([0.7, 0.05, 0.1], [0.0, 0.53, 0.5], Lamp),
            block([0.7, 0.05, 0.1], [0.0, 0.53, 0.0], Lamp),
            block([0.7, 0.05, 0.1], [0.0, 0.53, -0.5], Lamp),
        ],
    },
    Craft {
        key: "gate",
        made_m: 1500.0,
        side: Side::Front,
        parts: &[
            hoop(Z, 0.8, 0.1, Dark),
            hoop(Z, 0.68, 0.025, Lamp),
            block([0.26, 0.26, 0.4], [0.87, 0.0, 0.0], Hull),
            block([0.26, 0.26, 0.4], [-0.87, 0.0, 0.0], Hull),
            block([0.26, 0.26, 0.4], [0.435, 0.753, 0.0], Hull),
            block([0.26, 0.26, 0.4], [-0.435, 0.753, 0.0], Hull),
            block([0.26, 0.26, 0.4], [0.435, -0.753, 0.0], Hull),
            block([0.26, 0.26, 0.4], [-0.435, -0.753, 0.0], Hull),
        ],
    },
    Craft {
        key: "platform",
        made_m: 220.0,
        side: Side::Left,
        parts: &[
            block([1.2, 0.16, 1.9], [0.0; 3], Hull),
            block([0.6, 0.5, 0.45], [0.2, 0.33, 0.55], Dark),
            block([0.5, 0.3, 0.6], [-0.2, 0.23, -0.35], Hull),
            tube(Y, 0.05, 0.9, [0.4, 0.5, -0.6], Dark),
            block([0.1, 0.9, 0.1], [0.45, -0.5, 0.75], Dark),
            block([0.1, 0.9, 0.1], [-0.45, -0.5, 0.75], Dark),
            block([0.1, 0.9, 0.1], [0.45, -0.5, -0.75], Dark),
            block([0.1, 0.9, 0.1], [-0.45, -0.5, -0.75], Dark),
            tube(Y, 0.12, 0.7, [0.0, -0.4, 0.0], Hull),
            cone(Y, [0.03, 0.15], 0.25, [0.0, -0.87, 0.0], Lamp),
        ],
    },
    Craft {
        key: "derelict",
        made_m: 180.0,
        side: Side::Left,
        parts: &[
            block([0.4, 0.44, 0.8], [0.0, 0.0, 0.55], Hull),
            cone(Z, [0.16, 0.24], 0.2, [0.0, 0.0, 0.97], Dark),
            block([0.3, 0.3, 0.3], [0.05, 0.05, 0.05], Dark).tilted(20.0),
            block([0.36, 0.38, 0.5], [0.1, 0.12, -0.4], Hull).tilted(24.0),
            cone(Z, [0.05, 0.2], 0.4, [0.12, 0.3, -0.82], Hull).tilted(24.0),
            block([0.7, 0.04, 0.3], [-0.4, -0.05, 0.6], Panel).tilted(-30.0),
            block([0.1, 0.08, 0.14], [-0.2, 0.42, -0.05], Dark).tilted(50.0),
            block([0.08, 0.1, 0.08], [0.2, -0.4, -0.15], Dark).tilted(15.0),
        ],
    },
    Craft {
        key: "base",
        made_m: 240.0,
        side: Side::Left,
        parts: &[
            tube(Y, 1.0, 0.1, [0.0, 0.05, 0.0], Dark),
            cone(Y, [0.42, 0.34], 0.25, [0.1, 0.225, 0.45], Hull),
            cone(Y, [0.34, 0.12], 0.17, [0.1, 0.435, 0.45], Hull),
            cone(Y, [0.52, 0.42], 0.3, [-0.1, 0.25, -0.35], Hull),
            cone(Y, [0.42, 0.15], 0.21, [-0.1, 0.505, -0.35], Hull),
            tube(Y, 0.03, 1.0, [0.55, 0.6, 0.1], Dark),
            tube(Y, 0.06, 0.08, [0.55, 1.12, 0.1], Lamp),
            block([0.3, 0.12, 0.1], [0.1, 0.16, 0.88], Lamp),
            block([0.5, 0.03, 0.7], [-0.68, 0.3, 0.3], Panel).tilted(25.0),
        ],
    },
    Craft {
        key: "box",
        made_m: 100.0,
        side: Side::Left,
        parts: &[
            block([1.7, 1.7, 1.7], [0.0; 3], Hull),
            block([0.8, 0.8, 0.12], [0.0, 0.0, -0.88], Dark),
        ],
    },
];

/// The shape called `key`, or the plain box when there is none.
pub fn named(key: &str) -> &'static Craft {
    let found = ALL.iter().find(|craft| craft.key == key.trim());
    found.unwrap_or(&ALL[ALL.len() - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_has_its_own_name_and_an_unknown_one_is_the_box() {
        for (at, craft) in ALL.iter().enumerate() {
            assert!(ALL[..at].iter().all(|other| other.key != craft.key));
            assert_eq!(named(craft.key).key, craft.key);
            assert!(craft.made_m > 0.0 && !craft.parts.is_empty());
        }
        assert_eq!(named("nothing like it").key, "box");
    }
}
