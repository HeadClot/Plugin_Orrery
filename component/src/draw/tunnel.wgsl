// The jump tunnel: a winding cave walked by rays, carried over from the mock-up
// in specs/005-jump-points. It is drawn in two steps. `ride_fs` draws the cave
// into a picture of its own, at most 720 high, so that the cost does not grow
// with the screen. `over_fs` lays that over the finished frame, and adds what has
// to stay sharp: the streaks, and the way out opening onto the far system.

struct Tunnel {
    // Colour of the system left, and how much of the view is covered.
    from_strength: vec4<f32>,
    // Colour of the system ahead, and seconds in the tunnel.
    to_seconds: vec4<f32>,
    // Which way the tunnel runs, and how far through it is (0 to 1).
    axis_progress: vec4<f32>,
    // x: what is nearer than this, in metres, stays to be seen. y: radius of the
    // way out, as a part of the view's height. z: how much of the way out shows
    // the far system. w: 1 if the frame stores light (sRGB), so colours must be
    // turned back from screen colours.
    keep_opening: vec4<f32>,
    // x: how hard it cracks. y: a hit just taken. zw: where the traveller steers.
    storm: vec4<f32>,
    // x: how many of `hazards` there are. y: 1 with calm jumps.
    count: vec4<f32>,
    // Pairs: the root and tip across the passage; then how far ahead, how far
    // grown, and 1 for a pillar.
    hazards: array<vec4<f32>, 16>,
}

@group(0) @binding(1) var<uniform> tunnel: Tunnel;
@group(0) @binding(2) var scene_depth: texture_depth_2d;
@group(0) @binding(3) var ride_picture: texture_2d<f32>;
@group(0) @binding(4) var ride_sampler: sampler;

// --- Where the eye looks ----------------------------------------------------

// The way this pixel looks, in the tunnel's own frame: x right, y up, z ahead.
fn look_along(uv: vec2<f32>) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let far = camera.inv_view_proj * vec4<f32>(ndc, 0.5, 1.0);
    let ray = normalize(far.xyz / far.w - camera.position_near.xyz);
    let ahead = normalize(tunnel.axis_progress.xyz);
    var right = cross(ahead, vec3<f32>(0.0, 1.0, 0.0));
    if length(right) < 0.001 {
        right = vec3<f32>(1.0, 0.0, 0.0);
    }
    right = normalize(right);
    let up = cross(right, ahead);
    return vec3<f32>(dot(ray, right), dot(ray, up), dot(ray, ahead));
}

// The colour of the tunnel: it warms half way, and turns slowly into the colour
// of where the traveller comes out.
fn tint_now() -> vec3<f32> {
    let p = tunnel.axis_progress.w;
    let warm = mix(tunnel.from_strength.rgb, vec3<f32>(0.95, 0.55, 0.75), sin(p * 3.1416) * 0.22);
    return mix(warm, tunnel.to_seconds.rgb, smoothstep(0.45, 0.97, p));
}

// Hands the pillars to the cave.
fn take_storm() {
    storm.zap = tunnel.storm.x;
    storm.ship = tunnel.storm.zw;
    storm.pillars = 0;
    for (var i = 0; i < i32(tunnel.count.x); i++) {
        let more = tunnel.hazards[i * 2 + 1];
        if more.z > 0.5 {
            storm.ends[storm.pillars] = tunnel.hazards[i * 2];
            storm.ahead[storm.pillars] = more.xy;
            storm.pillars += 1;
        }
    }
}

// The shake of an unstable tunnel.
fn shake() -> vec2<f32> {
    let t = tunnel.to_seconds.w;
    let by = vec2<f32>(noise(vec3<f32>(t * 23.0, 0.0, 0.0)), noise(vec3<f32>(0.0, t * 19.0, 0.0))) - 0.5;
    return by * tunnel.storm.x * 0.012 * (1.0 - tunnel.count.y);
}

// Lightning jumping out of the walls, to be dodged, as lightning does it. Each
// bolt lies across the passage some way ahead and comes nearer. First a faint,
// forking leader creeps out from the wall in steps: that is the warning. When it
// is across, the bright return stroke fills the main channel, the forks die away,
// and the channel strikes again, no more than three times a second.
fn strikes(u: vec2<f32>, wall: f32) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    for (var i = 0; i < i32(tunnel.count.x); i++) {
        let more = tunnel.hazards[i * 2 + 1];
        let d = more.x;
        if more.z > 0.5 || d <= 0.25 {
            continue;
        }
        let b = tunnel.hazards[i * 2].zw;
        // Its root is taken on into the rock: what is behind the wall is hidden,
        // so that the bolt is seen to break out of it.
        let a = tunnel.hazards[i * 2].xy + (tunnel.hazards[i * 2].xy - b) * 0.8;
        // The place on the bolt's plane that this pixel sees, and the size there
        // of a length on the screen.
        let p = u * d / 0.85 + tunnel.storm.zw;
        let wide = d / 0.85;
        let near = 1.0 - smoothstep(24.0, 34.0, d);
        let grow = more.y;
        // Seconds since it struck: it is across 17 short of where it began.
        let since = (15.0 - d) / 10.0;
        let struck = grow >= 1.0;
        // The leader's tip moves in jumps.
        let reach = select(floor(grow * 14.0) / 14.0, 1.0, struck);
        let seed = f32(i) * 3.7 + 0.4;
        let at = bolt(p, a, b, seed, reach);
        // How far off this place is along the eye's ray, against the wall.
        let plane = d * sqrt(1.0 + dot(u, u) / 0.7225);
        let out_of_rock = smoothstep(-0.5, 0.5, wall - plane);
        let line = at.main / wide;
        let fork = at.fork / wide;
        if struck {
            let first = exp(-since * 7.0);
            let again = exp(-fract(since * 2.8) * 6.0) * step(0.35, since);
            let power = 0.35 + 1.1 * first + 0.55 * again;
            // The branches die first.
            // Calm jumps: the stroke stays steady and dimmer instead of flashing.
            let shown = mix(power, min(power, 0.6), tunnel.count.y);
            c += bolt_light(line * 0.6, at.along, fork * 0.75 + (1.0 - exp(-since * 5.0)) * 0.004) * shown * 1.5 * near * out_of_rock;
        } else {
            let creep = vec3<f32>(0.62, 0.55, 1.0);
            let thread = line / 0.0012;
            let twig = fork / 0.0008;
            c += creep * (exp(-thread * thread) * 0.7 + exp(-twig * twig) * 0.45 + exp(-line / 0.01) * 0.12) * near * out_of_rock;
            // The growing tip, and the root in the wall.
            let tip = a + (b - a) * reach;
            c += vec3<f32>(0.9, 0.85, 1.0) * exp(-length(p - tip) / wide / 0.012) * 0.6 * near * out_of_rock;
        }
        // The rock is lit where the channel goes into it.
        let at_wall = exp(-abs(wall - plane) * 0.9) * step(wall, 59.0);
        c += mix(vec3<f32>(1.0, 0.6, 0.4), vec3<f32>(0.7, 0.6, 1.0), select(0.0, 1.0, struck))
            * at_wall * exp(-line / 0.035) * select(0.6 + 0.4 * grow, 0.5 + 1.5 * exp(-since * 5.0), struck) * near;
    }
    return c;
}

@fragment
fn ride_fs(in: VertexOut) -> @location(0) vec4<f32> {
    take_storm();
    let local = look_along(in.uv + shake());
    var c = ride(local, tunnel.to_seconds.w, tint_now());
    // Darker towards the edges of the view ahead.
    let off = min(dot(local.xy, local.xy) / max(local.z * local.z, 0.05) * 0.72, 1.4);
    c *= 1.0 - 0.35 * off;
    // The alpha keeps how far off the wall is, for the bolts that come out of it.
    return vec4<f32>(c, ride_depth / 60.0);
}

// --- Over the frame ---------------------------------------------------------

@fragment
fn over_fs(in: VertexOut) -> @location(0) vec4<f32> {
    // Keep what is near: the cockpit and the ship itself.
    let size = textureDimensions(scene_depth);
    let texel = min(vec2<u32>(in.uv * vec2<f32>(size)), size - vec2<u32>(1u));
    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let surface = camera.inv_view_proj * vec4<f32>(ndc, textureLoad(scene_depth, texel, 0), 1.0);
    if abs(surface.w) > 1e-12 {
        if distance(surface.xyz / surface.w, camera.position_near.xyz) < tunnel.keep_opening.x {
            discard;
        }
    }

    let t = tunnel.to_seconds.w;
    let tint = tint_now();
    let seen = textureSampleLevel(ride_picture, ride_sampler, in.uv, 0.0);
    var c = seen.rgb;
    var through = 0.0;
    // The light of the opening's edge, which also shows over the far system.
    var edge = vec3<f32>(0.0);
    let local = look_along(in.uv);
    if local.z > 0.05 {
        // The place on a picture one view-height in front, for what is flat.
        let u = local.xy / local.z * 0.85;
        // Calm jumps slows the streaks that rush past.
        c += specks(u, t * mix(1.0, 0.45, tunnel.count.y), tint);
        if tunnel.storm.x > 0.0 {
            c += strikes(u, seen.a * 60.0);
            // Where the ship is.
            let at = (length(u) - 0.02) / 0.0022;
            c += vec3<f32>(0.8, 0.9, 1.0) * exp(-at * at) * 0.7;
        }
        let radius = tunnel.keep_opening.y;
        if radius > 0.001 {
            let far_tint = tunnel.to_seconds.rgb;
            // A torn, ragged opening that smooths out as it grows.
            let torn = (fbm(vec3<f32>(u * 5.0, t * 0.4)) - 0.5) * 0.35 * (1.0 - smoothstep(0.5, 1.4, radius));
            let x = length(u) * (1.0 + torn) / radius;
            let wide = smoothstep(0.05, 1.4, radius);
            let inside = 1.0 - smoothstep(0.8, 1.12, x);
            let glow = mix(far_tint * 0.45, mix(far_tint, vec3<f32>(1.0), 0.6),
                smoothstep(0.35, 0.75, fbm(vec3<f32>(u * 3.5 / (0.3 + radius), t * 0.3))));
            c = mix(c, glow, inside);
            through = inside * tunnel.keep_opening.z;
            let lip = (x - 1.0) / 0.35;
            edge = mix(far_tint, vec3<f32>(1.0), 0.6) * exp(-lip * lip) * 0.8
                * smoothstep(0.0, 0.06, radius) * (1.0 - wide);
        }
    }

    // A hit reddens the edges of the view for a moment.
    let flat_u = vec2<f32>((in.uv.x - 0.5) * f32(size.x) / f32(size.y), in.uv.y - 0.5);
    c = mix(c, vec3<f32>(0.9, 0.12, 0.2), tunnel.storm.y * mix(0.4, 0.18, tunnel.count.y) * smoothstep(0.1, 0.75, length(flat_u)));
    var shown = tone(c);
    if tunnel.keep_opening.w > 0.5 {
        shown = pow(shown, vec3<f32>(2.2));
        edge = pow(edge, vec3<f32>(2.2));
    }
    // Premultiplied: through the way out the frame shows, and the edge's light adds to it.
    let strength = tunnel.from_strength.a;
    let cover = strength * (1.0 - through);
    return vec4<f32>(shown * cover + edge * strength, cover);
}
