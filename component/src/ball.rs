//! The sphere of every body without a model: one mesh for all of them, 1 m from
//! its middle to its surface.
//!
//! The engine's own sphere has 32 sides, and the edge of a planet seen from a low
//! orbit shows them as corners. A map of a planet lies on this one with north up; on
//! the engine's it would be upside down.

use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

use helio_mesh_api::{MeshUpload, PackedVertex};
use meshes_component::mesh_cache::{content_id_for_bytes, MeshSection};
use meshes_component::{MeshAssetPath, MeshGeometryKey, StaticMeshComponent};

// 160 sides round the middle: from one to the next the surface is too low by
// 0.02 % of the radius, half a pixel for the Earth seen from 400 km. The numbers
// are in the core, which puts things on the ground of this shape.
use orrery_core::ground::{ROWS, SIDES};
use pulsar_scenedb::SharedSlice;

struct Made {
    id: u128,
    vertices: SharedSlice<PackedVertex>,
    indices: SharedSlice<u32>,
}

/// Gives `mesh`, which already has its material, the shape of the sphere.
pub fn fill(mesh: &mut StaticMeshComponent) {
    static MADE: OnceLock<Made> = OnceLock::new();
    let made = MADE.get_or_init(|| {
        profiling::profile_scope!("Orrery::ball");
        let upload = shape();
        Made {
            id: content_id_for_bytes(&upload),
            vertices: upload.vertices.into(),
            indices: upload.indices.into(),
        }
    });
    mesh.mesh_asset = MeshAssetPath::generated(made.id);
    mesh.geometry_key = MeshGeometryKey(made.id);
    mesh.vertices = made.vertices.clone();
    mesh.indices = made.indices.clone();
    mesh.mesh_sections = vec![MeshSection {
        first_index: 0,
        index_count: made.indices.len() as u32,
        material_slot: 0,
    }];
    mesh.bounds_local = [0.0, 0.0, 0.0, 1.0];
}

fn shape() -> MeshUpload {
    let mut vertices = Vec::with_capacity(((ROWS + 1) * (SIDES + 1)) as usize);
    for row in 0..=ROWS {
        let up = f64::from(row) / f64::from(ROWS);
        let (height, across) = ((up - 0.5) * PI).sin_cos();
        for side in 0..=SIDES {
            let round = f64::from(side) / f64::from(SIDES);
            let (sin, cos) = ((round - 0.5) * TAU).sin_cos();
            let out = [across * cos, height, across * sin].map(|part| part as f32);
            vertices.push(PackedVertex::from_components(
                out,
                out,
                // The top of a picture is 0.
                [(1.0 - round) as f32, (1.0 - up) as f32],
                [sin as f32, 0.0, -cos as f32],
                1.0,
            ));
        }
    }
    let mut indices = Vec::with_capacity((6 * ROWS * SIDES) as usize);
    for row in 0..ROWS {
        for side in 0..SIDES {
            let a = row * (SIDES + 1) + side;
            let (b, c) = (a + 1, a + SIDES + 1);
            let d = c + 1;
            // At a pole one of the two has no area.
            if row + 1 < ROWS {
                indices.extend([a, c, d]);
            }
            if row > 0 {
                indices.extend([a, d, b]);
            }
        }
    }
    MeshUpload { vertices, indices }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn every_triangle_faces_outwards() {
        let mesh = shape();
        for corners in mesh.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2]
                .map(|corner| Vec3::from(mesh.vertices[corners[corner] as usize].position));
            let facing = (b - a).cross(c - a);
            assert!(facing.length() > 0.0, "a triangle without area");
            assert!(facing.dot(a + b + c) > 0.0, "a triangle faces inwards");
        }
    }
}
