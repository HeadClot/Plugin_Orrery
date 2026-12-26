//! The pass that draws the tunnel over the finished picture: the cave into a
//! smaller picture first, then that over the frame.

use bytemuck::{Pod, Zeroable};
use helio_core::graph::ports::{Io, Opt, Port, PortDecl, Ports, Texture, Value};
use helio_core::{PassContext, PortReads, PrepareContext, RenderPass, Result as HelioResult};
use helio_frame_api::gbuffer;

use orrery_core::storm::MOST_HAZARDS;

use crate::jump::Tunnel;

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
    /// How many of `hazards` there are, 1 with calm jumps, and two spare.
    count: [f32; 4],
    hazards: [[f32; 8]; MOST_HAZARDS],
}

/// What the pass reads and draws over.
#[derive(Clone, Copy)]
pub(super) struct TunnelPorts {
    tunnel: Opt<Value<Tunnel>>,
    depth: Port<Texture>,
    target: Port<Texture>,
}

impl Ports for TunnelPorts {
    fn declare(io: &mut Io) -> Self {
        Self {
            tunnel: io.payload(TUNNEL),
            depth: io.read("depth", gbuffer::DEPTH),
            target: io.host_target("target", helio_core::host::TARGET),
        }
    }
}

pub(super) struct TunnelPass {
    decls: Vec<PortDecl>,
    io: TunnelPorts,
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
        let (decls, io) = TunnelPorts::declared(Vec::new());
        Self {
            decls,
            io,
            kit,
            picture: parts::Picture::default(),
            size: (1, 1),
            linear: format.has_srgb_suffix(),
            shows: false,
        }
    }
}

impl RenderPass for TunnelPass {
    fn name(&self) -> &'static str {
        "OrreryJumpTunnel"
    }

    fn ports(&self) -> &[PortDecl] {
        &self.decls
    }

    fn prepare(&mut self, ctx: &PrepareContext) -> HelioResult<()> {
        let tunnel = ctx.try_value(self.io.tunnel);
        let quality = tunnel.as_ref().map_or(3, |tunnel| tunnel.quality);
        self.size = parts::picture_size(ctx.width, ctx.height, quality);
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
                count: [
                    tunnel.hazard_count as f32,
                    f32::from(u8::from(tunnel.calm)),
                    0.0,
                    0.0,
                ],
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
        let depth = ctx.view(self.io.depth);
        let target = ctx.view(self.io.target);
        self.kit.draw(ctx, &depth, &target, &picture);
        Ok(())
    }
}
