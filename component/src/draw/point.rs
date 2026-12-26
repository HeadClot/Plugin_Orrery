//! The pass that draws a jump point seen from outside: into a smaller picture
//! first, then that over the frame. The tunnel's pass runs after it.

use bytemuck::{Pod, Zeroable};
use helio_core::graph::ResourceBuilder;
use helio_core::{PassContext, PrepareContext, RenderPass, Result as HelioResult};

use orrery_core::model::Opening;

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

pub(super) struct PointPass {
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
        Self {
            kit: parts::Kit::new(
                device,
                &shader,
                format,
                "point_fs",
                std::mem::size_of::<Uniforms>() as u64,
            ),
            picture: parts::Picture::default(),
            size: (1, 1),
            linear: format.is_srgb(),
            shows: false,
        }
    }
}

impl RenderPass for PointPass {
    fn name(&self) -> &'static str {
        "OrreryJumpPoint"
    }

    fn reads(&self) -> &'static [&'static str] {
        &[helio_frame_api::gbuffer::DEPTH]
    }

    fn declare_resources(&self, builder: &mut ResourceBuilder) {
        builder.read(helio_frame_api::gbuffer::DEPTH);
    }

    fn render_pass_descriptor<'a>(
        &'a self,
        _target: &'a wgpu::TextureView,
        _depth: &'a wgpu::TextureView,
        _resources: &'a helio_core::ResourceRegistry<'a>,
    ) -> Option<wgpu::RenderPassDescriptor<'a>> {
        // It opens its own, only while there is a point.
        None
    }

    fn prepare(&mut self, ctx: &PrepareContext) -> HelioResult<()> {
        self.size = parts::picture_size(ctx.width, ctx.height);
        let portal = ctx.scene_buffers.payload(&PORTAL);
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
        self.kit.draw(ctx, &picture);
        Ok(())
    }
}
