//! Meshes of the shapes in [`orrery_core::craft`]. One for each shape, shared by
//! all structures that wear it. The longest side is 2 m and lies in the middle, so
//! an object scaled to half its length has the right size.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use glam::{DMat3, DVec3};
use helio_mesh_api::{MeshUpload, PackedVertex};
use meshes_component::mesh_cache::{content_id_for_bytes, MeshSection};
use meshes_component::{MeshAssetPath, MeshGeometryKey, StaticMeshComponent};
use orrery_core::craft::{Axis, Craft, Form, Paint, Part};
use pulsar_scenedb::SharedSlice;
use std::f64::consts::TAU;

/// Sides of a tube, and of a hoop all round.
const TUBE_SIDES: u32 = 24;
const HOOP_SIDES: u32 = 72;
/// Sides of the edge of a hoop.
const EDGE_SIDES: u32 = 12;

struct Made {
    id: u128,
    vertices: SharedSlice<PackedVertex>,
    indices: SharedSlice<u32>,
    sections: Vec<MeshSection>,
    /// The middle and the reach of all of it.
    bounds: [f32; 4],
}

/// Gives `mesh` the shape. It needs one material for each of [`Paint::ALL`].
pub fn fill(mesh: &mut StaticMeshComponent, craft: &'static Craft) {
    static MADE: OnceLock<Mutex<BTreeMap<&'static str, Arc<Made>>>> = OnceLock::new();
    let made = MADE.get_or_init(Mutex::default);
    let made = made
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(craft.key)
        .or_insert_with(|| Arc::new(make(craft)))
        .clone();
    mesh.mesh_asset = MeshAssetPath::generated(made.id);
    mesh.geometry_key = MeshGeometryKey(made.id);
    mesh.vertices = made.vertices.clone();
    mesh.indices = made.indices.clone();
    mesh.mesh_sections = made.sections.clone();
    mesh.bounds_local = made.bounds;
}

fn make(craft: &Craft) -> Made {
    profiling::profile_scope!("Orrery::shape");
    let (corners, indices, sections) = build(craft);
    let (low, high) = ends(&corners);
    let middle = 0.5 * (low + high);
    let scale = 2.0 / (high - low).max_element().max(1e-9);
    let mut reach = 0.0f64;
    let vertices = corners.iter().map(|corner| {
        let at = (corner.at - middle) * scale;
        reach = reach.max(at.length());
        let short = |v: DVec3| v.as_vec3().to_array();
        let along = corner.out.any_orthonormal_vector();
        PackedVertex::from_components(short(at), short(corner.out), [0.0; 2], short(along), 1.0)
    });
    let upload = MeshUpload {
        vertices: vertices.collect(),
        indices,
    };
    Made {
        id: content_id_for_bytes(&upload),
        vertices: upload.vertices.into(),
        indices: upload.indices.into(),
        sections,
        bounds: [0.0, 0.0, 0.0, reach as f32],
    }
}

struct Corner {
    at: DVec3,
    out: DVec3,
}

/// The parts, sorted by their paint.
fn build(craft: &Craft) -> (Vec<Corner>, Vec<u32>, Vec<MeshSection>) {
    let mut mesh = Builder::default();
    let mut sections = Vec::new();
    for (slot, paint) in Paint::ALL.into_iter().enumerate() {
        let first = mesh.indices.len();
        for part in craft.parts.iter().filter(|part| part.paint == paint) {
            mesh.add(part);
        }
        let count = mesh.indices.len() - first;
        if count > 0 {
            sections.push(MeshSection {
                first_index: first as u32,
                index_count: count as u32,
                material_slot: slot as u32,
            });
        }
    }
    (mesh.corners, mesh.indices, sections)
}

fn ends(corners: &[Corner]) -> (DVec3, DVec3) {
    let start = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    corners.iter().fold(start, |(low, high), corner| {
        (low.min(corner.at), high.max(corner.at))
    })
}

/// Two directions across `axis`, and `axis` itself, as a right-handed set.
fn frame(axis: Axis) -> [DVec3; 3] {
    match axis {
        Axis::X => [DVec3::Y, DVec3::Z, DVec3::X],
        Axis::Y => [DVec3::Z, DVec3::X, DVec3::Y],
        Axis::Z => [DVec3::X, DVec3::Y, DVec3::Z],
    }
}

#[derive(Default)]
struct Builder {
    corners: Vec<Corner>,
    indices: Vec<u32>,
}

impl Builder {
    fn add(&mut self, part: &Part) {
        let first = self.corners.len();
        match part.form {
            Form::Block(size) => self.add_block(DVec3::from(size) * 0.5),
            Form::Tube {
                along,
                start,
                end,
                length,
            } => self.add_tube(frame(along), [start, end], length),
            Form::Hoop {
                round,
                radius,
                edge,
            } => self.add_hoop(frame(round), radius, edge),
        }
        let turn = DMat3::from_rotation_x(part.tilt_deg.to_radians());
        for corner in &mut self.corners[first..] {
            corner.at = turn * corner.at + DVec3::from(part.at);
            corner.out = turn * corner.out;
        }
    }

    fn corner(&mut self, at: DVec3, out: DVec3) -> u32 {
        self.corners.push(Corner {
            at,
            out: out.normalize_or(DVec3::Y),
        });
        self.corners.len() as u32 - 1
    }

    /// Four corners, anticlockwise as seen from outside.
    fn face(&mut self, [a, b, c, d]: [u32; 4]) {
        self.indices.extend([a, b, c, a, c, d]);
    }

    fn add_block(&mut self, half: DVec3) {
        for axis in [Axis::X, Axis::Y, Axis::Z] {
            let [u, v, out] = frame(axis);
            for side in [1.0, -1.0] {
                let (out, v) = (out * side, v * side);
                let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                let face = corners.map(|(a, b)| self.corner((u * a + v * b + out) * half, out));
                self.face(face);
            }
        }
    }

    fn add_tube(&mut self, [u, v, along]: [DVec3; 3], radii: [f64; 2], length: f64) {
        let way = |side: u32| {
            let (sin, cos) = (f64::from(side) / f64::from(TUBE_SIDES) * TAU).sin_cos();
            u * cos + v * sin
        };
        let ends = [-0.5 * length, 0.5 * length];
        let slope = along * ((radii[0] - radii[1]) / length);
        let first = self.corners.len() as u32;
        for side in 0..=TUBE_SIDES {
            for (radius, end) in radii.into_iter().zip(ends) {
                self.corner(way(side) * radius + along * end, way(side) + slope);
            }
        }
        for side in 0..TUBE_SIDES {
            let a = first + 2 * side;
            self.face([a, a + 2, a + 3, a + 1]);
        }
        for ((radius, end), out) in radii.into_iter().zip(ends).zip([-along, along]) {
            let middle = self.corner(along * end, out);
            for side in 0..=TUBE_SIDES {
                self.corner(way(side) * radius + along * end, out);
            }
            for side in 0..TUBE_SIDES {
                let (a, b) = (middle + 1 + side, middle + 2 + side);
                let (a, b) = if out == along { (a, b) } else { (b, a) };
                self.indices.extend([middle, a, b]);
            }
        }
    }

    fn add_hoop(&mut self, [u, v, axis]: [DVec3; 3], radius: f64, edge: f64) {
        let first = self.corners.len() as u32;
        for side in 0..=HOOP_SIDES {
            let (sin, cos) = (f64::from(side) / f64::from(HOOP_SIDES) * TAU).sin_cos();
            let way = u * cos + v * sin;
            for step in 0..=EDGE_SIDES {
                let (up, out) = (f64::from(step) / f64::from(EDGE_SIDES) * TAU).sin_cos();
                let out = way * out + axis * up;
                self.corner(way * radius + out * edge, out);
            }
        }
        let row = EDGE_SIDES + 1;
        for side in 0..HOOP_SIDES {
            for step in 0..EDGE_SIDES {
                let a = first + side * row + step;
                self.face([a, a + row, a + row + 1, a + 1]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_core::craft;

    #[test]
    fn every_triangle_faces_the_way_its_corners_say() {
        for craft in craft::ALL {
            let (corners, indices, sections) = build(craft);
            for three in indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| &corners[three[k] as usize]);
                let facing = (b.at - a.at).cross(c.at - a.at);
                assert!(facing.length() > 0.0, "{}: no area", craft.key);
                assert!(facing.dot(a.out + b.out + c.out) > 0.0, "{}", craft.key);
            }
            let covered: u32 = sections.iter().map(|section| section.index_count).sum();
            assert_eq!(covered as usize, indices.len());
        }
    }

    #[test]
    fn the_longest_side_is_two_metres() {
        for craft in craft::ALL {
            let made = make(craft);
            let side = |axis: usize| {
                let ends = made.vertices.iter().map(|corner| corner.position[axis]);
                let (low, high) = ends.fold((f32::MAX, f32::MIN), |(low, high), at| {
                    (low.min(at), high.max(at))
                });
                assert!(
                    (low + high).abs() < 1e-5,
                    "{} is not in the middle",
                    craft.key
                );
                high - low
            };
            let longest = side(0).max(side(1)).max(side(2));
            assert!((longest - 2.0).abs() < 1e-5, "{}", craft.key);
        }
    }
}
