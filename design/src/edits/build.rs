//! Making something man-made out of a marker.

use orrery_core::color::body_color;
use orrery_core::model::{OwnLook, Structure};
use orrery_core::{Body, BodyId, Kind, System};

/// Whether a body is a place that a structure can stand for.
pub fn can_become_structure(body: &Body) -> bool {
    body.kind == Kind::Marker && body.parent.is_some()
}

/// Turns markers into structures. Their name, orbit, colour and notes stay.
pub fn into_structures(system: &mut System, ids: &[BodyId]) {
    for id in ids {
        let Some(body) = system.bodies.get_mut(id) else {
            continue;
        };
        if !can_become_structure(body) || body.locked {
            continue;
        }
        let icon = body.marker.take().map(|marker| marker.icon);
        let (shape, name) = match icon.as_deref() {
            Some("jump_point") => ("gate", "Jump gate"),
            Some("beacon") => ("relay", "Relay"),
            _ => ("station", "Orbital station"),
        };
        // The usual colour of its kind would be another one.
        let color = crate::fields::color_text(body_color(body));
        body.color.get_or_insert(color);
        body.kind = Kind::Structure;
        body.type_name.get_or_insert_with(|| name.to_owned());
        let look = body.look.get_or_insert_with(OwnLook::default);
        look.shape.get_or_insert_with(|| shape.to_owned());
        body.structure.get_or_insert_with(Structure::default);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_core::Orbit;

    #[test]
    fn a_marker_keeps_what_the_designer_gave_it() {
        let star = BodyId::new("star0000");
        let mut system = System::with_one_star("One", star.clone());
        let preset = crate::presets::named("Station marker").unwrap();
        let mut marker = Body {
            id: BodyId::new("mark0000"),
            name: "Tannic".to_owned(),
            parent: Some(star.clone()),
            notes: "Fuel here".to_owned(),
            orbit: Some(Orbit::circle(2e8, 33.0)),
            ..preset.body.clone()
        };
        marker.order = 7.0;
        system.insert(marker.clone());
        into_structures(&mut system, &[marker.id.clone(), star.clone()]);
        let now = system.body(&marker.id).unwrap();
        assert_eq!(now.kind, Kind::Structure);
        assert_eq!((&now.name, &now.orbit), (&marker.name, &marker.orbit));
        assert_eq!((&now.color, &now.notes), (&marker.color, &marker.notes));
        assert!(now.marker.is_none());
        assert_eq!(system.body(&star).unwrap().kind, Kind::Star);
    }
}
