//! Writes the pictures of the starting points and presets, to look at them:
//!
//!     cargo run -p orrery_design --example tiles -- <folder>
//!
//! They are plain `.ppm` files, with see-through parts in grey.

use orrery_design::tile::{body, system, Tile};
use orrery_design::{presets, starts::Start};
use std::path::Path;

fn write(folder: &Path, name: &str, tile: &Tile) -> std::io::Result<()> {
    let mut bytes = format!("P6 {} {} 255\n", tile.width, tile.height).into_bytes();
    for pixel in tile.rgba.chunks(4) {
        let solid = f32::from(pixel[3]) / 255.0;
        bytes.extend((0..3).map(|k| (f32::from(pixel[k]) * solid + 30.0 * (1.0 - solid)) as u8));
    }
    // A developer's tool: the folder is not part of a project.
    #[allow(clippy::disallowed_methods)]
    std::fs::write(folder.join(format!("{name}.ppm")), bytes)
}

fn main() -> std::io::Result<()> {
    let folder = std::env::args().nth(1).unwrap_or_else(|| ".".to_owned());
    let folder = Path::new(&folder);
    for start in Start::all(7) {
        if let Some(it) = start.system() {
            write(folder, start.key(), &system(&it, 264, 150))?;
        }
    }
    for preset in presets::built_in() {
        write(
            folder,
            &format!("preset {}", preset.name),
            &body(&preset.body, 64),
        )?;
    }
    Ok(())
}
