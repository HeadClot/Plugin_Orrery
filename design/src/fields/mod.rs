//! Every value a designer can see and change, as one table. The inspector, edits
//! to several bodies at once and later the assistant tools all read it, so a new
//! property is one new row here (and its name and tooltip in the editor's
//! `locales/en.yml`).
//!
//! - `orbit`, `body`, `own`, `other`: the rows for bodies.
//! - `structure`: the rows for what is man-made, and the type name.
//! - `system`: the rows for the system itself.
//! - [`write`]: typing, dragging and setting a value.
//! - [`text`]: values that are lists, as text.

mod body;
mod jump;
mod orbit;
mod other;
mod own;
mod structure;
mod system;
mod text;
mod write;

pub use own::centre;
pub(crate) use structure::{floor_is_known, floor_m};
pub use structure::{height_km, length_m};

use crate::words;
use orrery_core::constants::{AU_KM, MAX_DISTANCE_KM};
use orrery_core::units::Quantity;
use orrery_core::{Body, BodyId, System};

pub use text::color as color_text;
pub(crate) use text::read_date;
pub(crate) use write::round_to;
pub use write::{write, Note, Problem, Typed};

/// Two numbers this close, compared with their size, are the same value.
const SAME: f64 = 1e-9;

/// The part of the inspector a field is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    /// The name, at the top.
    Identity,
    Orbit,
    Body,
    Spin,
    Look,
    /// The body's own model, material or object.
    Own,
    Game,
    /// The settings of the whole system.
    System,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// In the unit of the field's [`Quantity`].
    Number(f64),
    /// Text, a colour as `#rrggbb`, or one of the choices.
    Text(String),
    Flag(bool),
}

/// The unit a number is shown in: what is written behind it, and its size.
pub type Unit = (&'static str, f64);

/// How far one pixel of a drag on the label goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pull {
    /// A share of the value, so that planets and pebbles both feel right.
    Share,
    /// Always this much, in the unit that is shown.
    By(f64),
}

/// What a number may be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub least: f64,
    pub most: f64,
    /// `least` itself is not allowed.
    pub above: bool,
}

impl Range {
    pub const ANY: Self = Self::of(f64::NEG_INFINITY, f64::INFINITY);
    /// More than nothing.
    pub const POSITIVE: Self = Self {
        least: 0.0,
        most: f64::INFINITY,
        above: true,
    };
    pub const SHARE: Self = Self::of(0.0, 1.0);
    /// A size or a distance: more than nothing, and no farther than stays exact.
    pub const LENGTH: Self = Self {
        least: 0.0,
        most: MAX_DISTANCE_KM,
        above: true,
    };

    pub const fn of(least: f64, most: f64) -> Self {
        Self {
            least,
            most,
            above: false,
        }
    }

    pub fn holds(&self, value: f64) -> bool {
        value.is_finite()
            && value <= self.most
            && (value > self.least || (value == self.least && !self.above))
    }
}

/// How a number is typed, shown and dragged.
#[derive(Clone, Copy)]
pub struct Number {
    pub quantity: Quantity,
    unit: fn(f64) -> Unit,
    pub pull: Pull,
    range: fn(&Body) -> Range,
    /// An angle: 370 degrees is 10 degrees.
    wraps: bool,
    /// Has no parts, such as a number of rocks.
    whole: bool,
}

/// Which files of the project a field takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asset {
    /// The ground of a planet.
    Planet,
    Model,
    Material,
    /// A level or a class.
    Object,
    /// A sound file or sound graph.
    Sound,
}

/// How a value is changed.
#[derive(Clone, Copy)]
pub enum Control {
    Number(Number),
    /// One line of text.
    Line,
    /// Several lines of text.
    Lines,
    /// One of these.
    Choice(&'static [&'static str]),
    Flag,
    Color,
    /// The path of a file, picked from a list. Several stand on lines of their own.
    Asset(Asset),
}

/// Where a value is kept.
#[derive(Clone, Copy)]
enum Place {
    Body {
        read: fn(&System, &Body) -> Option<Value>,
        /// Changes a copy of the body; the system is as it was.
        write: fn(&System, &mut Body, Value) -> Result<(), Problem>,
    },
    System {
        read: fn(&System) -> Value,
        write: fn(&mut System, Value) -> Result<(), Problem>,
    },
}

/// Which game scale changes a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scale {
    Real,
    Size,
    Distance,
}

/// One value.
#[derive(Clone, Copy)]
pub struct Field {
    /// Its name in the locale file, as `Orrery.Field.<key>`.
    pub key: &'static str,
    pub group: Group,
    pub control: Control,
    place: Place,
    /// Whether a body has it.
    has: fn(&Body) -> bool,
    /// Does nothing at the moment, such as the direction of a tilt of 0.
    idle: fn(&Body) -> bool,
    /// Follows from other values now.
    worked_out: fn(&Body) -> bool,
    /// Goes back to the worked-out value.
    reset: Option<fn(&mut Body)>,
    scale: Scale,
    /// May be changed while the body is locked.
    pub free: bool,
}

impl PartialEq for Field {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl std::fmt::Debug for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Field({})", self.key)
    }
}

// The words the tables are written in.

const fn field(
    key: &'static str,
    group: Group,
    control: Control,
    read: fn(&System, &Body) -> Option<Value>,
    write: fn(&System, &mut Body, Value) -> Result<(), Problem>,
) -> Field {
    Field {
        key,
        group,
        control,
        place: Place::Body { read, write },
        has: |_| true,
        idle: |_| false,
        worked_out: |_| false,
        reset: None,
        scale: Scale::Real,
        free: false,
    }
}

const fn number(quantity: Quantity, unit: fn(f64) -> Unit) -> Number {
    Number {
        quantity,
        unit,
        pull: Pull::Share,
        range: |_| Range::ANY,
        wraps: false,
        whole: false,
    }
}

impl Number {
    const fn pulled(mut self, by: f64) -> Self {
        self.pull = Pull::By(by);
        self
    }

    const fn within(mut self, range: fn(&Body) -> Range) -> Self {
        self.range = range;
        self
    }

    const fn round_and_round(mut self) -> Self {
        self.wraps = true;
        self
    }

    const fn whole(mut self) -> Self {
        self.whole = true;
        self
    }

    /// The unit `value` is shown in.
    pub fn unit(&self, value: f64) -> Unit {
        (self.unit)(value)
    }
}

impl Field {
    const fn only(mut self, has: fn(&Body) -> bool) -> Self {
        self.has = has;
        self
    }

    const fn idle_when(mut self, idle: fn(&Body) -> bool) -> Self {
        self.idle = idle;
        self
    }

    const fn worked_out_when(mut self, worked_out: fn(&Body) -> bool) -> Self {
        self.worked_out = worked_out;
        self
    }

    const fn back_with(mut self, reset: fn(&mut Body)) -> Self {
        self.reset = Some(reset);
        self
    }

    const fn scaled(mut self, scale: Scale) -> Self {
        self.scale = scale;
        self
    }

    const fn free(mut self) -> Self {
        self.free = true;
        self
    }

    /// Belongs to a body, not to the system as a whole.
    pub fn is_of_body(&self) -> bool {
        matches!(self.place, Place::Body { .. })
    }

    /// Whether it can be locked against Generate.
    pub fn can_lock(&self) -> bool {
        self.is_of_body() && !self.free
    }

    /// Gives `to` this value of `from`, when it has one.
    pub(crate) fn copy(&self, system: &System, from: &Body, to: &mut Body) {
        if let Place::Body { read, write } = self.place {
            let value = read(system, from).filter(|_| (self.has)(from) && (self.has)(to));
            // A value that was allowed there is allowed here too.
            let _ = value.map(|value| write(system, to, value));
        }
    }
}

fn plain(_: f64) -> Unit {
    ("", 1.0)
}

fn degrees(_: f64) -> Unit {
    ("\u{b0}", 1.0)
}

fn km(_: f64) -> Unit {
    ("km", 1.0)
}

/// AU for planets, kilometres for moons.
fn far(km: f64) -> Unit {
    if km.abs() >= 0.02 * AU_KM {
        ("AU", AU_KM)
    } else {
        ("km", 1.0)
    }
}

/// The number in a value. Only numbers are written to number fields.
fn as_number(value: &Value) -> f64 {
    match value {
        Value::Number(number) => *number,
        _ => f64::NAN,
    }
}

fn into_text(value: Value) -> String {
    match value {
        Value::Text(text) => text,
        _ => String::new(),
    }
}

/// Every field, bodies first, in the order they are shown.
pub fn all() -> impl Iterator<Item = &'static Field> {
    let bodies = [
        other::NAME,
        structure::PLACE,
        orbit::FIELDS,
        structure::ORBIT,
        structure::FIELDS,
        body::FIELDS,
        own::FIELDS,
        other::FIELDS,
        jump::FIELDS,
    ];
    bodies.into_iter().chain([system::FIELDS]).flatten()
}

pub fn named(key: &str) -> Option<&'static Field> {
    all().find(|field| field.key == key)
}

/// What a row shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// The selected bodies differ.
    Mixed,
    /// There is no value, such as the orbit time round something without mass.
    Nothing,
    Is(Value),
}

/// One field of the selected bodies.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub field: &'static Field,
    pub shown: Shown,
    pub idle: bool,
    pub worked_out: bool,
    /// Can go back to the worked-out value.
    pub resets: bool,
    /// The value in the game, when that is another one.
    pub in_game: Option<f64>,
    /// Whether Generate leaves it as it is. Only when all bodies have it locked.
    pub locked: bool,
}

impl Row {
    /// The value as text, with its unit. Empty for none and for several.
    pub fn text(&self) -> String {
        match &self.shown {
            Shown::Is(value) => self.field.text(value),
            Shown::Mixed | Shown::Nothing => String::new(),
        }
    }
}

impl Field {
    /// A value as people read it.
    pub fn text(&self, value: &Value) -> String {
        match (value, &self.control) {
            (Value::Number(number), Control::Number(how)) => {
                let (label, size) = how.unit(*number);
                let shown = words::digits(number / size, if how.whole { 15 } else { 5 });
                match label {
                    "" => shown,
                    "\u{b0}" => shown + label,
                    _ => format!("{shown} {label}"),
                }
            }
            (Value::Text(text), _) => text.clone(),
            (Value::Number(number), _) => words::number(*number),
            (Value::Flag(_), _) => String::new(),
        }
    }

    fn read(&self, system: &System, body: Option<&Body>) -> Option<Value> {
        let value = match (self.place, body) {
            (Place::Body { read, .. }, Some(body)) => read(system, body),
            (Place::System { read, .. }, None) => Some(read(system)),
            _ => None,
        };
        value.filter(|value| !matches!(value, Value::Number(number) if !number.is_finite()))
    }

    fn row(&'static self, system: &System, bodies: &[&Body]) -> Row {
        let first = self.read(system, bodies.first().copied());
        let differs = |body: &&Body| !same(&self.read(system, Some(body)), &first);
        let shown = if bodies.iter().skip(1).any(differs) {
            Shown::Mixed
        } else {
            first.clone().map_or(Shown::Nothing, Shown::Is)
        };
        let scale = match self.scale {
            Scale::Real => 1.0,
            Scale::Size => system.size_scale,
            Scale::Distance => system.distance_scale,
        };
        let in_game = match &shown {
            Shown::Is(Value::Number(number)) if scale != 1.0 => Some(number * scale),
            _ => None,
        };
        let any = |is: fn(&Body) -> bool| bodies.iter().any(|body| is(body));
        let worked_out = !bodies.is_empty() && bodies.iter().all(|body| (self.worked_out)(body));
        Row {
            field: self,
            shown,
            idle: any(self.idle),
            worked_out,
            resets: self.reset.is_some() && !worked_out,
            in_game,
            locked: any(|_| true) && bodies.iter().all(|b| b.locked_values.contains(self.key)),
        }
    }
}

/// Locks a value of `ids` against Generate, or unlocks it.
pub fn lock(system: &mut System, ids: &[BodyId], field: &Field, on: bool) {
    for id in ids {
        if let Some(body) = system.bodies.get_mut(id).filter(|_| field.can_lock()) {
            if on {
                body.locked_values.insert(field.key.to_owned());
            } else {
                body.locked_values.remove(field.key);
            }
        }
    }
}

fn same(one: &Option<Value>, other: &Option<Value>) -> bool {
    match (one, other) {
        (Some(Value::Number(a)), Some(Value::Number(b))) => {
            (a - b).abs() <= SAME * a.abs().max(b.abs())
        }
        _ => one == other,
    }
}

/// What the inspector shows for these bodies: the fields all of them have. With
/// none it is the settings of the system.
pub fn rows(system: &System, ids: &[BodyId]) -> Vec<Row> {
    let bodies: Vec<&Body> = ids.iter().filter_map(|id| system.body(id)).collect();
    all()
        .filter(|field| match field.place {
            Place::Body { .. } => !bodies.is_empty() && bodies.iter().all(|body| (field.has)(body)),
            Place::System { .. } => bodies.is_empty(),
        })
        // Several bodies never share one name.
        .filter(|field| field.group != Group::Identity || bodies.len() == 1)
        // What stands on the ground has no orbit to set.
        .filter(|field| {
            field.group != Group::Orbit
                || structure::GROUND_KEYS.contains(&field.key)
                || bodies.iter().all(|body| body.ground().is_none())
        })
        .map(|field| field.row(system, &bodies))
        .collect()
}

#[cfg(test)]
mod tests;
