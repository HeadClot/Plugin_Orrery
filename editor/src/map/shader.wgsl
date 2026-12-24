// Everything the map draws is one instance of this: a line, a letter, a ball, a
// star, a glow, a ring, a diamond, a square or an oval. Edges are smooth, so nothing needs more
// than one sample a pixel. `apply_contrast_and_gamma_correction` is the UI's
// own, added to the end of this file, so letters look like those elsewhere.

struct Globals {
    viewport: vec2<f32>,
    contrast: f32,
    pad: f32,
    gamma_ratios: vec4<f32>,
}

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var letters: texture_2d<f32>;

const LINE: u32 = 0u;
const LETTER: u32 = 1u;
const BALL: u32 = 2u;
const STAR: u32 = 3u;
const GLOW: u32 = 4u;
const RING: u32 = 5u;
const DIAMOND: u32 = 6u;
const SQUARE: u32 = 7u;
const OVAL: u32 = 8u;

// How far a star's glow reaches, in star radii.
const GLOW_REACH: f32 = 3.4;
// The night side of a ball.
const NIGHT: vec3<f32> = vec3<f32>(0.039, 0.051, 0.078);

struct Instance {
    // Line: both ends. Letter: left, top, width, height. The rest: the middle,
    // then the radius, and for an oval its height over its width.
    @location(0) place: vec4<f32>,
    @location(1) color: vec4<f32>,
    // Kind; line and ring: width. Oval: the radius of its hole. Letter: where it is in `letters`. Ball: the
    // direction of the light, or zero for a flat disc.
    @location(2) extra: vec4<f32>,
}

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) place: vec4<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @location(2) @interpolate(flat) extra: vec4<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, instance: Instance) -> Varying {
    let place = instance.place;
    let kind = u32(instance.extra.x);
    var low: vec2<f32>;
    var high: vec2<f32>;
    if kind == LINE {
        let reach = vec2<f32>(instance.extra.y * 0.5 + 1.0);
        low = min(place.xy, place.zw) - reach;
        high = max(place.xy, place.zw) + reach;
    } else if kind == LETTER {
        low = place.xy;
        high = place.xy + place.zw;
    } else {
        var reach = place.z + 1.0;
        if kind == STAR {
            reach = place.z * GLOW_REACH;
        } else if kind == RING {
            reach = place.z + instance.extra.y * 0.5 + 1.0;
        }
        low = place.xy - vec2<f32>(reach);
        high = place.xy + vec2<f32>(reach);
    }
    // Nothing outside the map is filled in, however big the shape is.
    low = clamp(low, vec2<f32>(0.0), globals.viewport);
    high = clamp(high, low, globals.viewport);
    let corner = vec2<f32>(f32(vertex & 1u), f32(vertex >> 1u));
    let pixel = mix(low, high, corner);
    var out: Varying;
    out.position = vec4<f32>(
        pixel / globals.viewport * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0),
        0.0,
        1.0,
    );
    out.place = place;
    out.color = instance.color;
    out.extra = instance.extra;
    return out;
}

// How much of a pixel is covered whose middle is `off` outside an edge.
fn cover(off: f32) -> f32 {
    return clamp(0.5 - off, 0.0, 1.0);
}

fn line(pixel: vec2<f32>, in: Varying) -> f32 {
    let along = in.place.zw - in.place.xy;
    let size = max(length(along), 0.0001);
    let ahead = along / size;
    let start = pixel - in.place.xy;
    let part = dot(start, ahead);
    // Straight ends: where two pieces meet, no pixel is drawn twice.
    if part < 0.0 || part >= size {
        return 0.0;
    }
    let off = abs(start.x * ahead.y - start.y * ahead.x);
    return cover(off - in.extra.y * 0.5);
}

fn star(local: vec2<f32>, radius: f32, color: vec4<f32>) -> vec4<f32> {
    let far = length(local) / max(radius, 0.0001);
    let glow = 0.53 * clamp((GLOW_REACH - far) / (GLOW_REACH - 0.6), 0.0, 1.0);
    let disc = mix(vec3<f32>(1.0), color.rgb, clamp(far / 0.55, 0.0, 1.0));
    let solid = cover(length(local) - radius);
    return vec4<f32>(mix(color.rgb, disc, solid), color.a * mix(glow, 1.0, solid));
}

fn ball(local: vec2<f32>, radius: f32, color: vec4<f32>, light: vec2<f32>) -> vec4<f32> {
    var shade = 0.0;
    if dot(light, light) > 0.0 {
        // Fully lit round the point nearest the light, and darker towards a
        // circle a little bigger than the ball.
        let day = light * 0.75;
        let away = local / max(radius, 0.0001) - day;
        let far = max(length(away), 0.0001);
        let slope = dot(day, away) / far;
        let edge = sqrt(slope * slope + 1.7 * 1.7 - dot(day, day)) - slope;
        shade = clamp((far / edge - 0.5) * 2.0, 0.0, 1.0);
    }
    return vec4<f32>(mix(color.rgb, NIGHT, shade), color.a * cover(length(local) - radius));
}

@fragment
fn fs_main(in: Varying) -> @location(0) vec4<f32> {
    let pixel = in.position.xy;
    let kind = u32(in.extra.x);
    let local = pixel - in.place.xy;
    let radius = in.place.z;
    if kind == LINE {
        return vec4<f32>(in.color.rgb, in.color.a * line(pixel, in));
    }
    if kind == LETTER {
        let texel = vec2<i32>(in.extra.yz + floor(local));
        let ink = apply_contrast_and_gamma_correction(
            textureLoad(letters, texel, 0).r, in.color.rgb, globals.contrast, globals.gamma_ratios);
        return vec4<f32>(in.color.rgb, in.color.a * ink);
    }
    if kind == BALL {
        return ball(local, radius, in.color, in.extra.yz);
    }
    if kind == STAR {
        return star(local, radius, in.color);
    }
    if kind == GLOW {
        let left = clamp(1.0 - length(local) / max(radius, 0.0001), 0.0, 1.0);
        return vec4<f32>(in.color.rgb, in.color.a * left * left);
    }
    if kind == RING {
        let off = abs(length(local) - radius) - in.extra.y * 0.5;
        return vec4<f32>(in.color.rgb, in.color.a * cover(off));
    }
    if kind == SQUARE {
        let off = max(abs(local.x), abs(local.y)) - radius;
        return vec4<f32>(in.color.rgb, in.color.a * cover(off));
    }
    if kind == OVAL {
        let round = vec2<f32>(local.x, local.y / max(in.place.w, 0.01));
        var ink = cover(length(round) - radius);
        if in.extra.y > 0.0 {
            ink = ink * (1.0 - cover(length(round) - in.extra.y));
        }
        return vec4<f32>(in.color.rgb, in.color.a * ink);
    }
    let off = (abs(local.x) + abs(local.y) - radius) * 0.7071;
    return vec4<f32>(in.color.rgb, in.color.a * cover(off));
}
