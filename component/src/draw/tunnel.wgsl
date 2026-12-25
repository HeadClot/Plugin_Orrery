// The jump tunnel, plain: a dark tube in the colour of the system, with streaks
// rushing past and a glow where it leads. The look of specs/005-jump-points is a
// later step and goes into this same pass.

struct Camera {
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    position_near: vec4<f32>,
}

struct Tunnel {
    // Colour of the system left, and how much of the view is covered.
    from_strength: vec4<f32>,
    // Colour of the system ahead, and seconds in the tunnel.
    to_seconds: vec4<f32>,
    // Which way the tunnel runs, and how far through it is (0 to 1).
    axis_progress: vec4<f32>,
    // x: what is nearer than this, in metres, stays to be seen.
    keep: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<uniform> tunnel: Tunnel;
@group(0) @binding(2) var scene_depth: texture_depth_2d;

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

fn noise(cell: f32) -> f32 {
    return fract(sin(cell * 91.345) * 47453.545);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);

    // Keep what is near: the cockpit and the ship itself.
    let size = textureDimensions(scene_depth);
    let texel = min(vec2<u32>(in.uv * vec2<f32>(size)), size - vec2<u32>(1u));
    let surface = camera.inv_view_proj * vec4<f32>(ndc, textureLoad(scene_depth, texel, 0), 1.0);
    if abs(surface.w) > 1e-12 {
        if distance(surface.xyz / surface.w, camera.position_near.xyz) < tunnel.keep.x {
            discard;
        }
    }

    let far = camera.inv_view_proj * vec4<f32>(ndc, 0.5, 1.0);
    let ray = normalize(far.xyz / far.w - camera.position_near.xyz);
    let axis = normalize(tunnel.axis_progress.xyz);
    var side = cross(axis, vec3<f32>(0.0, 1.0, 0.0));
    if length(side) < 0.001 {
        side = vec3<f32>(1.0, 0.0, 0.0);
    }
    side = normalize(side);
    let up = cross(side, axis);
    let along = dot(ray, axis);
    let across = vec2<f32>(dot(ray, side), dot(ray, up));
    let radial = max(length(across), 0.02);
    // Where the ray meets the wall of a tube of radius 1.
    let depth = along / radial;
    let turn = atan2(across.y, across.x) / 6.2831853 + 0.5;

    let seconds = tunnel.to_seconds.w;
    let progress = tunnel.axis_progress.w;
    let colour = mix(tunnel.from_strength.rgb, tunnel.to_seconds.rgb, smoothstep(0.5, 1.0, progress));

    let cell = floor(turn * 90.0);
    let lane = abs(fract(turn * 90.0) - 0.5);
    let flow = fract(depth * 0.12 + noise(cell) + seconds * (0.6 + noise(cell + 7.0)));
    let streak = smoothstep(0.82, 1.0, flow) * smoothstep(0.35, 0.0, lane) * step(0.55, noise(cell + 3.0));

    let wall = 0.05 + 0.07 * (0.5 + 0.5 * sin(depth * 1.7 + seconds * 5.0 + sin(turn * 18.8496) * 2.0));
    let ahead = pow(max(along, 0.0), 24.0);
    let light = colour * (wall + streak * 0.9) + mix(colour, vec3<f32>(1.0), 0.5) * ahead * (0.2 + progress);
    return vec4<f32>(light, tunnel.from_strength.a);
}
