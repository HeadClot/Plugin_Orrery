//! Small pictures of a system or of one body, as plain pixels: for the tiles of
//! files, the starting points and the presets. No engine and no graphics card, so
//! they can be made anywhere.

use crate::chart::Reach;
use crate::picture::body_color;
use crate::sign::{sign, Mark};
use glam::DVec2;
use orrery_core::model::{FieldShape, SurfaceClass};
use orrery_core::{Body, Kind, System};
use std::f32::consts::TAU;

/// How far the map is tilted: the height of a circle, compared with its width.
const FLAT: f32 = 0.42;
/// Where the light of a single body comes from.
const LIGHT: [f32; 2] = [-0.55, -0.6];
const EARTH_KM: f32 = 6371.0;
/// The most moons beside a planet: more would only be a smudge.
const MOST_MOONS: usize = 4;

/// Red, green, blue and how solid it is, one byte each, row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A whole system, seen from the side. The distances are only in the right order.
pub fn system(system: &System, width: u32, height: u32) -> Tile {
    let mut paper = Paper::new(width, height);
    paper.sky();
    let (w, h) = (width as f32, height as f32);
    let middle = [w * 0.5, h * 0.52];
    let roots = system.children(None);
    let mut around: Vec<&Body> = Vec::new();
    let mut suns: Vec<&Body> = Vec::new();
    for root in &roots {
        if root.star.is_some() {
            suns.push(root);
        }
        for child in system.children(Some(&root.id)) {
            if child.star.is_some() && child.pair_with.is_some() {
                suns.push(child);
            } else if matches!(child.kind, Kind::Planet | Kind::Field | Kind::Star) {
                around.push(child);
            }
        }
    }
    around.sort_by(|a, b| Reach::of(a).average_km.total_cmp(&Reach::of(b).average_km));
    let widest = (w * 0.46).min(h * 0.46 / FLAT);
    let nearest = widest * 0.26;
    let far = |k: usize| {
        let share = (k as f32 + 0.5) / around.len().max(1) as f32;
        nearest + (widest - nearest) * share
    };
    let mut planets: Vec<([f32; 2], &Body)> = Vec::new();
    for (k, body) in around.iter().enumerate() {
        let reach = far(k);
        match &body.field {
            Some(_) => paper.belt(middle, reach, body_color(body)),
            None => {
                paper.orbit(middle, reach);
                let angle = body.orbit.as_ref().map_or(0.0, |orbit| {
                    (orbit.phase_deg + orbit.orbit_direction_deg).to_radians() as f32
                });
                let at = [
                    middle[0] + reach * angle.cos(),
                    middle[1] - reach * FLAT * angle.sin(),
                ];
                planets.push((at, body));
            }
        }
    }
    // What is behind the suns first.
    planets.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
    let split = planets.partition_point(|(at, _)| at[1] < middle[1]);
    let unit = h * 0.05;
    let draw = |paper: &mut Paper, (at, body): &([f32; 2], &Body)| {
        let radius = unit * (body.radius_km.unwrap_or(1000.0) as f32 / EARTH_KM).powf(0.36);
        let radius = radius.min(unit * 2.6).max(1.5);
        let away = [middle[0] - at[0], (middle[1] - at[1]) / FLAT];
        let long = away[0].hypot(away[1]).max(1.0);
        let light = [away[0] / long, away[1] / long];
        let children = system.children(Some(&body.id));
        let ring = children
            .iter()
            .find(|child| is_ring(child))
            .map(|ring| body_color(ring));
        paper.planet(*at, radius, body, light, ring);
        let moons = children.iter().filter(|child| child.kind == Kind::Moon);
        for (k, moon) in moons.take(MOST_MOONS).enumerate() {
            let angle = 0.7 + 2.4 * k as f32;
            let reach = radius * if ring.is_some() { 2.7 } else { 1.8 } + 2.0 * k as f32;
            let at = [
                at[0] + reach * angle.cos(),
                at[1] + reach * 0.5 * angle.sin(),
            ];
            paper.disc(at, (unit * 0.22).max(1.0), |_, _| (body_color(moon), 1.0));
        }
    };
    for planet in &planets[..split] {
        draw(&mut paper, planet);
    }
    let count = suns.len();
    for (k, sun) in suns.into_iter().enumerate() {
        let size = (sun.radius_km.unwrap_or(695_700.0) as f32 / 695_700.0).powf(0.3);
        let radius = h * 0.085 * size.clamp(0.6, 1.5);
        let beside = (k as f32 - (count as f32 - 1.0) * 0.5) * h * 0.2;
        let at = [middle[0] + beside, middle[1] - beside * 0.12];
        paper.sun(at, radius, 3.6, body_color(sun));
    }
    for planet in &planets[split..] {
        draw(&mut paper, planet);
    }
    paper.tile()
}

/// One body on nothing: as a preset, or a look to choose.
pub fn body(body: &Body, size: u32) -> Tile {
    let mut paper = Paper::new(size, size);
    let s = size as f32;
    let middle = [s * 0.5, s * 0.5];
    let color = body_color(body);
    match &body.field {
        Some(field) if field.shape == FieldShape::Cluster => {
            let mut noise = Noise(7);
            for _ in 0..size {
                let (angle, reach) = (TAU * noise.next(), s * 0.42 * noise.next().sqrt());
                let at = [
                    middle[0] + reach * angle.cos(),
                    middle[1] + reach * angle.sin(),
                ];
                let radius = s * (0.015 + 0.03 * noise.next());
                paper.disc(at, radius.max(0.6), |_, _| (color, 1.0));
            }
        }
        Some(field) if field.shape == FieldShape::Ring => paper.ring(middle, s * 0.2, color, None),
        Some(_) => paper.belt(middle, s * 0.42, color),
        None if body.star.is_some() => paper.sun(middle, s * 0.28, 1.75, color),
        None if body.kind == Kind::Structure => paper.sign(middle, s * 0.46, body),
        None => paper.planet(middle, s * 0.42, body, LIGHT, None),
    }
    paper.tile()
}

fn is_ring(body: &Body) -> bool {
    let field = body.field.as_ref();
    field.is_some_and(|field| field.shape == FieldShape::Ring)
}

/// Pixels while they are drawn: colours from 0 to 1, already multiplied by how
/// solid they are.
struct Paper {
    width: usize,
    height: usize,
    pixels: Vec<[f32; 4]>,
}

impl Paper {
    fn new(width: u32, height: u32) -> Self {
        let (width, height) = (width as usize, height as usize);
        Self {
            width,
            height,
            pixels: vec![[0.0; 4]; width * height],
        }
    }

    fn tile(&self) -> Tile {
        let byte = |part: f32| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
        let bytes = |&[r, g, b, a]: &[f32; 4]| {
            let part = |part: f32| byte(if a > 0.0 { part / a } else { 0.0 });
            [part(r), part(g), part(b), byte(a)]
        };
        Tile {
            width: self.width as u32,
            height: self.height as u32,
            rgba: self.pixels.iter().flat_map(bytes).collect(),
        }
    }

    fn put(&mut self, x: usize, y: usize, color: [f32; 3], solid: f32) {
        let solid = solid.clamp(0.0, 1.0);
        let pixel = &mut self.pixels[y * self.width + x];
        for (part, new) in pixel.iter_mut().zip([color[0], color[1], color[2], 1.0]) {
            *part = *part * (1.0 - solid) + new.clamp(0.0, 1.0) * solid;
        }
    }

    /// Calls `color` for every pixel within `reach` of `at`, with how far right and
    /// down of it the pixel is.
    fn near(
        &mut self,
        at: [f32; 2],
        reach: [f32; 2],
        mut color: impl FnMut(f32, f32) -> Option<([f32; 3], f32)>,
    ) {
        let edge = |at: f32, size: usize| at.max(0.0).min(size as f32) as usize;
        let columns = edge(at[0] - reach[0], self.width)..edge(at[0] + reach[0] + 1.0, self.width);
        for y in edge(at[1] - reach[1], self.height)..edge(at[1] + reach[1] + 1.0, self.height) {
            for x in columns.clone() {
                let (dx, dy) = (x as f32 + 0.5 - at[0], y as f32 + 0.5 - at[1]);
                if let Some((color, solid)) = color(dx, dy) {
                    self.put(x, y, color, solid);
                }
            }
        }
    }

    /// A round shape with a smooth edge. `color` gets places from -1 to 1.
    fn disc(&mut self, at: [f32; 2], radius: f32, color: impl Fn(f32, f32) -> ([f32; 3], f32)) {
        self.near(at, [radius + 1.0; 2], |dx, dy| {
            let cover = radius - dx.hypot(dy) + 0.5;
            if cover <= 0.0 {
                return None;
            }
            let (color, solid) = color(dx / radius, dy / radius);
            Some((color, solid * cover.min(1.0)))
        });
    }

    fn sign(&mut self, middle: [f32; 2], radius: f32, body: &Body) {
        let place = |at: DVec2| {
            let at = at.as_vec2() * radius;
            [middle[0] + at.x, middle[1] + at.y]
        };
        for (mark, color) in sign(body) {
            match mark {
                Mark::Bar { from, to, width } => {
                    let half = (0.5 * width as f32 * radius).max(0.5);
                    self.bar(place(from), place(to), half, color);
                }
                Mark::Disc { at, radius: r } => {
                    self.disc(place(at), r as f32 * radius, |_, _| (color, 1.0));
                }
                Mark::Hoop {
                    at,
                    radius: r,
                    width,
                } => {
                    let (r, half) = (r as f32 * radius, 0.5 * width as f32 * radius);
                    self.near(place(at), [r + half + 1.0; 2], |dx, dy| {
                        let cover = half.max(0.5) - (dx.hypot(dy) - r).abs() + 0.5;
                        (cover > 0.0).then_some((color, cover.min(1.0)))
                    });
                }
            }
        }
    }

    /// A straight bar, a little darker towards its lower side.
    fn bar(&mut self, from: [f32; 2], to: [f32; 2], half: f32, color: [f32; 3]) {
        let along = [to[0] - from[0], to[1] - from[1]];
        let long = along[0].hypot(along[1]).max(0.001);
        let ahead = [along[0] / long, along[1] / long];
        let middle = [0.5 * (from[0] + to[0]), 0.5 * (from[1] + to[1])];
        let reach = [0, 1].map(|k| 0.5 * along[k].abs() + half + 1.0);
        self.near(middle, reach, |dx, dy| {
            let on = (dx * ahead[0] + dy * ahead[1]).abs();
            let off = dx * ahead[1] - dy * ahead[0];
            let cover = (0.5 * long - on + 0.5).min(half - off.abs() + 0.5);
            let shade = 1.0 - 0.18 * (dy / half).clamp(-1.0, 1.0);
            (cover > 0.0).then_some((color.map(|part| part * shade), cover.min(1.0)))
        });
    }

    fn sky(&mut self) {
        for y in 0..self.height {
            let down = y as f32 / self.height as f32;
            for x in 0..self.width {
                let color = [
                    0.022 + 0.012 * down,
                    0.026 + 0.012 * down,
                    0.05 + 0.02 * down,
                ];
                self.put(x, y, color, 1.0);
            }
        }
        let mut noise = Noise(11);
        for _ in 0..self.width * self.height / 260 {
            let x = (noise.next() * self.width as f32) as usize;
            let y = (noise.next() * self.height as f32) as usize;
            let bright = 0.15 + 0.4 * noise.next() * noise.next();
            self.put(
                x.min(self.width - 1),
                y.min(self.height - 1),
                [0.8, 0.85, 1.0],
                bright,
            );
        }
    }

    fn orbit(&mut self, middle: [f32; 2], reach: f32) {
        self.near(middle, [reach + 2.0, reach * FLAT + 2.0], |dx, dy| {
            let off = (dx.hypot(dy / FLAT) - reach).abs();
            // A step down is a longer step on the tilted circle.
            let steep = dx.hypot(dy / (FLAT * FLAT)) / dx.hypot(dy / FLAT).max(0.1);
            let cover = 1.0 - off / steep.max(1.0);
            (cover > 0.0).then_some(([0.45, 0.55, 0.75], 0.32 * cover))
        });
    }

    fn belt(&mut self, middle: [f32; 2], reach: f32, color: [f32; 3]) {
        let mut noise = Noise(3);
        for _ in 0..(reach * 3.2) as usize {
            let angle = TAU * noise.next();
            let far = reach * (0.94 + 0.12 * noise.next());
            let at = [
                middle[0] + far * angle.cos(),
                middle[1] + far * FLAT * angle.sin(),
            ];
            let size = 0.45 + 0.5 * noise.next();
            let solid = 0.45 + 0.5 * noise.next();
            self.disc(at, size, |_, _| (color, solid));
        }
    }

    /// `front`: only the half in front of the planet, or only the one behind it.
    fn ring(&mut self, at: [f32; 2], planet: f32, color: [f32; 3], front: Option<bool>) {
        let tilt = 0.32;
        let (inner, outer) = (planet * 1.35, planet * 2.25);
        self.near(at, [outer + 1.0, outer * tilt + 1.0], |dx, dy| {
            if front.is_some_and(|front| front != (dy >= 0.0)) {
                return None;
            }
            let far = dx.hypot(dy / tilt);
            let cover = (far - inner + 0.5).min(outer - far + 0.5).min(1.0);
            let share = (far - inner) / (outer - inner);
            let gap = if (share - 0.62).abs() < 0.05 {
                0.25
            } else {
                1.0
            };
            let solid = 0.8 * gap * (1.0 - 0.35 * share);
            (cover > 0.0).then_some((color, solid * cover))
        });
    }

    /// Its glow reaches `glow` times as far as itself.
    fn sun(&mut self, at: [f32; 2], radius: f32, glow: f32, color: [f32; 3]) {
        let glow = radius * glow;
        self.near(at, [glow; 2], |dx, dy| {
            let far = (dx.hypot(dy) / glow).min(1.0);
            Some((color, 0.55 * (1.0 - far) * (1.0 - far)))
        });
        self.disc(at, radius, |x, y| {
            // White hot in the middle.
            let white = (1.0 - (x * x + y * y)).max(0.0).sqrt() * 0.75;
            (color.map(|part| part + (1.0 - part) * white), 1.0)
        });
    }

    fn planet(
        &mut self,
        at: [f32; 2],
        radius: f32,
        body: &Body,
        light: [f32; 2],
        ring: Option<[f32; 3]>,
    ) {
        if let Some(ring) = ring {
            self.ring(at, radius, ring, Some(false));
        }
        let ground = Ground::of(body);
        self.disc(at, radius, |x, y| {
            let up = (1.0 - x * x - y * y).max(0.0).sqrt();
            let lit = (x * light[0] + y * light[1]) * 0.85 + up * 0.5;
            let (color, glows) = ground.at(x, y, up);
            let shade = 0.1 + 0.95 * lit.max(0.0);
            (color.map(|part| part * shade.max(glows)), 1.0)
        });
        if let Some(ring) = ring {
            self.ring(at, radius, ring, Some(true));
        }
    }
}

/// What the ground of a body looks like from far away.
struct Ground {
    class: Option<SurfaceClass>,
    color: [f32; 3],
    seas: f32,
    clouds: f32,
    /// So that no two bodies have the same pattern.
    shift: f32,
}

impl Ground {
    fn of(body: &Body) -> Self {
        let surface = body.surface.as_ref();
        let letters = body.name.bytes().map(u32::from).sum::<u32>();
        Self {
            class: surface.map(|surface| surface.class.clone()),
            color: body_color(body),
            seas: surface.map_or(0.0, |surface| surface.ocean_cover as f32),
            clouds: surface.map_or(0.0, |surface| surface.cloud_cover as f32),
            shift: (letters % 97) as f32 * 1.7,
        }
    }

    /// The colour at a place on the disc, and how brightly it glows by itself.
    fn at(&self, x: f32, y: f32, up: f32) -> ([f32; 3], f32) {
        // Wrapped round the ball a little, so the edge looks farther away.
        let (u, v) = (x / (0.55 + 0.45 * up), y / (0.55 + 0.45 * up));
        let rough = cloudy(u * 2.6 + self.shift, v * 2.6 - self.shift);
        let mix = |a: [f32; 3], b: [f32; 3], share: f32| {
            let share = share.clamp(0.0, 1.0);
            [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * share)
        };
        let dark = |share: f32| self.color.map(|part| part * share);
        let mut color = dark(0.75 + 0.5 * rough);
        match self.class {
            Some(SurfaceClass::GasGiant | SurfaceClass::IceGiant) => {
                let strong = if self.class == Some(SurfaceClass::GasGiant) {
                    0.3
                } else {
                    0.1
                };
                let bands = (v * 11.0 + 1.6 * rough + self.shift).sin();
                return (dark(0.9 + strong * bands), 0.0);
            }
            Some(SurfaceClass::Lava) => {
                let crack = 1.0 - ((rough - 0.5).abs() * 9.0).min(1.0);
                let hot = mix(dark(0.35), [1.0, 0.55, 0.15], crack);
                return (hot, 0.9 * crack);
            }
            Some(SurfaceClass::Earthlike) => {
                let land = mix(
                    [0.35, 0.5, 0.25],
                    [0.6, 0.5, 0.33],
                    cloudy(u * 5.0, v * 5.0),
                );
                let is_land = (rough - 0.28 - 0.35 * self.seas) * 14.0;
                color = mix(self.color, land, is_land);
            }
            _ => {}
        }
        if matches!(
            self.class,
            Some(SurfaceClass::Earthlike | SurfaceClass::Rocky)
        ) {
            // Ice at both ends.
            color = mix(
                color,
                [0.93, 0.96, 1.0],
                (y.abs() - 0.84 + 0.1 * rough) * 9.0,
            );
        }
        if self.clouds > 0.0 {
            let cloud = cloudy(u * 2.0 - 7.0 + self.shift, v * 5.0);
            color = mix(color, [1.0; 3], (cloud - 1.0 + 0.62 * self.clouds) * 3.5);
        }
        (color, 0.0)
    }
}

/// Even numbers from 0 to 1. Good enough for dots.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// A smooth pattern of patches, from 0 to 1.
fn cloudy(x: f32, y: f32) -> f32 {
    let dot = |x: i32, y: i32| {
        let mut n = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
        n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
        ((n ^ (n >> 16)) & 0xffff) as f32 / 65535.0
    };
    let patches = |x: f32, y: f32| {
        let (left, top) = (x.floor(), y.floor());
        let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
        let (u, v) = (smooth(x - left), smooth(y - top));
        let (left, top) = (left as i32, top as i32);
        let row = |y| dot(left, y) * (1.0 - u) + dot(left + 1, y) * u;
        row(top) * (1.0 - v) + row(top + 1) * v
    };
    patches(x, y) * 0.55 + patches(x * 2.1 + 9.0, y * 2.1) * 0.3 + patches(x * 4.3, y * 4.3) * 0.15
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starts::Start;

    #[test]
    fn every_start_and_every_preset_has_a_picture() {
        for start in Start::all(5) {
            let tile = system(&start.system().unwrap(), 160, 100);
            assert_eq!(tile.rgba.len(), 160 * 100 * 4);
            assert!(tile.rgba.chunks(4).all(|pixel| pixel[3] == 255));
            assert!(tile.rgba.chunks(4).any(|pixel| pixel[0] > 200));
        }
        for preset in crate::presets::built_in() {
            let tile = body(&preset.body, 40);
            assert!(
                tile.rgba.chunks(4).any(|pixel| pixel[3] > 0),
                "{}",
                preset.name
            );
        }
    }

    #[test]
    fn a_tile_of_any_size_is_fine() {
        let start = Start::QuietFamily.system().unwrap();
        for size in [1, 2, 7] {
            assert_eq!(
                system(&start, size, size).rgba.len() as u32,
                size * size * 4
            );
        }
        assert_eq!(system(&System::empty("Nothing"), 8, 8).width, 8);
    }
}
