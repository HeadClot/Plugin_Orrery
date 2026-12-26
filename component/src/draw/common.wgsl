// What the pictures of the jump share: the camera, noise, the cave of the ride
// and the streaks. Put in front of tunnel.wgsl and point.wgsl.

struct Camera {
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    position_near: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: VertexOut;
    out.position = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

// --- Noise ------------------------------------------------------------------

fn hash(at: vec3<f32>) -> f32 {
    var q = fract(at * 0.3183099 + 0.1);
    q *= 17.0;
    return fract(q.x * q.y * q.z * (q.x + q.y + q.z));
}

fn noise(x: vec3<f32>) -> f32 {
    let i = floor(x);
    var f = fract(x);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(mix(hash(i), hash(i + vec3<f32>(1.0, 0.0, 0.0)), f.x),
            mix(hash(i + vec3<f32>(0.0, 1.0, 0.0)), hash(i + vec3<f32>(1.0, 1.0, 0.0)), f.x), f.y),
        mix(mix(hash(i + vec3<f32>(0.0, 0.0, 1.0)), hash(i + vec3<f32>(1.0, 0.0, 1.0)), f.x),
            mix(hash(i + vec3<f32>(0.0, 1.0, 1.0)), hash(i + vec3<f32>(1.0, 1.0, 1.0)), f.x), f.y),
        f.z);
}

fn fbm(at: vec3<f32>) -> f32 {
    var x = at;
    var sum = 0.0;
    var part = 0.5;
    for (var i = 0; i < 5; i++) {
        sum += part * noise(x);
        x = x * 2.03 + 1.7;
        part *= 0.5;
    }
    return sum;
}

// --- The cave ---------------------------------------------------------------

// Where the middle of the passage is, this far along.
fn path(z: f32) -> vec2<f32> {
    return vec2<f32>(sin(z * 0.11) * 1.6 + sin(z * 0.047) * 1.1, cos(z * 0.083) * 1.3);
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}

// The first three seconds are open cave, with no column.
const COLUMNS_FROM: f32 = 21.0;

// How far along the ride has come.
var<private> ride_z: f32;

// How far the place is from the nearest rock.
fn cave(q: vec3<f32>) -> f32 {
    return smin(rock(q), pillars(q, ride_z), 0.75);
}

fn rock(q: vec3<f32>) -> f32 {
    let w = q.xy - path(q.z);
    let a = atan2(w.y, w.x);
    let r = length(w);
    let lump = noise(vec3<f32>(cos(a) * 1.6, sin(a) * 1.6, q.z * 0.23)) * 1.5
        + noise(vec3<f32>(cos(a) * 3.5, sin(a) * 3.5, q.z * 0.6)) * 0.45;
    let wall = 4.2 - r - lump;
    // Smooth columns cross the passage and split it, thick where they meet the wall.
    let cell = floor(q.z / 8.0);
    if (cell + 0.5) * 8.0 < COLUMNS_FROM {
        return wall;
    }
    let h = hash(vec3<f32>(cell, 7.0, 1.0));
    let z = q.z - (cell + 0.5) * 8.0;
    let turned = h * 6.283;
    var o = mat2x2<f32>(cos(turned), sin(turned), -sin(turned), cos(turned)) * w;
    // Never across the middle, where the ship is.
    // Further out in an unstable tunnel, which is flown across.
    let out = select(0.62, 2.1, storm.zap > 0.0);
    o.x -= select(-1.0, 1.0, h > 0.5) * (out + hash(vec3<f32>(cell, 2.0, 5.0)) * 0.45);
    let column = length(vec2<f32>(o.x + z * z * 0.04 * (h - 0.5), z * 0.55)) - (0.36 + o.y * o.y * 0.13);
    return smin(wall, column, 1.5);
}

fn normal_at(q: vec3<f32>) -> vec3<f32> {
    let e = vec2<f32>(0.03, -0.03);
    return normalize(e.xyy * cave(q + e.xyy) + e.yyx * cave(q + e.yyx)
        + e.yxy * cave(q + e.yxy) + e.xxx * cave(q + e.xxx));
}

// What an unstable point adds to the ride. All zero for a stable one.
struct Storm {
    // How hard it is cracking.
    zap: f32,
    // Where the traveller has steered across the passage.
    ship: vec2<f32>,
    // The pillars on their way: root and tip across the passage, then how far
    // ahead and how far grown.
    ends: array<vec4<f32>, 8>,
    ahead: array<vec2<f32>, 8>,
    pillars: i32,
}

var<private> storm: Storm;

// The nearest of the pillars of an unstable tunnel. Each is the wall itself
// stretching across the passage: a stub reaches out from either side, the two
// meet, and what is left is flared at its roots and narrow at its waist.
fn pillars(q: vec3<f32>, from_z: f32) -> f32 {
    var near = 1e3;
    for (var i = 0; i < storm.pillars; i++) {
        let z = from_z + storm.ahead[i].x;
        let grown = storm.ahead[i].y;
        if grown <= 0.0 || abs(q.z - z) > 2.5 {
            continue;
        }
        let a = storm.ends[i].xy;
        let along = storm.ends[i].zw - a;
        let w = q.xy - path(q.z);
        var part = clamp(dot(w - a, along) / max(dot(along, along), 1e-6), 0.0, 1.0);
        // How far each stub has come, as a part of the way across.
        let reach = 0.06 + 0.44 * grown;
        if part > reach && part < 1.0 - reach {
            part = select(1.0 - reach, reach, part < 0.5);
        }
        let side = min(part, 1.0 - part);
        let root = 1.0 - 2.0 * side;
        var thick = 0.2 + 0.1 * grown + 0.95 * root * root * root;
        // The growing tips are drawn out thin until they meet.
        thick *= mix(mix(0.25, 1.0, smoothstep(0.0, 0.22, reach - side)), 1.0, smoothstep(0.8, 1.0, grown));
        let lumps = (noise(q * 2.3) - 0.5) * 0.22;
        // Drawn out along the passage more than across it, like a web of the wall.
        let off = vec3<f32>(w - a - along * part, (q.z - z) * 0.75);
        near = min(near, length(off) - thick + lumps);
    }
    return near;
}

// How far off the wall seen by the last ride is, 60 where none is.
var<private> ride_depth: f32;

fn ride(local: vec3<f32>, t: f32, tint: vec3<f32>) -> vec3<f32> {
    let z = t * 7.0;
    ride_z = z;
    var eye = vec3<f32>(path(z), z);
    let forward = normalize(vec3<f32>(path(z + 5.0), z + 5.0) - eye);
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), forward));
    let up = cross(forward, right);
    let rd = normalize(forward * local.z + right * local.x + up * local.y);
    // Steering moves the traveller across the passage.
    eye = vec3<f32>(eye.xy + storm.ship, eye.z);
    var d = 0.1;
    var hit = false;
    for (var i = 0; i < 80; i++) {
        let s = cave(eye + rd * d);
        if s < 0.012 * d {
            hit = true;
            break;
        }
        d += s * 0.62;
        if d > 60.0 {
            break;
        }
    }
    ride_depth = select(60.0, d, hit);
    let pale = mix(tint, vec3<f32>(1.0), 0.38);
    // What shines from far ahead: seen between the columns it reads as glowing openings.
    var fog = 1.0 - exp(-max(d - 7.0, 0.0) * 0.15);
    let beyond = mix(tint * 0.4, pale * 0.85, smoothstep(0.35, 0.75, fbm(rd * 5.0 + vec3<f32>(0.0, 0.0, t * 0.4))));
    var c = tint * 0.012;
    if hit {
        let q = eye + rd * d;
        let n = normal_at(q);
        let facing = abs(dot(n, rd));
        let fres = pow(max(1.0 - facing, 0.0), 3.0);
        let gloss = pow(max(dot(reflect(rd, n), forward), 0.0), 10.0);
        let vein = noise(vec3<f32>((q.xy - path(q.z)) * 3.0, q.z * 0.5));
        c = tint * (0.03 + 0.10 * vein * vein) + tint * fres * 0.55 + pale * gloss * 0.9 * smoothstep(1.0, 14.0, d)
            + tint * 0.16 * max(-dot(n, forward), 0.0);
        let dir = normalize(q.xy - path(q.z));
        let streak = noise(vec3<f32>(dir * 9.0, q.z * 0.3 - t * 3.0));
        // Not on rock out in the middle of the passage, where they would fan out in
        // stripes.
        let on_wall = smoothstep(0.4, 1.4, length(q.xy - path(q.z)));
        c += tint * pow(streak, 7.0) * 0.7 * on_wall;
        // The side walls give the light: long glowing seams and patches running with the tunnel.
        let side = smoothstep(0.15, 0.85, abs(dir.x));
        let flow = fbm(vec3<f32>(dir * 2.3, q.z * 0.3 - t * 0.7));
        let seam = pow(max(1.0 - abs(2.0 * flow - 1.0), 0.0), 10.0);
        let patchy = smoothstep(0.45, 0.75, fbm(vec3<f32>(dir * 1.4 + 4.0, q.z * 0.16 - t * 0.4)));
        c += (pale * seam * 0.9 + tint * patchy * 0.4 + tint * 0.04) * (0.2 + 0.8 * side)
            * (0.7 + 0.3 * (1.0 - facing)) * (0.25 + 0.75 * on_wall);
        if storm.zap > 0.0 {
            // Lightning breaks out of the side walls and lights them: faint, so that
            // only the bolts to be dodged are bright.
            let beat = floor(t * 2.5);
            // A flash, gone almost at once, and not on every side every time.
            let flash = 0.12 + exp(-fract(t * 2.5) * 5.0) * smoothstep(0.42, 0.62, noise(vec3<f32>(dir * 1.3 + beat * 3.1, q.z * 0.1)));
            let kink = noise(vec3<f32>(dir * 11.0, q.z * 1.3)) - 0.5;
            let b = fbm(vec3<f32>(dir * 2.2 + beat * 1.7 + kink * 0.3, q.z * 0.26 + kink * 0.2));
            let line = max(1.0 - abs(2.0 * b - 1.0), 0.0);
            c += (vec3<f32>(0.6, 0.5, 0.85) * pow(line, 70.0) * 0.55 + vec3<f32>(0.4, 0.25, 0.7) * pow(line, 11.0) * 0.12)
                * storm.zap * (0.1 + 0.9 * side) * flash * 1.6;
            // A faint warm edge on a pillar, so that it is read as in the way.
            let new_rock = 1.0 - smoothstep(0.02, 0.3, pillars(q, z));
            c += vec3<f32>(0.9, 0.45, 0.25) * new_rock * fres * 0.45;
        }
    } else {
        fog = 1.0;
    }
    c = mix(c, beyond, fog);
    c += tint * 0.10 * smoothstep(3.0, 40.0, d);
    return c;
}

// Specks and short streaks rushing past.
fn specks(u: vec2<f32>, t: f32, tint: vec3<f32>) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    let a = atan2(u.y, u.x);
    let r = length(u);
    for (var i = 0; i < 3; i++) {
        let k = f32(i);
        let n = 70.0 + k * 46.0;
        let s = floor((a / 6.283 + 0.5) * n);
        let h = hash(vec3<f32>(s, k, 9.0));
        let f = fract(h * 7.0 + t * (0.7 + h * 0.9));
        let at = 0.12 + f * f * 1.3;
        let len = 0.015 + f * f * 0.16;
        let side = abs(fract((a / 6.283 + 0.5) * n) - 0.5) * r * 6.283 / n;
        c += mix(tint, vec3<f32>(1.0), 0.55) * (1.0 - smoothstep(0.0, 0.0035, side))
            * (1.0 - smoothstep(0.0, len, abs(r - at))) * step(0.72, h) * f;
    }
    return c;
}

// Keeps bright parts from burning out.
fn tone(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c / (1.0 + c * 0.22) * 1.12, vec3<f32>(0.0)), vec3<f32>(1.03));
}

// --- Lightning ---------------------------------------------------------------
// As a photograph shows it: one crinkled channel, kinked at every size from broad
// bends to tiny ones, thinning towards its end, with finer branches that lean
// forward and fork again.

// How far a channel strays to the side `h` of the way along, and how steeply, both
// as parts of its length. It starts on its root.
fn jag(h: f32, seed: f32) -> vec2<f32> {
    var sum = vec2<f32>(0.0);
    var many = 3.0;
    var wide = 0.13;
    for (var o = 0; o < 6; o++) {
        let x = h * many;
        let i = floor(x);
        var a = hash(vec3<f32>(i, seed, f32(o))) - 0.5;
        if i <= 0.0 {
            a = 0.0;
        }
        let b = hash(vec3<f32>(i + 1.0, seed, f32(o))) - 0.5;
        sum += wide * vec2<f32>(mix(a, b, x - i), many * (b - a));
        many *= 2.0;
        wide *= 0.54;
    }
    return sum;
}

// How far `q` (along, aside, in lengths of the channel) is from a channel grown
// as far as `reach` of its length.
fn channel(q: vec2<f32>, seed: f32, reach: f32) -> f32 {
    let h = clamp(q.x, 0.0, reach);
    let j = jag(h, seed);
    return length(vec2<f32>(q.x - h, (q.y - j.x) / sqrt(1.0 + j.y * j.y)));
}

struct Bolt {
    // How far from the main channel, and how far along it that is, 0 to 1.
    main: f32,
    along: f32,
    // How far from the branches: more the further from their roots, so that they
    // thin out.
    fork: f32,
}

// Where `p` is from a bolt from `a` to `b`, grown as far as `reach`.
fn bolt(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, seed: f32, reach: f32) -> Bolt {
    let ab = b - a;
    let long = max(length(ab), 1e-6);
    let e = ab / long;
    let q = vec2<f32>(dot(p - a, e), dot(p - a, vec2<f32>(-e.y, e.x))) / long;
    var out = Bolt(1e3, clamp(q.x, 0.0, 1.0), 1e3);
    if q.x < -0.5 || q.x > 1.6 || abs(q.y) > 0.8 {
        return out;
    }
    out.main = channel(q, seed, reach) * long;
    for (var k = 0; k < 7; k++) {
        let n = f32(k);
        let root = 0.07 + 0.12 * n + (hash(vec3<f32>(seed, n, 31.0)) - 0.5) * 0.09;
        if root > reach {
            continue;
        }
        let turn = (0.3 + 0.6 * hash(vec3<f32>(seed, n, 37.0))) * select(-1.0, 1.0, hash(vec3<f32>(seed, n, 41.0)) > 0.5);
        let size = (0.12 + 0.4 * hash(vec3<f32>(seed, n, 43.0))) * (1.0 - 0.55 * root);
        let rel = q - vec2<f32>(root, jag(root, seed).x);
        let r = vec2<f32>(rel.x * cos(turn) + rel.y * sin(turn), rel.y * cos(turn) - rel.x * sin(turn)) / size;
        if r.x < -0.3 || r.x > 1.4 || abs(r.y) > 0.7 {
            continue;
        }
        let branch = seed + 17.0 * n + 1.0;
        let grown = clamp((reach - root) / size, 0.0, 1.0);
        out.fork = min(out.fork, channel(r, branch, grown) * size * long * (1.0 + 1.4 * clamp(r.x, 0.0, 1.0)));
        // And that forks once more.
        if grown > 0.4 {
            let again = select(0.75, -0.75, k % 2 == 0);
            let at = r - vec2<f32>(0.4, jag(0.4, branch).x);
            let t = vec2<f32>(at.x * cos(again) + at.y * sin(again), at.y * cos(again) - at.x * sin(again)) / 0.5;
            let d = channel(t, branch + 5.0, clamp((grown - 0.4) / 0.5, 0.0, 1.0)) * 0.5;
            out.fork = min(out.fork, d * size * long * (2.2 + 2.0 * clamp(t.x, 0.0, 1.0)));
        }
    }
    return out;
}

// The light of a bolt that has struck, from how far it is on screen (in heights of
// the view): a thin white core, a close blue glow and a wide faint one.
fn bolt_light(main: f32, along: f32, fork: f32) -> vec3<f32> {
    let thick = 0.0022 * (1.0 - 0.6 * along);
    let core = main / thick;
    let thin = fork / 0.0009;
    return vec3<f32>(0.96, 0.97, 1.0) * (exp(-core * core) * 2.2 + exp(-thin * thin) * 0.9)
        + vec3<f32>(0.6, 0.62, 1.0) * (exp(-main / 0.007) * 0.55 + exp(-fork / 0.004) * 0.25)
        + vec3<f32>(0.38, 0.28, 0.85) * exp(-main / 0.045) * 0.22;
}
