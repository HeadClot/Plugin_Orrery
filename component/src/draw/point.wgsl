// A jump point from outside, carried over from the mock-up in
// specs/005-jump-points: a thick cloud of gas round a ball of bent space, with a
// swirl of gas and a glowing shell round the ball. Through the ball the ride is
// seen, squeezed, and it opens out as the ball grows until it is exactly the view
// of the tunnel, so that there is nothing to cut between.
//
// Everything is measured in units of the ball's radius, from the ball's middle.
// Far away the unit grows with the distance, so that the point never gets too
// small to be seen.

struct Point {
    // The ball's middle, in frame coordinates, and the unit in metres.
    centre_unit: vec4<f32>,
    // Its colour, and seconds for what moves.
    colour_seconds: vec4<f32>,
    // x: how awake it is. y: how much of it shows. z: the ball's real radius in
    // metres. w: what is nearer than this, in metres, stays to be seen.
    state: vec4<f32>,
    // x: 1 if the frame stores light (sRGB). y: how thick the cloud is round a
    // traveller who has just come out, 0 to 1. z: how large the gas cloud is,
    // against the usual. w: how unstable it is, 0 for a stable point.
    frame: vec4<f32>,
    // x: how shut an unstable point looks, 0 to 1. y: the bolt coming for a
    // straying ship: below 0 none, up to 1 its warning, then 1 and the seconds
    // since it struck. z: which bolt. w: what surrounds the opening: 0 dark
    // ring, 1 clear glass, 2 glowing skin, 3 no ball, 4 swirling threads.
    storm: vec4<f32>,
    // Which way the lane of buoys leads, and in w how many pairs it has.
    front_buoys: vec4<f32>,
    // x: 1 with calm jumps. y: the quality, 1 to 3.
    comfort: vec4<f32>,
}

@group(0) @binding(1) var<uniform> point: Point;
@group(0) @binding(2) var scene_depth: texture_depth_2d;
@group(0) @binding(3) var point_picture: texture_2d<f32>;
@group(0) @binding(4) var point_sampler: sampler;

// Where each pixel starts its steps, from 0 to 1: spread evenly between
// neighbours, so that it reads as smooth where a random start reads as grain.
fn even_offset(at: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(at, vec2<f32>(0.06711056, 0.00583715))));
}

fn turn(a: f32) -> mat2x2<f32> {
    return mat2x2<f32>(cos(a), sin(a), -sin(a), cos(a));
}

fn ray_at(ndc: vec2<f32>) -> vec3<f32> {
    let far = camera.inv_view_proj * vec4<f32>(ndc, 0.5, 1.0);
    return normalize(far.xyz / far.w - camera.position_near.xyz);
}

// How far away the scene is along this pixel, in metres.
fn scene_distance(uv: vec2<f32>) -> f32 {
    let size = textureDimensions(scene_depth);
    let texel = min(vec2<u32>(uv * vec2<f32>(size)), size - vec2<u32>(1u));
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let surface = camera.inv_view_proj * vec4<f32>(ndc, textureLoad(scene_depth, texel, 0), 1.0);
    if abs(surface.w) <= 1e-12 {
        return 1e30;
    }
    return distance(surface.xyz / surface.w, camera.position_near.xyz);
}

// A right-handed view with `ahead` in front: the rows are right, up and ahead.
fn view_of(ahead: vec3<f32>) -> mat3x3<f32> {
    var right = cross(ahead, vec3<f32>(0.0, 1.0, 0.0));
    if length(right) < 0.001 {
        right = vec3<f32>(1.0, 0.0, 0.0);
    }
    right = normalize(right);
    return mat3x3<f32>(right, cross(right, ahead), ahead);
}

// --- The gas ----------------------------------------------------------------

// How far the gas reaches, in units of the ball. It never ends inside the hollow
// round the ball.
fn cloud_reach() -> f32 {
    return max(13.0 * point.frame.z, 2.8);
}

// How much larger the billows are than usual. A small cloud keeps small ones from
// turning to grain.
fn billow_size() -> f32 {
    return max(point.frame.z, 0.5);
}

// How thick the gas is at a place. `toward` points from the ball to the eye, and
// `facing` is how much the eye looks at the ball, from 0 to 1. Without `fine`,
// the smallest lobes are left out: enough for a shadow, and cheaper.
fn gas_at(at: vec3<f32>, toward: vec3<f32>, facing: f32, draw: f32, fine: bool) -> f32 {
    let r = length(at);
    // A great ball of gas, hollow round the point.
    var shape = (1.0 - smoothstep(cloud_reach() * 0.23, cloud_reach(), r)) * smoothstep(1.1, 2.6, r);
    // A funnel is left open to fly down. Flying away from the point there is none:
    // the traveller comes out into the cloud.
    let along = dot(at, toward);
    let funnel = smoothstep(0.0, 1.6, length(at - toward * along) - (0.7 + max(along, 0.0) * 0.17));
    shape *= mix(1.0, funnel, facing);
    if shape <= 0.0 {
        return 0.0;
    }
    let time = point.colour_seconds.w;
    // Drawn round and inwards.
    let angle = draw * 2.4 / (r + 1.2) - time * 0.05;
    let q = at * cos(angle) + cross(toward, at) * sin(angle) + toward * along * (1.0 - cos(angle));
    var x = q * (0.4 / billow_size()) + vec3<f32>(0.0, 0.0, time * 0.03);
    x += (noise(x * 0.7) - 0.5) * 1.8;
    // Folding the smaller noises about their middle makes rounded lobes with
    // creases between them, as in a heaped cloud.
    var n = noise(x) * 0.62 + abs(noise(x * 2.2 + 1.7) * 2.0 - 1.0) * 0.3;
    if fine {
        n += abs(noise(x * 4.6 + 4.1) * 2.0 - 1.0) * 0.11;
    } else {
        n += 0.033;
    }
    return smoothstep(0.43, 0.63, n) * shape;
}

// --- Lights in the gas -------------------------------------------------------
// Every point has soft pops of light deep in its billows. In an unstable one they
// are lightning, as in the ash cloud of an erupting volcano: short forked bolts,
// each lighting what is round it from within.

// The bolts there are at once, and how often each comes again: together they
// flash no more than three times a second.
const FLASHES: i32 = 3;
const FLASH_EVERY: f32 = 2.0;

struct Flash {
    // The two ends, in units of the ball.
    a: vec3<f32>,
    b: vec3<f32>,
    // How bright it is now, 0 when dark.
    power: f32,
    seed: f32,
}

var<private> flashes: array<Flash, 3>;

// Far out in the billows there are brief small pops too, fainter than those near
// the way in, and never with a bolt. Each comes again after so many seconds: with
// the flashes above that is still under three a second.
const POPS: i32 = 4;
const POP_EVERY: f32 = 3.2;

struct Pop {
    at: vec3<f32>,
    power: f32,
}

var<private> pops: array<Pop, 4>;

fn pop_outer(time: f32, unstable: f32) {
    for (var i = 0; i < POPS; i++) {
        let clock = time + f32(i) * POP_EVERY / f32(POPS);
        let seed = floor(clock / POP_EVERY) * 17.0 + f32(i) * 7.0 + 101.0;
        // Not on the beat.
        let since = fract(clock / POP_EVERY) * POP_EVERY - hash(vec3<f32>(seed, 4.0, 4.0)) * 2.0;
        var power = 0.0;
        if since >= 0.0 {
            power = mix(0.3, 0.5, min(unstable * 1.4, 1.0)) * smoothstep(0.0, 0.05, since) * exp(-max(since - 0.05, 0.0) * 7.0);
        }
        // Mostly round the sides of the cloud, not straight in front or behind.
        let way = normalize((scattered(seed, 5.0) + vec3<f32>(1e-3)) * vec3<f32>(1.0, 1.0, 0.5));
        pops[i] = Pop(way * cloud_reach() * (0.45 + 0.3 * hash(vec3<f32>(seed, 6.0, 6.0))), power);
    }
}

fn scattered(seed: f32, n: f32) -> vec3<f32> {
    return vec3<f32>(hash(vec3<f32>(seed, n, 1.0)), hash(vec3<f32>(seed, n, 2.0)), hash(vec3<f32>(seed, n, 3.0))) - 0.5;
}

fn strike_gas(time: f32, unstable: f32) {
    let wide = max(point.frame.z, 0.35);
    for (var i = 0; i < FLASHES; i++) {
        let clock = time + f32(i) * FLASH_EVERY / f32(FLASHES);
        let seed = floor(clock / FLASH_EVERY) * 13.0 + f32(i) * 5.0;
        // Not on the beat.
        let since = fract(clock / FLASH_EVERY) * FLASH_EVERY - hash(vec3<f32>(seed, 4.0, 4.0)) * 1.2;
        var power = 0.0;
        if since >= 0.0 {
            power = exp(-since * 9.0) + 0.65 * exp(-max(since - 0.17, 0.0) * 8.0) * step(0.17, since);
        }
        let a = normalize(scattered(seed, 5.0) + vec3<f32>(1e-3)) * (2.3 + 3.2 * hash(vec3<f32>(seed, 6.0, 6.0))) * wide;
        let b = a + normalize(scattered(seed, 7.0) + vec3<f32>(1e-3)) * (1.3 + 1.4 * hash(vec3<f32>(seed, 8.0, 8.0))) * wide;
        if unstable > 0.0 {
            power *= min(unstable * 1.4, 1.0);
        } else {
            // A stable point only glows: it swells quickly and dies away softly.
            power = 0.0;
            if since >= 0.0 {
                power = 0.4 * smoothstep(0.0, 0.1, since) * exp(-max(since - 0.1, 0.0) * 4.0);
            }
        }
        flashes[i] = Flash(a, b, power * (1.0 - 0.6 * point.comfort.x), seed);
    }
}

// The light the bolts throw on the gas at `q`.
fn flash_light(q: vec3<f32>) -> vec3<f32> {
    var light = 0.0;
    for (var i = 0; i < FLASHES; i++) {
        if flashes[i].power > 0.01 {
            let off = q - (flashes[i].a + flashes[i].b) * 0.5;
            light += flashes[i].power * exp(-dot(off, off) * 0.16 / max(point.frame.z * point.frame.z, 0.12));
        }
    }
    for (var i = 0; i < POPS; i++) {
        if pops[i].power > 0.01 {
            let off = q - pops[i].at;
            light += pops[i].power * exp(-dot(off, off) * 0.3 / max(point.frame.z * point.frame.z, 0.12));
        }
    }
    let pale = mix(point.colour_seconds.rgb, vec3<f32>(1.0), 0.45);
    return select(pale, vec3<f32>(0.72, 0.68, 1.0), point.frame.w > 0.0) * light * 2.6;
}

// The bolts themselves, and the ash lit round each. `p` is the place on screen,
// `view` looks at the ball from the eye, and `ash` is how much gas the eye looks
// into. A height of the view is about 1.18 of `p`.
fn gas_bolts(eye: vec3<f32>, view: mat3x3<f32>, p: vec2<f32>, ash: f32) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    for (var i = 0; i < FLASHES; i++) {
        let flash = flashes[i];
        let a = flash.a - eye;
        let b = flash.b - eye;
        let near_z = dot(a, view[2]);
        let far_z = dot(b, view[2]);
        if flash.power < 0.02 || near_z < 0.3 || far_z < 0.3 {
            continue;
        }
        let at = bolt(p, vec2<f32>(dot(a, view[0]), dot(a, view[1])) / near_z,
            vec2<f32>(dot(b, view[0]), dot(b, view[1])) / far_z, flash.seed, 1.0);
        let line = at.main / 1.18;
        c += (bolt_light(line, at.along, at.fork / 1.18)
            // The ash it is buried in lights up.
            + vec3<f32>(0.5, 0.45, 0.85) * (exp(-line / 0.05) * 0.25 + exp(-line / 0.2) * 0.2) * ash) * flash.power;
    }
    return c;
}

// The bolt that comes for a ship straying through the gas of an unstable point,
// from out in the cloud to the ship. `p` is the place on screen in heights of the
// view from its middle. A faint leader warns of it first.
fn stray_bolt(p: vec2<f32>) -> vec3<f32> {
    let phase = point.storm.y;
    let seed = point.storm.z;
    let angle = 0.35 + 2.4 * hash(vec3<f32>(seed, 9.0, 9.0));
    let from_cloud = vec2<f32>(cos(angle), sin(angle)) * 0.95;
    let ship = vec2<f32>((hash(vec3<f32>(seed, 8.0, 8.0)) - 0.5) * 0.3, -0.24);
    if phase < 1.0 {
        let reach = floor(phase * 12.0) / 12.0;
        let at = bolt(p, from_cloud, ship, seed, reach);
        let creep = vec3<f32>(0.62, 0.55, 1.0);
        let thread = at.main / 0.0012;
        let twig = at.fork / 0.0008;
        let tip = length(p - mix(from_cloud, ship, reach));
        return creep * (exp(-thread * thread) * 0.8 + exp(-twig * twig) * 0.5 + exp(-at.main / 0.01) * 0.15)
            + vec3<f32>(0.9, 0.85, 1.0) * exp(-tip / 0.015) * 0.7;
    }
    let since = phase - 1.0;
    let power = exp(-since * 6.0) * 1.6 + exp(-max(since - 0.3, 0.0) * 8.0) * step(0.3, since);
    let at = bolt(p, from_cloud, ship, seed, 1.0);
    // And the view reddens at its edges, less with calm jumps.
    let soft = 1.0 - 0.6 * point.comfort.x;
    return (bolt_light(at.main / 1.6, at.along, at.fork / 1.6) * power
        + vec3<f32>(0.5, 0.06, 0.12) * exp(-since * 4.0) * smoothstep(0.2, 0.9, length(p))) * soft;
}

struct Gas {
    near: vec3<f32>,
    far: vec3<f32>,
    // How much comes through the near and the far gas.
    through_near: f32,
    through_far: f32,
}

// Walks one ray through the gas, keeping what lies beyond the ball apart from
// what hangs in front of it.
fn volume(ro: vec3<f32>, rd: vec3<f32>, toward: vec3<f32>, facing: f32, stop: f32, draw: f32, jitter: f32) -> Gas {
    var gas = Gas(vec3<f32>(0.0), vec3<f32>(0.0), 1.0, 1.0);
    let mid = -dot(ro, rd);
    let miss2 = dot(ro, ro) - mid * mid;
    let half_chord = sqrt(max(cloud_reach() * cloud_reach() - miss2, 0.0));
    let start = max(mid - half_chord, 0.15);
    let end = min(mid + half_chord, stop);
    if point.frame.z <= 0.0 || half_chord <= 0.0 || end <= start {
        return gas;
    }
    let tint = point.colour_seconds.rgb;
    let pale = mix(tint, vec3<f32>(0.8, 0.88, 0.95), 0.45);
    // The steps are shortest where the ray passes nearest the ball, which is
    // where grain would show.
    let close = clamp(mid, start, end);
    var from_here = start - close;
    // 40 steps at high quality, 30 at medium, 20 at low.
    let steps = 10 + 10 * i32(point.comfort.y);
    for (var i = 0; i < steps; i++) {
        // Nothing further can show.
        if gas.through_near < 0.05 {
            break;
        }
        let v = mix(start - close, end - close, f32(i + 1) / f32(steps));
        let reach = select(end - close, close - start, v < 0.0);
        let to_here = v * (0.3 + 0.7 * abs(v) / max(reach, 1e-4));
        let ds = to_here - from_here;
        let t = close + from_here + ds * jitter;
        from_here = to_here;
        let q = ro + rd * t;
        let den = gas_at(q, toward, facing, draw, true);
        if den > 0.002 {
            let r = length(q);
            // The point is the lamp. What gas lies between it and here shades this
            // place, and where the gas ends on the side facing it there is a
            // bright ragged edge: dark bodies with lit rims, as in a nebula.
            var lit = 0.0;
            var rim = 0.0;
            if min(gas.through_near, gas.through_far) > 0.06 {
                let inward = -q / r * billow_size();
                let close_by = gas_at(q + inward * 0.35, toward, facing, draw, false);
                let further = gas_at(q + inward * 1.4, toward, facing, draw, false);
                lit = exp(-(close_by * 0.8 + further * 1.3) * 1.4);
                rim = clamp((den - close_by) * 1.2, 0.0, 1.0);
            }
            let reaches = exp(-r * 0.15 / billow_size());
            let colour = tint * (0.02 + 0.07 * reaches)
                + (tint * 0.6 + pale * 0.25 * reaches) * lit * (0.17 + 0.42 * reaches)
                + (tint * 0.5 + pale * 0.8) * rim * (0.22 + 0.5 * reaches) * (0.4 + 0.6 * lit);
            // Not right before the eye, where it would white the view out.
            let glow = colour + flash_light(q) * (0.3 + 0.9 * lit) * smoothstep(0.5, 3.5, t);
            let a = (1.0 - exp(-den * ds * 1.4 / billow_size())) * smoothstep(0.15, 1.6, t);
            if t <= mid {
                gas.near += gas.through_near * a * glow;
                gas.through_near *= 1.0 - a;
            } else {
                gas.far += gas.through_far * a * glow;
                gas.through_far *= 1.0 - a;
            }
        }
    }
    return gas;
}

// The cloud all round a traveller who has just come out of the point: billows lit
// from ahead, with fine wisps over them.
fn veil_at(ray: vec3<f32>, ahead: vec3<f32>) -> vec3<f32> {
    let tint = point.colour_seconds.rgb;
    let pale = mix(tint, vec3<f32>(0.8, 0.88, 0.95), 0.45);
    var p = ray * 2.2 + vec3<f32>(0.0, 0.0, point.colour_seconds.w * 0.05);
    let warp = vec3<f32>(noise(p * 1.3), noise(p * 1.3 + 5.2), noise(p * 1.3 + 9.1)) - 0.5;
    p += warp * 1.6;
    let n = fbm(p);
    let lit = fbm(p + vec3<f32>(0.0, 0.16, 0.0));
    let fine = fbm(ray * 8.0 + warp * 5.0);
    let thick = smoothstep(0.28, 0.72, n + (fine - 0.5) * 0.35);
    let side = clamp((n - lit) * 5.0 + 0.45, 0.0, 1.0);
    let glow = pow(max(dot(ray, ahead), 0.0), 4.0);
    var c = tint * (0.16 + 0.14 * glow);
    let billow = tint * (0.1 + 0.55 * side * side + 0.4 * glow) + pale * pow(side, 4.0) * (0.2 + 0.6 * glow);
    c = mix(c, billow, thick * 0.93);
    let wisp = pow(max(1.0 - abs(2.0 * fbm(ray * 5.0 + warp * 4.0) - 1.0), 0.0), 4.0);
    return c + pale * wisp * (0.14 + 0.3 * glow);
}

// --- The ball ---------------------------------------------------------------

struct Halo {
    front: vec3<f32>,
    behind: vec3<f32>,
}

// A swirl of gas in a thick, tilted disc round the ball, split into what is in
// front of it and behind. In the ball's own view: the eye is on -z.
fn halo_at(ro: vec3<f32>, rd: vec3<f32>, jitter: f32) -> Halo {
    var halo = Halo(vec3<f32>(0.0), vec3<f32>(0.0));
    let mid = -dot(ro, rd);
    let miss2 = dot(ro, ro) - mid * mid;
    let h = sqrt(max(5.29 - miss2, 0.0));
    if h <= 0.0 {
        return halo;
    }
    // Only the thin, tilted slab that holds the disc is walked: the steps are
    // then short enough for it, and leave no grain.
    let lift = (turn(0.5) * ro.yz).y;
    var climb = (turn(0.5) * rd.yz).y;
    if abs(climb) < 1e-4 {
        climb = 1e-4;
    }
    let one = (-0.55 - lift) / climb;
    let other = (0.55 - lift) / climb;
    let begin = max(mid - h, min(one, other));
    let finish = min(mid + h, max(one, other));
    if finish <= begin {
        return halo;
    }
    let time = point.colour_seconds.w;
    let tint = point.colour_seconds.rgb;
    let pale = mix(tint, vec3<f32>(1.0), 0.65);
    // 18 steps at high quality, 14 at medium, 10 at low.
    let steps = 6 + 4 * i32(point.comfort.y);
    let ds = (finish - begin) / f32(steps);
    var t = begin + ds * jitter;
    for (var i = 0; i < steps; i++) {
        var q = ro + rd * t;
        let tilted = turn(0.5) * q.yz;
        q = vec3<f32>(q.x, tilted.x, tilted.y);
        let r = length(q.xy);
        let ring = (r - 1.42) / 0.3;
        let thin = q.z / 0.26;
        let den = exp(-ring * ring - thin * thin) * smoothstep(0.98, 1.14, length(q));
        if den > 0.03 && t > 0.0 {
            let angle = atan2(q.y, q.x) + log(r + 0.05) * 2.6 - time * 0.35;
            let at = vec3<f32>(cos(angle) * 2.6, sin(angle) * 2.6, r * 2.8 - time * 0.5 + q.z * 2.0);
            let arms = noise(at) * 0.66 + noise(at * 2.3 + 3.1) * 0.34;
            let lit = mix(tint, pale, arms) * den * smoothstep(0.4, 0.74, arms) * ds * 5.0;
            if t < mid {
                halo.front += lit;
            } else {
                halo.behind += lit;
            }
        }
        t += ds;
    }
    return halo;
}

// The glow of the ball's rim: light through a thin shell, brightest where the eye
// looks along it, with veins on its near and far sides that slide past each other.
fn shell_at(ro: vec3<f32>, rd: vec3<f32>) -> vec3<f32> {
    let mid = -dot(ro, rd);
    let miss2 = dot(ro, ro) - mid * mid;
    let x = sqrt(max(miss2, 0.0));
    if x > 1.8 || mid <= 0.0 {
        return vec3<f32>(0.0);
    }
    let chord = sqrt(max(1.1236 - miss2, 0.0)) - sqrt(max(0.8649 - miss2, 0.0));
    let glow = pow(chord / 0.5, 2.6) + exp(-max(x - 1.04, 0.0) * 15.0) * step(0.93, x) * 0.3;
    let half_chord = sqrt(max(1.0 - miss2, 0.0));
    let spin = point.colour_seconds.w * 0.25;
    var a = ro + rd * (mid - half_chord);
    var b = ro + rd * (mid + half_chord);
    let a_turned = turn(spin) * a.xz;
    let b_turned = turn(spin) * b.xz;
    a = vec3<f32>(a_turned.x, a.y, a_turned.y);
    b = vec3<f32>(b_turned.x, b.y, b_turned.y);
    let veins = pow(noise(a * 3.4), 3.0) + 0.6 * pow(noise(b * 3.4 + 5.0), 3.0);
    return mix(point.colour_seconds.rgb, vec3<f32>(1.0), 0.65)
        * (glow * (0.7 + 0.6 * noise(a * 2.2 + spin)) + veins * 0.9 * step(x, 1.0) * smoothstep(0.2, 0.95, x));
}

// --- What surrounds the opening ----------------------------------------------
// Each of these is painted on the ball itself, never on the flat of the screen:
// the pattern is squeezed towards the rim, the near and far sides slide past
// each other, and it is lit from one side. In the ball's own view: the eye is on
// -z, x is right and y is up.

struct Surface {
    // Where the eye's ray meets the near and the far side of the ball.
    near: vec3<f32>,
    far: vec3<f32>,
    // How squarely the near side faces the eye: 0 at the rim, 1 in the middle.
    facing: f32,
    // How much of the light reaches the near side, and the glint on it.
    lit: f32,
    glint: f32,
}

fn surface_of(ro: vec3<f32>, rd: vec3<f32>) -> Surface {
    let mid = -dot(ro, rd);
    let half_chord = sqrt(max(1.0 - (dot(ro, ro) - mid * mid), 0.0));
    let near = normalize(ro + rd * (mid - half_chord));
    let far = normalize(ro + rd * (mid + half_chord));
    let lamp = normalize(vec3<f32>(-0.55, 0.6, -0.55));
    let lit = 0.35 + 0.65 * clamp(dot(near, lamp) * 0.7 + 0.45, 0.0, 1.0);
    let glint = pow(max(dot(reflect(rd, near), lamp), 0.0), 40.0);
    return Surface(near, far, max(dot(near, -rd), 0.0), lit, glint);
}

// Clear glass: the cloud behind, bent twice on its way through a solid ball.
fn glass_fill(ro: vec3<f32>, rd: vec3<f32>, view: mat3x3<f32>) -> vec3<f32> {
    let ball = surface_of(ro, rd);
    let inward = refract(rd, ball.near, 0.75);
    let leaves = normalize(ball.near - inward * 2.0 * dot(ball.near, inward));
    let out = refract(inward, -leaves, 1.0 / 0.75);
    // All of it thrown back inside, at the very rim.
    let bent = normalize(select(reflect(inward, -leaves), out, dot(out, out) > 0.5));
    let world = view[0] * bent.x + view[1] * bent.y + view[2] * bent.z;
    let tint = point.colour_seconds.rgb;
    let pale = mix(tint, vec3<f32>(1.0), 0.65);
    let fresnel = pow(1.0 - ball.facing, 2.5);
    return veil_at(world, view[2]) * (0.3 + 0.8 * min(point.frame.z, 1.0)) * (0.55 + 0.45 * ball.facing)
        + pale * (fresnel * 0.75 * ball.lit + ball.glint * 0.9);
}

// Turned about a tilted axis, so that the two sides are seen to travel.
fn rolled(at: vec3<f32>, spin: f32) -> vec3<f32> {
    let tipped = turn(0.45) * at.yz;
    let round = turn(spin) * vec2<f32>(at.x, tipped.y);
    return vec3<f32>(round.x, tipped.x, round.y);
}

// Glowing skin: a shell of slow fire, bright in clots and veins.
fn skin_clots(at: vec3<f32>) -> f32 {
    let warp = vec3<f32>(noise(at * 2.0), noise(at * 2.0 + 5.2), noise(at * 2.0 + 9.1)) - 0.5;
    return fbm(at * 3.1 + warp * 2.2);
}

fn skin_fill(ro: vec3<f32>, rd: vec3<f32>) -> vec3<f32> {
    let ball = surface_of(ro, rd);
    let spin = point.colour_seconds.w * 0.3;
    let front = skin_clots(rolled(ball.near, spin));
    // The same way round, so on screen it travels against the near side.
    let back = skin_clots(rolled(ball.far, spin) + vec3<f32>(3.7));
    let tint = point.colour_seconds.rgb;
    let pale = mix(tint, vec3<f32>(1.0), 0.65);
    let clots = smoothstep(0.25, 0.6, front);
    let under = smoothstep(0.28, 0.62, back);
    let behind = mix(tint * 0.45, tint * 0.95, under);
    let over = mix(behind, mix(tint * 1.05, pale * 1.5, smoothstep(0.42, 0.72, front)), clots);
    // It gives light of its own, so its shaded side is never dark.
    return over * (0.6 + 0.5 * ball.lit) + pale * (pow(1.0 - ball.facing, 2.0) * 0.7 * ball.lit + ball.glint * 0.6);
}

// Swirling threads: strands of light wrapped round the ball, winding towards a
// pole a little off the middle. `seen` is what lies behind them.
fn threads_at(at: vec3<f32>, turning: f32) -> f32 {
    let pole = normalize(vec3<f32>(0.22, 0.26, -0.94));
    let side = normalize(cross(pole, vec3<f32>(0.0, 1.0, 0.0)));
    let up = cross(side, pole);
    let down = acos(clamp(dot(at, pole), -1.0, 1.0));
    let wound = atan2(dot(at, up), dot(at, side)) + down * 2.4 - turning;
    let strand = fbm(vec3<f32>(cos(wound) * 3.5, sin(wound) * 3.5, down * 1.3));
    return pow(smoothstep(0.28, 0.66, strand), 2.0);
}

fn thread_fill(ro: vec3<f32>, rd: vec3<f32>, seen: vec3<f32>) -> vec3<f32> {
    let ball = surface_of(ro, rd);
    let time = point.colour_seconds.w;
    let tint = point.colour_seconds.rgb;
    let pale = mix(tint, vec3<f32>(1.0), 0.65);
    let front = threads_at(ball.near, time * 0.9);
    // The far side, mirrored, so that its strands cross the near ones.
    let back = threads_at(vec3<f32>(-ball.far.x, ball.far.y, -ball.far.z), time * 0.6 + 2.0);
    let under = seen * 0.55 + tint * back * 0.55;
    return under * (1.0 - front * 0.6) + pale * front * 1.45 * ball.lit
        + pale * (pow(1.0 - ball.facing, 3.0) * 0.6 + ball.glint * 0.8);
}

// --- The buoys --------------------------------------------------------------

// Two rows of lamps that lead to the mouth, at their real size and place: unlike
// the ball they are not drawn larger from far off. Dim while the point sleeps.
// When it wakes, a soft light runs down the lane towards the mouth.
fn buoys(ray: vec3<f32>, stop_m: f32) -> vec3<f32> {
    let pairs = i32(point.front_buoys.w);
    var c = vec3<f32>(0.0);
    if pairs <= 0 {
        return c;
    }
    let ahead = point.front_buoys.xyz;
    let across = view_of(ahead)[0];
    let ball = point.state.z;
    let from_eye = point.centre_unit.xyz - camera.position_near.xyz;
    let awake = point.state.x;
    let time = point.colour_seconds.w;
    let pale = mix(point.colour_seconds.rgb, vec3<f32>(1.0), 0.5);
    for (var i = 0; i < pairs; i++) {
        let along = ahead * ball * (3.0 + 2.6 * f32(i));
        // Once a second and a half for each lamp, the nearer the mouth the later.
        let wave = pow(0.5 + 0.5 * cos(time * 4.2 + f32(i) * 0.9), 6.0);
        let running = mix(wave, 0.4, point.comfort.x);
        let power = 0.3 + awake * (0.45 + 0.9 * running);
        for (var side = -1.0; side < 2.0; side += 2.0) {
            let at = from_eye + along + across * ball * 1.3 * side;
            let t = dot(at, ray);
            if t <= 0.0 || t > stop_m {
                continue;
            }
            // Sizes as the eye sees them, never smaller than a couple of pixels.
            let off = length(at - ray * t) / t;
            let size = max(ball * 0.035 / t, 0.0016);
            let core = off / size;
            let glow = off / (size * 4.0);
            c += (pale * exp(-core * core) + point.colour_seconds.rgb * exp(-glow * glow) * 0.35) * power;
        }
    }
    return c;
}

// --- The whole point --------------------------------------------------------

// Colour (already multiplied by how much it covers) and how much it covers.
@fragment
fn point_fs(in: VertexOut) -> @location(0) vec4<f32> {
    let unit = point.centre_unit.w;
    let eye = (camera.position_near.xyz - point.centre_unit.xyz) / unit;
    let time = point.colour_seconds.w;
    let unstable = point.frame.w;
    strike_gas(time, unstable);
    pop_outer(time, unstable);
    // It nearly shuts.
    let narrow = 1.0 - 0.6 * point.storm.x;
    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let ray = ray_at(ndc);
    let far_off = length(eye);
    let toward = eye / max(far_off, 1e-4);
    let stop = scene_distance(in.uv) / unit;
    // The ball alone narrows: the gas stays put.
    let ball_eye = eye / narrow;
    let ball_off = far_off / narrow;
    let tint = point.colour_seconds.rgb;
    let pale = mix(tint, vec3<f32>(1.0), 0.65);
    let awake = point.state.x;
    let jitter = even_offset(in.position.xy);

    // The ball's radius on screen, as a part of the view's height.
    var radius = 20.0;
    if ball_off > 1.001 {
        radius = min(0.85 / sqrt(ball_off * ball_off - 1.0), 20.0);
    }

    let mid = -dot(ball_eye, ray);
    let miss2 = dot(ball_eye, ball_eye) - mid * mid;
    let inside_ball = ball_off <= 1.02;
    var x = sqrt(max(miss2, 0.0));
    if inside_ball {
        x = 0.0;
    } else if mid <= 0.0 {
        x = 10.0;
    }
    // The ball is not seen through what is in front of it.
    let open_way = inside_ball || (mid - 1.0) * narrow < stop;

    // Past the size where the ball fills the view, it hides all the gas it covers.
    var gas = Gas(vec3<f32>(0.0), vec3<f32>(0.0), 1.0, 1.0);
    if !(x < 0.95 && radius > 1.35) {
        let facing = smoothstep(-0.2, 0.6, dot(ray_at(vec2<f32>(0.0)), -toward));
        // Flying out, the cloud all round hides the gas, so it is not walked.
        if !(point.frame.y > 0.0 && facing <= 0.0) {
            gas = volume(eye, ray, toward, facing, stop, mix(0.3, 1.0, awake), jitter);
        }
    }

    // Back to front: far gas, halo, ball, rim, halo, near gas.
    var colour = gas.far;
    var cover = 1.0 - gas.through_far;
    let solid = smoothstep(0.055, 0.125, radius);
    let left = 1.0 - smoothstep(0.5, 1.2, radius);
    let view = view_of(-toward);
    let flat_eye = vec3<f32>(0.0, 0.0, -ball_off);
    let flat_ray = vec3<f32>(dot(ray, view[0]), dot(ray, view[1]), dot(ray, view[2]));
    var halo = Halo(vec3<f32>(0.0), vec3<f32>(0.0));
    if left > 0.0 && radius > 0.056 && open_way {
        halo = halo_at(flat_eye, flat_ray, even_offset(in.position.xy + vec2<f32>(17.0, 59.0)));
    }
    if open_way {
        // Light round the point, and a bright core while it is a speck.
        let ring = (x - 1.3) / 0.55;
        colour += halo.behind + tint * 0.3 * exp(-ring * ring) * left;
        let core = x / 0.2;
        let soft = x / 0.7;
        let edge = (x - 1.0) / 0.14;
        colour += (pale * exp(-core * core) * 1.5 + tint * 0.45 * exp(-soft * soft) + pale * exp(-edge * edge) * 0.22)
            * (1.0 - solid);
    }

    if x < 1.05 && open_way && solid > 0.0 {
        let grown = smoothstep(0.13, 1.35, radius);
        let across = sqrt(max(1.0 - x * x, 0.0));
        let angle = atan2(flat_ray.y, flat_ray.x);
        // The point opens as you come closer: a small torn hole in a dark swirling
        // skin, widening to the whole ball.
        let opened = pow(clamp((radius - 0.05) / 0.55, 0.0, 1.0), 0.6);
        let hole = mix(0.07, 1.12, opened);
        let torn = (fbm(vec3<f32>(cos(angle) * 2.3, sin(angle) * 2.3, time * 0.6)) - 0.5) * 0.32 * (1.0 - opened);
        let twist = angle + x * 4.0 - time * 0.7;
        let skin = fbm(vec3<f32>(cos(twist) * 2.2, sin(twist) * 2.2, x * 4.0 + time * 0.3));
        var inside = tint * (0.035 + 0.5 * pow(skin, 3.0));
        let shows = 1.0 - smoothstep(hole - 0.05, hole + 0.05, x + torn);
        if shows > 0.0 {
            // The ride, seen squeezed. It opens out to the true view as the ball grows,
            // and turns from facing the ball to facing where the eye looks.
            let ahead = ray_at(vec2<f32>(0.0));
            let along = view_of(normalize(mix(-toward, ahead, grown) + vec3<f32>(1e-5, 0.0, 0.0)));
            let local = vec3<f32>(dot(ray, along[0]), dot(ray, along[1]), dot(ray, along[2]));
            let flat_u = local.xy / max(local.z, 0.05) * 0.85;
            let squeezed = flat_u * mix((0.7 + 0.55 * (1.0 - across)) / radius, 1.0, grown);
            let through_ball = normalize(vec3<f32>(squeezed, 0.85));
            let dir = normalize(mix(through_ball, local, smoothstep(0.9, 1.0, grown)));
            // The ride's clock reaches 0 as the ship reaches the ball.
            let until = clamp((far_off * unit - point.state.z) / 70.0, 0.0, 600.0);
            var seen = ride(dir, -until, tint) + specks(squeezed, time, tint) * grown;
            seen *= 1.0 - 0.35 * min(dot(squeezed, squeezed), 1.4) * grown;
            inside = mix(inside, seen, shows);
        }
        // The lit lip of the opening.
        let lip = (x + torn - hole) / 0.07;
        inside += mix(tint, vec3<f32>(1.0), 0.7) * exp(-lip * lip) * 1.1 * (1.0 - opened * opened);
        inside += tint * 0.05 * (1.0 - grown);
        // How much of the pixel the ball holds.
        var held = 1.0;
        let opening = point.storm.w;
        if opening > 0.5 {
            // Something else surrounds the hole in place of the dark skin, out to
            // the rim. It is gone once the ride has taken over the view.
            let edge = max(smoothstep(hole - 0.08, hole + 0.08, x + torn), smoothstep(0.4, 0.95, x))
                * (1.0 - grown);
            var fill = vec3<f32>(0.0);
            if opening < 1.5 {
                fill = glass_fill(flat_eye, flat_ray, view);
            } else if opening < 2.5 {
                fill = skin_fill(flat_eye, flat_ray);
            } else if opening < 3.5 {
                // No ball: outside the hole, what was there already stays, with a
                // little of the cloud added so that the way in is not black.
                held = 1.0 - edge;
                colour += veil_at(ray, view[2]) * 0.4 * edge * min(point.frame.z, 1.0)
                    * (1.0 - smoothstep(0.7, 1.15, x)) * solid;
            } else {
                fill = thread_fill(flat_eye, flat_ray, colour);
            }
            if held >= 1.0 {
                inside = mix(inside, fill, edge);
            }
        }
        let ball = (1.0 - smoothstep(0.97, 1.03, x)) * solid * held;
        colour = mix(colour, inside, ball);
        cover = mix(cover, 1.0, ball);
    }

    if open_way {
        // With no ball there is no shell round it either.
        let shell = select(1.0, 0.0, abs(point.storm.w - 3.0) < 0.5);
        colour += shell_at(flat_eye, flat_ray) * (1.0 - smoothstep(0.9, 1.35, radius)) * solid * shell;
        colour += halo.front * left;
    }

    // The nearer gas passes over the ball, and is gone by the time the ride has
    // taken over the view.
    var gone = 1.0;
    if x < 1.3 {
        gone = 1.0 - smoothstep(0.35, 1.35, radius);
    }
    let through = mix(1.0, gas.through_near, gone);
    colour = colour * through + gas.near * gone;
    cover = 1.0 - (1.0 - min(cover, 1.0)) * through;
    // Gone once the ride has taken over the view.
    let outside = 1.0 - smoothstep(0.8, 1.35, radius);
    let facing_it = dot(ray, view[2]);
    if unstable > 0.0 && point.frame.z > 0.0 && outside > 0.0 && facing_it > 0.2 {
        // Thick ash in front dims a bolt; the ball is in front of those behind it.
        let bolts = gas_bolts(eye, view, vec2<f32>(dot(ray, view[0]), dot(ray, view[1])) / facing_it,
            1.0 - gas.through_near * gas.through_far)
            * outside * mix(0.35, 1.0, gas.through_near) * smoothstep(0.9, 1.15, x);
        colour += bolts;
        cover = max(cover, min(bolts.z, 1.0));
    }
    // Gone, like the gas, once the ride has taken over the view.
    let lamps = buoys(ray, stop * unit) * outside;
    colour += lamps;
    cover = max(cover, min(max(lamps.x, max(lamps.y, lamps.z)), 1.0));
    if point.frame.y > 0.0 {
        // A point with no cloud has none to come out into.
        let veil = smoothstep(0.0, 1.0, point.frame.y) * 0.95 * min(point.frame.z, 1.0);
        colour = mix(colour, veil_at(ray, ray_at(vec2<f32>(0.0))), veil);
        cover = mix(cover, 1.0, veil);
    }
    if point.storm.y >= 0.0 {
        // The screen's shape, from the rays at its edges.
        let ahead = ray_at(vec2<f32>(0.0));
        let across = ray_at(vec2<f32>(1.0, 0.0));
        let up = ray_at(vec2<f32>(0.0, 1.0));
        let shape = (length(cross(ahead, across)) / dot(ahead, across)) / (length(cross(ahead, up)) / dot(ahead, up));
        let struck = stray_bolt(vec2<f32>(ndc.x * shape, ndc.y) * 0.5);
        colour += struck;
        cover = max(cover, min(max(struck.x, struck.z), 1.0));
    }
    return vec4<f32>(colour, cover) * point.state.y;
}

// --- Over the frame ---------------------------------------------------------

@fragment
fn over_fs(in: VertexOut) -> @location(0) vec4<f32> {
    // Keep what is near: the cockpit and the ship itself.
    if scene_distance(in.uv) < point.state.w {
        discard;
    }
    // Four looks half a pixel of the small picture apart even out what is left
    // of the offsets.
    let step = 0.5 / vec2<f32>(textureDimensions(point_picture));
    var drawn = vec4<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let way = vec2<f32>(f32(i & 1) * 2.0 - 1.0, f32(i >> 1u) * 2.0 - 1.0);
        drawn += textureSampleLevel(point_picture, point_sampler, in.uv + way * step, 0.0) * 0.25;
    }
    var shown = tone(drawn.rgb);
    if point.frame.x > 0.5 {
        shown = pow(shown, vec3<f32>(2.2));
    }
    return vec4<f32>(shown, drawn.a);
}
