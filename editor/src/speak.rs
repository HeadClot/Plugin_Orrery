//! What the tab says, in the designer's language.

use orrery_core::constants::SECONDS_PER_DAY;
use orrery_core::{Body, Kind, System};
use orrery_design::chart::Reach;
use orrery_design::edits::parent::Refusal;
use orrery_design::edits::{Change, What};
use orrery_design::fields::height_km;
use orrery_design::grab::{Handle, Line, Snapped};
use orrery_design::{words, Hit};
use plugin_editor_api::UndoEntry;
use rust_i18n::t;

/// One step in the undo history.
pub(crate) struct Step(pub Change);

impl UndoEntry for Step {
    fn label(&self) -> String {
        let name = self.0.name.as_str();
        match self.0.what {
            What::Add => t!("Orrery.Undo.Add", name = name),
            What::Move => t!("Orrery.Undo.Move", name = name),
            What::Reshape => t!("Orrery.Undo.Reshape", name = name),
            What::Tilt => t!("Orrery.Undo.Tilt", name = name),
            What::Turn => t!("Orrery.Undo.Turn", name = name),
            What::Duplicate => t!("Orrery.Undo.Duplicate", name = name),
            What::Paste => t!("Orrery.Undo.Paste", name = name),
            What::Delete => t!("Orrery.Undo.Delete", name = name),
            What::Reparent => t!("Orrery.Undo.Reparent", name = name),
            What::Fill => t!("Orrery.Undo.Fill", name = name),
            What::Pair => t!("Orrery.Undo.Pair", name = name),
            What::Build => t!("Orrery.Undo.Build", name = name),
            What::Lock => t!("Orrery.Undo.Lock", name = name),
            What::Hide => t!("Orrery.Undo.Hide", name = name),
            What::OwnValue => t!("Orrery.Undo.OwnValue", name = name),
            What::Repair => t!("Orrery.Undo.Repair", name = name),
            What::Intend => t!("Orrery.Undo.Intend", name = name),
            What::Generate => t!("Orrery.Undo.Generate", name = name),
            What::Assist => t!("Orrery.Undo.Assist", name = name),
            What::LockValue => t!("Orrery.Undo.LockValue", name = name),
            What::Centre => t!("Orrery.Undo.Centre", name = name),
            What::Value(key) => t!("Orrery.Undo.Value", value = field(key), name = name),
            What::Jump => t!("Orrery.Undo.Jump", name = name),
            What::Start => t!("Orrery.Undo.Start", name = name),
            What::Simple(key) => t!("Orrery.Undo.Value", value = simple(key), name = name),
            What::Load => t!("Orrery.Undo.Load", name = name),
            What::Restore => t!("Orrery.Undo.Restore", name = name),
        }
        .to_string()
    }

    fn merge(&mut self, next: &Self) -> bool {
        self.0.absorb(&next.0)
    }
}

/// The name of a field, from the key it has in the table of fields.
pub(crate) fn field(key: &str) -> String {
    let key = format!("Orrery.Field.{key}");
    t!(&key).to_string()
}

/// One of the simple choices.
pub(crate) fn simple(key: &str) -> String {
    let key = format!("Orrery.Simple.{key}");
    t!(&key).to_string()
}

/// What a field does.
pub(crate) fn about_field(key: &str) -> String {
    let key = format!("Orrery.About.{key}");
    t!(&key).to_string()
}

/// One of the choices of a field, such as a kind of ground.
pub(crate) fn choice(choice: &str) -> String {
    let key = format!("Orrery.Choice.{choice}");
    t!(&key).to_string()
}

pub(crate) fn kind(kind: &Kind) -> String {
    match kind {
        Kind::Star => t!("Orrery.Kind.Star"),
        Kind::Planet => t!("Orrery.Kind.Planet"),
        Kind::Moon => t!("Orrery.Kind.Moon"),
        Kind::Asteroid => t!("Orrery.Kind.Asteroid"),
        Kind::Comet => t!("Orrery.Kind.Comet"),
        Kind::Field => t!("Orrery.Kind.Field"),
        Kind::Marker => t!("Orrery.Kind.Marker"),
        Kind::Cloud => t!("Orrery.Kind.Cloud"),
        Kind::Barycentre => t!("Orrery.Kind.Barycentre"),
        Kind::Structure => t!("Orrery.Kind.Structure"),
        // From a newer version.
        other => return other.as_str().to_owned(),
    }
    .to_string()
}

/// What a body is: the designer's own word for it, or else its kind.
pub(crate) fn kind_of(body: &Body) -> String {
    let own = body.type_name.as_deref().map(str::trim);
    let own = own.filter(|own| !own.is_empty());
    own.map_or_else(|| kind(&body.kind), str::to_owned)
}

fn orbit_time(days: f64) -> String {
    match words::days(days) {
        Some(time) => t!("Orrery.Say.OrbitTime", time = time),
        None => t!("Orrery.Say.NoOrbitTime"),
    }
    .to_string()
}

/// How long a trip takes, from seconds to days.
pub(crate) fn trip(seconds: f64) -> String {
    let (value, unit) = match seconds {
        s if s < 90.0 => (s, "s"),
        s if s < 90.0 * 60.0 => (s / 60.0, "min"),
        s if s < 2.0 * SECONDS_PER_DAY => (s / 3600.0, "h"),
        s => (s / SECONDS_PER_DAY, "days"),
    };
    format!("{} {unit}", words::number(value))
}

/// A value beside the pointer.
pub(crate) fn line(line: &Line) -> String {
    let km = |km: &f64| words::distance(*km);
    match line {
        Line::Closest(far) => t!("Orrery.Say.Closest", km = km(far)),
        Line::Farthest(far) => t!("Orrery.Say.Farthest", km = km(far)),
        Line::Average(far) => t!("Orrery.Say.Average", km = km(far)),
        Line::Roundness(round) => t!("Orrery.Say.Roundness", value = format!("{round:.3}")),
        Line::OrbitTime(days) => return orbit_time(*days),
        Line::Travel { from, seconds } => {
            t!("Orrery.Say.Travel", from = from, time = trip(*seconds))
        }
        Line::Phase(degrees) => t!("Orrery.Say.Phase", degrees = format!("{degrees:.1}")),
        Line::Tilt(degrees) if *degrees > 90.0 => {
            t!("Orrery.Say.TiltBackwards", degrees = degrees.to_string())
        }
        Line::Tilt(degrees) => t!("Orrery.Say.Tilt", degrees = degrees.to_string()),
        Line::Direction(degrees) => {
            t!("Orrery.Say.Direction", degrees = format!("{degrees:.1}"))
        }
        Line::Inner(far) => t!("Orrery.Say.Inner", km = km(far)),
        Line::Outer(far) => t!("Orrery.Say.Outer", km = km(far)),
        Line::Between(from, to) => t!("Orrery.Map.Reach", from = km(from), to = km(to)),
    }
    .to_string()
}

pub(crate) fn snapped(snapped: &Snapped) -> String {
    let why = match snapped {
        Snapped::RoundNumber => t!("Orrery.Snap.Round"),
        Snapped::Circle => t!("Orrery.Snap.Circle"),
        Snapped::Distance(name) => t!("Orrery.Snap.Distance", name = name),
        Snapped::Ratio { ours, theirs, name } => {
            t!(
                "Orrery.Snap.Ratio",
                ours = ours,
                theirs = theirs,
                name = name
            )
        }
        Snapped::Every(degrees) => t!("Orrery.Snap.Every", degrees = degrees.to_string()),
    };
    t!("Orrery.Snap.Snapped", why = why).to_string()
}

pub(crate) fn refusal(refusal: Refusal, name: &str, other: &str) -> String {
    match refusal {
        Refusal::Itself => t!("Orrery.Refuse.Itself", name = name),
        Refusal::Loop => t!("Orrery.Refuse.Loop", name = name, other = other),
        Refusal::HalfOfPair => t!("Orrery.Refuse.HalfOfPair", name = name),
        Refusal::Middle => t!("Orrery.Refuse.Middle", name = name),
        Refusal::HoldsNothing => t!("Orrery.Refuse.HoldsNothing", other = other),
    }
    .to_string()
}

fn handle(handle: Handle) -> String {
    match handle {
        Handle::Closest => t!("Orrery.Handle.Closest"),
        Handle::Farthest => t!("Orrery.Handle.Farthest"),
        Handle::Direction => t!("Orrery.Handle.Direction"),
        Handle::Tilt => t!("Orrery.Handle.Tilt"),
        Handle::Inner => t!("Orrery.Handle.Inner"),
        Handle::Outer => t!("Orrery.Handle.Outer"),
    }
    .to_string()
}

/// What the pointer is on: a handle's name, or a body with how far out it is and
/// how long it takes.
pub(crate) fn under_pointer(system: &System, hit: &Hit) -> Vec<String> {
    if let Hit::Handle(_, held) = hit {
        return vec![handle(*held)];
    }
    let Some(body) = system.body(hit.id()) else {
        return Vec::new();
    };
    let mut lines = vec![body.name.clone()];
    let named = body.type_name.is_some() || body.kind == Kind::Structure;
    let kind = Some(kind_of(body)).filter(|kind| named && !body.name.ends_with(kind.as_str()));
    lines.extend(kind);
    lines.extend(extent(system, body));
    if body.locked {
        lines.push(t!("Orrery.Map.Locked").to_string());
    }
    lines
}

/// How far out a body is, and how long it goes round.
pub(crate) fn extent(system: &System, body: &Body) -> Vec<String> {
    let reach = Reach::of(body);
    if body.field.is_some() {
        return vec![line(&Line::Between(reach.inner_km, reach.outer_km))];
    }
    if body.parent.is_none() {
        return Vec::new();
    }
    if body.kind == Kind::Structure {
        // From the ground: that is how such orbits are spoken of.
        let height = words::distance(height_km(system, body));
        return vec![t!("Orrery.Map.High", km = height).to_string()];
    }
    let time = words::days(system.orbit_time_days(body));
    std::iter::once(words::distance(reach.average_km))
        .chain(time)
        .collect()
}
