//! Small pictures of bodies and starting points, drawn once and kept.

use gpui::*;
use orrery_core::Body;
use orrery_design::tile::{self, Tile};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Twice as fine as they are shown, for sharp screens.
const FINE: u32 = 2;
/// How many dots a picture in the content browser is wide and high.
const FILE: u32 = 256;
/// More than there are looks, presets and starting points. After that the oldest
/// surprises are drawn again when they are needed.
const MOST: usize = 200;

/// The picture with this name, drawn by `draw` the first time.
pub(crate) fn picture(name: String, draw: impl FnOnce() -> Option<Tile>) -> Option<Img> {
    static DRAWN: OnceLock<Mutex<BTreeMap<String, Arc<RenderImage>>>> = OnceLock::new();
    let drawn = DRAWN.get_or_init(Mutex::default);
    let mut drawn = drawn.lock().unwrap_or_else(PoisonError::into_inner);
    let image = match drawn.get(&name) {
        Some(image) => image.clone(),
        None => {
            if drawn.len() >= MOST {
                drawn.clear();
            }
            let image = Arc::new(RenderImage::new([frame(draw()?)?]));
            drawn.insert(name, image.clone());
            image
        }
    };
    Some(img(ImageSource::Render(image)))
}

/// The picture of a file in the content browser. Reads the file, so never on the
/// thread that draws.
pub fn of_file(path: &Path) -> Option<image::RgbaImage> {
    let text = engine_fs::virtual_fs::read_to_string(path).ok()?;
    let system = orrery_core::from_text(&text).ok()?.system;
    let Tile {
        width,
        height,
        rgba,
    } = tile::system(&system, FILE, FILE);
    image::RgbaImage::from_raw(width, height, rgba)
}

fn frame(tile: Tile) -> Option<image::Frame> {
    let Tile {
        width,
        height,
        rgba,
    } = tile;
    Some(image::Frame::new(image::RgbaImage::from_raw(
        width, height, rgba,
    )?))
}

/// A body as a small ball, belt or ring.
pub(crate) fn of_body(name: &str, body: &Body, size: u32) -> Option<Img> {
    // A project's own preset can change while the editor runs.
    let look = body.surface.as_ref().map_or("", |s| s.class.as_str());
    let own = body.look.as_ref();
    let shape = own.and_then(|own| own.shape.as_deref()).unwrap_or_default();
    let color = body.color.as_deref().unwrap_or_default();
    let key = format!("{name}/{look}/{shape}/{color}/{size}");
    let image = picture(key, || Some(tile::body(body, size * FINE)))?;
    Some(image.flex_none().size(px(size as f32)))
}

/// A whole system.
pub(crate) fn of_system(
    name: String,
    size: [u32; 2],
    system: impl FnOnce() -> Option<orrery_core::System>,
) -> Option<Img> {
    let [width, height] = size;
    let key = format!("{name}/{width}");
    picture(key, || {
        Some(tile::system(&system()?, width * FINE, height * FINE))
    })
}
