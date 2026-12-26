//! Belts, rings and clusters in the level. All rocks of one are a single mesh made
//! from its seed: thousands of objects of their own would be far too slow.
//!
//! A ring is a flat disc with gaps in it, for its rocks are too small to see one by
//! one. A belt or cluster is made of lumps. They are for looking only: nothing can
//! be hit.

use std::collections::VecDeque;
use std::f64::consts::TAU;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use glam::{DVec3, Vec3};
use helio_mesh_api::{MeshUpload, PackedVertex};
use meshes_component::mesh_cache::{content_id_for_bytes, MeshSection};
use meshes_component::{MeshAssetPath, MeshGeometryKey, StaticMeshComponent};
use orrery_core::model::{Field, FieldShape};
use orrery_core::Random;
use pulsar_scenedb::SharedSlice;

use crate::wanted::Belt;

/// The most rocks one belt shows.
const MOST_ROCKS: u64 = 5_000;
/// Metres. A mesh cannot hold rocks exactly when it is larger than this.
pub const LARGEST_M: f64 = 1.0e7;
/// How thick a belt or cluster made to be seen is, and its smallest and largest
/// rocks, as shares of its outer edge.
const SEEN: [f64; 3] = [0.02, 0.0015, 0.008];
/// The corners of a ring, round it and across it.
const ROUND: u32 = 128;
const BANDS: u32 = 24;
/// Which share of a ring's thin bands is empty.
const EMPTY: f64 = 0.22;
/// How many meshes are kept for the next time.
const KEPT: usize = 12;

/// The mesh, 1 m from its middle to its outer edge, and the id of its content.
struct Made {
    id: u128,
    vertices: SharedSlice<PackedVertex>,
    indices: SharedSlice<u32>,
}

/// Fills `mesh`, which already has its material. Its object has to be as large as
/// the outer edge of `belt`.
pub fn fill(mesh: &mut StaticMeshComponent, belt: &Belt) {
    let made = made(belt);
    let count = made.indices.len() as u32;
    mesh.mesh_asset = MeshAssetPath::generated(made.id);
    mesh.geometry_key = MeshGeometryKey(made.id);
    mesh.vertices = made.vertices.clone();
    mesh.indices = made.indices.clone();
    mesh.mesh_sections = vec![MeshSection {
        first_index: 0,
        index_count: count,
        material_slot: 0,
    }];
    // The middle and the radius of all of it. Lumps stick out a little.
    mesh.bounds_local = [0.0, 0.0, 0.0, 1.05];
}

/// Made once for each belt, also when its object is made anew.
fn made(belt: &Belt) -> Arc<Made> {
    type Shelf = VecDeque<(Belt, Arc<Made>)>;
    static SHELF: OnceLock<Mutex<Shelf>> = OnceLock::new();
    let shelf = SHELF.get_or_init(Mutex::default);
    let lock = || shelf.lock().unwrap_or_else(PoisonError::into_inner);
    let found = lock()
        .iter()
        .find(|(known, _)| known.has_shape_of(belt))
        .map(|(_, made)| made.clone());
    if let Some(found) = found {
        return found;
    }
    profiling::profile_scope!("Orrery::belt");
    let upload = shape(belt);
    let made = Arc::new(Made {
        id: content_id_for_bytes(&upload),
        vertices: upload.vertices.into(),
        indices: upload.indices.into(),
    });
    let mut shelf = lock();
    if shelf.len() >= KEPT {
        shelf.pop_front();
    }
    shelf.push_back((belt.clone(), made.clone()));
    made
}

fn shape(belt: &Belt) -> MeshUpload {
    if belt.field.shape == FieldShape::Ring {
        disc(belt)
    } else {
        lumps(belt)
    }
}

/// A flat ring, seen from both sides.
fn disc(belt: &Belt) -> MeshUpload {
    let field = &belt.field;
    let tilt = field.tilt();
    let from = (belt.edges_m[0] / belt.edges_m[1]).clamp(0.0, 0.99);
    let mut random = Random::new(field.seed);
    let mut mesh = MeshUpload {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let share = |band: u32| from + (1.0 - from) * f64::from(band) / f64::from(BANDS);
    for band in 0..BANDS {
        let (near, far) = (share(band), share(band + 1));
        let middle = 0.5 * (near + far) * field.outer_km;
        let in_gap = |gap: &[f64; 2]| middle >= gap[0] && middle <= gap[1];
        // The two edges always stay, so that its size can be seen.
        let edge = band == 0 || band + 1 == BANDS;
        let empty = random.unit() < EMPTY && !edge;
        if empty || field.gaps_km.iter().any(in_gap) {
            continue;
        }
        for side in [1.0, -1.0] {
            let up = (tilt * DVec3::Y * side).as_vec3().to_array();
            let along = (tilt * DVec3::X).as_vec3().to_array();
            let start = mesh.vertices.len() as u32;
            for step in 0..=ROUND {
                let angle = TAU * f64::from(step) / f64::from(ROUND);
                for distance in [near, far] {
                    let flat = DVec3::new(angle.cos(), 0.0, -angle.sin()) * distance;
                    let at = (tilt * flat).as_vec3().to_array();
                    let uv = [angle.cos() as f32, angle.sin() as f32];
                    let corner = PackedVertex::from_components(at, up, uv, along, 1.0);
                    mesh.vertices.push(corner);
                }
            }
            for step in 0..ROUND {
                let at = start + 2 * step;
                let [a, b, c, d] = [at, at + 1, at + 2, at + 3];
                mesh.indices.extend(if side > 0.0 {
                    [a, b, c, c, b, d]
                } else {
                    [a, c, b, c, d, b]
                });
            }
        }
    }
    mesh
}

/// Every rock as a lump.
fn lumps(belt: &Belt) -> MeshUpload {
    let (corners, faces) = ball();
    let field = &belt.field;
    let outer_m = belt.edges_m[1].max(f64::MIN_POSITIVE);
    let count = field.amount.min(MOST_ROCKS) as usize;
    let mut mesh = MeshUpload {
        vertices: Vec::with_capacity(count * corners.len()),
        indices: Vec::with_capacity(count * faces.len()),
    };
    // Its own row of numbers: the places stay those of the map.
    let mut random = Random::new(field.seed ^ 0x5eed);
    let shown = shown(belt);
    for rock in shown.sample(count) {
        let middle = shown.rock_position_km(&rock, 0.0, 0.0) * 1000.0 / outer_m;
        let radius = 0.5 * rock.size_m / outer_m;
        let stretch = Vec3::from([0.0; 3].map(|_: f32| random.between(0.65, 1.2) as f32));
        let turn = glam::Quat::from_rotation_y(random.between(0.0, TAU) as f32)
            * glam::Quat::from_rotation_x(random.between(0.0, TAU) as f32);
        let start = mesh.vertices.len() as u32;
        for corner in &corners {
            let dent = random.between(0.8, 1.15) as f32;
            let out = turn * (*corner * stretch * dent);
            let at = middle + out.as_dvec3() * radius;
            let normal = out.normalize_or(Vec3::Y);
            let along = normal.any_orthonormal_vector();
            mesh.vertices.push(PackedVertex::from_components(
                at.as_vec3().to_array(),
                normal.to_array(),
                [0.0; 2],
                along.to_array(),
                1.0,
            ));
        }
        mesh.indices.extend(faces.iter().map(|face| start + face));
    }
    mesh
}

/// The field in the size it is shown: its edges, and rocks that can be seen when it
/// is not shown as it really is.
fn shown(belt: &Belt) -> Field {
    let mut field = belt.field.clone();
    if belt.is_real {
        return field;
    }
    let [inner, outer] = belt.edges_m.map(|edge| edge / 1000.0);
    // Gaps keep their place between the edges.
    let [old_inner, old_outer] = [field.inner_km, field.outer_km];
    let width = (old_outer - old_inner).max(f64::MIN_POSITIVE);
    for gap in &mut field.gaps_km {
        *gap = gap.map(|km| inner + (outer - inner) * ((km - old_inner) / width).clamp(0.0, 1.0));
    }
    let [thick, small, large] = SEEN;
    field.inner_km = inner;
    field.outer_km = outer;
    field.thickness_km = thick * outer;
    let rocks = if field.shape == FieldShape::Cluster {
        8.0
    } else {
        1.0
    };
    field.smallest_rock_m = small * rocks * outer * 1000.0;
    field.largest_rock_m = large * rocks * outer * 1000.0;
    field
}

/// Twelve corners, and the three corners of each of the twenty faces.
fn ball() -> ([Vec3; 12], [u32; 60]) {
    // The golden ratio.
    let g = (1.0 + 5.0_f32.sqrt()) / 2.0;
    let corners = [
        [-1.0, g, 0.0],
        [1.0, g, 0.0],
        [-1.0, -g, 0.0],
        [1.0, -g, 0.0],
        [0.0, -1.0, g],
        [0.0, 1.0, g],
        [0.0, -1.0, -g],
        [0.0, 1.0, -g],
        [g, 0.0, -1.0],
        [g, 0.0, 1.0],
        [-g, 0.0, -1.0],
        [-g, 0.0, 1.0],
    ];
    #[rustfmt::skip]
    let faces = [
        0, 11, 5,  0, 5, 1,  0, 1, 7,  0, 7, 10,  0, 10, 11,
        1, 5, 9,  5, 11, 4,  11, 10, 2,  10, 7, 6,  7, 1, 8,
        3, 9, 4,  3, 4, 2,  3, 2, 6,  3, 6, 8,  3, 8, 9,
        4, 9, 5,  2, 4, 11,  6, 2, 10,  8, 6, 7,  9, 8, 1,
    ];
    (corners.map(|corner| Vec3::from(corner).normalize()), faces)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn belt(shape: FieldShape) -> Belt {
        Belt {
            field: Field {
                shape,
                inner_km: 1.0e8,
                outer_km: 1.4e8,
                thickness_km: 1.0e6,
                tilt_deg: 10.0,
                tilt_direction_deg: 0.0,
                amount: 500,
                smallest_rock_m: 10.0,
                largest_rock_m: 1000.0,
                gaps_km: vec![[1.1e8, 1.2e8]],
                materials: Default::default(),
                seed: 7,
                other: Default::default(),
            },
            edges_m: [500.0, 700.0],
            color: [0.5; 3],
            is_real: false,
        }
    }

    #[test]
    fn everything_fits_inside_the_outer_edge() {
        for shape in [FieldShape::Belt, FieldShape::Ring, FieldShape::Cluster] {
            let mesh = super::shape(&belt(shape));
            assert!(!mesh.indices.is_empty());
            assert!(mesh
                .indices
                .iter()
                .all(|at| (*at as usize) < mesh.vertices.len()));
            let far = mesh
                .vertices
                .iter()
                .map(|v| Vec3::from(v.position).length());
            assert!(far.fold(0.0, f32::max) < 1.05);
        }
    }

    #[test]
    fn the_same_belt_is_made_once() {
        let belt = belt(FieldShape::Belt);
        assert!(Arc::ptr_eq(&made(&belt), &made(&belt)));
    }
}
