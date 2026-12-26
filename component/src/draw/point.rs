//! The pass that draws a jump point seen from outside: into a smaller picture
//! first, then that over the frame. The tunnel's pass runs after it.

use bytemuck::{Pod, Zeroable};
use helio_core::graph::ports::{Io, Opt, Port, PortDecl, Ports, Texture, Value};
use helio_core::{PassContext, PortReads, PrepareContext, RenderPass, Result as HelioResult};
use helio_frame_api::gbuffer;

use orrery_core::model::Opening;

use crate::jump::Portal;

use super::{parts, PORTAL};

/// What the shader is told, in the order of its `Point` struct.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    centre: [f32; 3],
    unit_m: f32,
    colour: [f32; 3],
    seconds: f32,
    woken: f32,
    strength: f32,
    ball_m: f32,
    keep_near_m: f32,
    linear: [f32; 4],
    /// x: how shut it looks. y and z: the straying bolt. w: the opening.
    storm: [f32; 4],
    /// Which way the buoys lead, and how many pairs there are.
    front_buoys: [f32; 4],
    /// x: 1 with calm jumps. y: the quality, 1 to 3.
    comfort: [f32; 4],
}

/// The least size of the ball on screen, as radius over distance: far away it is
/// drawn larger than it is, so that the point can be seen.
const LEAST_SIZE: f64 = 0.045;
/// What is nearer than this is never drawn over.
const KEEP_NEAR_M: f32 = 60.0;

/// The number the shader knows each opening by.
fn opening_number(opening: Opening) -> f32 {
    match opening {
        Opening::DarkRing => 0.0,
        Opening::ClearGlass => 1.0,
        Opening::GlowingSkin => 2.0,
        Opening::NoBall => 3.0,
        Opening::SwirlingThreads => 4.0,
    }
}

/// What the pass reads and draws over.
#[derive(Clone, Copy)]
pub(super) struct PointPorts {
    portal: Opt<Value<Portal>>,
    depth: Port<Texture>,
    target: Port<Texture>,
}

impl Ports for PointPorts {
    fn declare(io: &mut Io) -> Self {
        Self {
            portal: io.payload(PORTAL),
            depth: io.read("depth", gbuffer::DEPTH),
            target: io.host_target("target", helio_core::host::TARGET),
        }
    }
}

pub(super) struct PointPass {
    decls: Vec<PortDecl>,
    io: PointPorts,
    kit: parts::Kit,
    picture: parts::Picture,
    size: (u32, u32),
    linear: bool,
    /// Whether there is a point this frame.
    shows: bool,
}

impl PointPass {
    pub(super) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = parts::shader(
            device,
            concat!(include_str!("common.wgsl"), include_str!("point.wgsl")),
        );
        let (decls, io) = PointPorts::declared(Vec::new());
        Self {
            decls,
            io,
            kit: parts::Kit::new(
                device,
                &shader,
                format,
                "point_fs",
                std::mem::size_of::<Uniforms>() as u64,
            ),
            picture: parts::Picture::default(),
            size: (1, 1),
            linear: format.has_srgb_suffix(),
            shows: false,
        }
    }
}

impl RenderPass for PointPass {
    fn name(&self) -> &'static str {
        "OrreryJumpPoint"
    }

    fn ports(&self) -> &[PortDecl] {
        &self.decls
    }

    fn prepare(&mut self, ctx: &PrepareContext) -> HelioResult<()> {
        let portal = ctx.try_value(self.io.portal);
        let quality = portal.as_ref().map_or(3, |portal| portal.quality);
        self.size = parts::picture_size(ctx.width, ctx.height, quality);
        self.shows = portal.is_some();
        if let Some(portal) = portal {
            // Frames are measured from their own origin, near the camera.
            let centre = glam::DVec3::from_array(portal.centre) - ctx.world_origin;
            let eye = ctx.camera_data.position_near;
            let eye = glam::DVec3::new(eye[0].into(), eye[1].into(), eye[2].into());
            let unit = f64::from(portal.ball_m).max(eye.distance(centre) * LEAST_SIZE);
            let uniforms = Uniforms {
                centre: centre.as_vec3().to_array(),
                unit_m: unit as f32,
                colour: portal.colour,
                seconds: portal.seconds,
                woken: portal.woken,
                strength: portal.strength,
                ball_m: portal.ball_m,
                keep_near_m: KEEP_NEAR_M,
                linear: [
                    f32::from(u8::from(self.linear)),
                    portal.veil,
                    portal.cloud,
                    portal.unstable,
                ],
                storm: [
                    portal.shut,
                    portal.strike,
                    portal.strike_seed,
                    opening_number(portal.opening),
                ],
                front_buoys: [
                    portal.front[0],
                    portal.front[1],
                    portal.front[2],
                    portal.buoys as f32,
                ],
                comfort: [
                    f32::from(u8::from(portal.calm)),
                    portal.quality as f32,
                    0.0,
                    0.0,
                ],
            };
            ctx.write_buffer(&self.kit.uniforms, 0, bytemuck::bytes_of(&uniforms));
        }
        Ok(())
    }

    fn execute(&mut self, ctx: &mut PassContext) -> HelioResult<()> {
        if !self.shows {
            return Ok(());
        }
        let picture = self.picture.view(ctx.device, self.size);
        let depth = ctx.view(self.io.depth);
        let target = ctx.view(self.io.target);
        self.kit.draw(ctx, &depth, &target, &picture);
        Ok(())
    }
}
