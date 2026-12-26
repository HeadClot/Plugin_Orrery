//! The pass that draws the tunnel over the finished picture: the cave into a
//! smaller picture first, then that over the frame.

use bytemuck::{Pod, Zeroable};
use helio_core::graph::ResourceBuilder;
use helio_core::{PassContext, PrepareContext, RenderPass, Result as HelioResult};

use orrery_core::storm::MOST_HAZARDS;

use super::{parts, TUNNEL};

/// What the shader is told, in the order of its `Tunnel` struct.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    from: [f32; 3],
    strength: f32,
    to: [f32; 3],
    seconds: f32,
    axis: [f32; 3],
    progress: f32,
    keep_near_m: f32,
    opening: f32,
    clear: f32,
    /// 1 if the frame stores light, not screen colours.
    linear: f32,
    zap: f32,
    hurt: f32,
    ship: [f32; 2],
    /// How many of `hazards` there are, and three spare.
    count: [f32; 4],
    hazards: [[f32; 8]; MOST_HAZARDS],
}

pub(super) struct TunnelPass {
    kit: parts::Kit,
    /// The smaller picture of the cave.
    picture: parts::Picture,
    /// How large the picture should be this frame.
    size: (u32, u32),
    linear: bool,
    /// Whether there is a tunnel this frame.
    shows: bool,
}

impl TunnelPass {
    pub(super) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = parts::shader(
            device,
            concat!(include_str!("common.wgsl"), include_str!("tunnel.wgsl")),
        );
        let kit = parts::Kit::new(
            device,
            &shader,
            format,
            "ride_fs",
            std::mem::size_of::<Uniforms>() as u64,
        );
        Self {
            kit,
            picture: parts::Picture::default(),
            size: (1, 1),
            linear: format.is_srgb(),
            shows: false,
        }
    }
}

impl RenderPass for TunnelPass {
    fn name(&self) -> &'static str {
        "OrreryJumpTunnel"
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
        // It opens its own, only while there is a tunnel.
        None
    }

    fn prepare(&mut self, ctx: &PrepareContext) -> HelioResult<()> {
        self.size = parts::picture_size(ctx.width, ctx.height);
        let tunnel = ctx.scene_buffers.payload(&TUNNEL);
        self.shows = tunnel.as_ref().is_some_and(|tunnel| tunnel.strength > 0.0);
        if let Some(tunnel) = tunnel {
            let uniforms = Uniforms {
                from: tunnel.from,
                strength: tunnel.strength,
                to: tunnel.to,
                seconds: tunnel.seconds,
                axis: tunnel.axis,
                progress: tunnel.progress,
                keep_near_m: tunnel.keep_near_m,
                opening: tunnel.opening,
                clear: tunnel.clear,
                linear: f32::from(u8::from(self.linear)),
                zap: tunnel.zap,
                hurt: tunnel.hurt,
                ship: tunnel.ship,
                count: [tunnel.hazard_count as f32, 0.0, 0.0, 0.0],
                hazards: tunnel.hazards,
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
