//! What Orrery draws itself: a jump point from outside, and the tunnel of a
//! jump. Only in builds that draw (feature `gpu`).

mod parts;
mod point;
mod tunnel;

use std::any::Any;
use std::sync::Arc;

use helio_core::PayloadContract;
use helio_feature_api::{pass_node, Feature, FeatureRegistrar, FeatureSet};
use helio_frame_api::{FrameNode, Slot};
use pulsar_scenedb::World;

use crate::jump::{self, Portal, Tunnel};
use crate::preview;
use point::{PointPass, PointPorts};
use tunnel::{TunnelPass, TunnelPorts};

/// A game's jump, or else what *Play the look* plays.
fn tunnel_now(world: &World) -> Option<Tunnel> {
    jump::tunnel(world).or_else(|| preview::tunnel(world))
}

fn portal_now(world: &World) -> Option<Portal> {
    jump::portal(world).or_else(|| preview::portal(world))
}

/// The tunnel to draw, as the host publishes it each frame.
pub const TUNNEL: PayloadContract<Tunnel> = PayloadContract::new("orrery.jump_tunnel");

/// The payload of [`TUNNEL`] for `world`, while a traveller is in a tunnel.
pub fn publish_tunnel(world: &World) -> Option<Arc<dyn Any + Send + Sync>> {
    tunnel_now(world).map(|tunnel| Arc::new(tunnel) as Arc<dyn Any + Send + Sync>)
}

/// Whether frames have to be drawn for the tunnel.
pub fn tunnel_shows(world: &World) -> bool {
    tunnel_now(world).is_some()
}

/// The jump point to draw from outside, as the host publishes it each frame.
pub const PORTAL: PayloadContract<Portal> = PayloadContract::new("orrery.jump_point");

/// The payload of [`PORTAL`] for `world`, while a jump point is in sight.
pub fn publish_portal(world: &World) -> Option<Arc<dyn Any + Send + Sync>> {
    portal_now(world).map(|portal| Arc::new(portal) as Arc<dyn Any + Send + Sync>)
}

/// Whether frames have to be drawn for a jump point: its gas always moves.
pub fn portal_shows(world: &World) -> bool {
    portal_now(world).is_some()
}

struct PointFeature;

impl Feature for PointFeature {
    fn id(&self) -> &'static str {
        "orrery.jump_point"
    }

    fn register(&self, registrar: &mut FeatureRegistrar<'_>) {
        registrar.node(
            pass_node(
                "orrery_jump_point",
                "Orrery: Jump Point",
                "Passes: Output",
                "A jump point seen from outside: its gas, its ball and the way into it.",
                |build| {
                    let format = build.env.frame.surface_format;
                    let pass = PointPass::new(build.env.device, format);
                    build.graph.add_pass(Box::new(pass));
                    Ok(())
                },
            )
            .with_ports::<PointPorts>()
            // Under the tunnel, which covers it.
            .in_slot(Slot::Display, 4),
        );
    }
}

struct TunnelFeature;

impl Feature for TunnelFeature {
    fn id(&self) -> &'static str {
        "orrery.jump_tunnel"
    }

    fn register(&self, registrar: &mut FeatureRegistrar<'_>) {
        registrar.node(
            pass_node(
                "orrery_jump_tunnel",
                "Orrery: Jump Tunnel",
                "Passes: Output",
                "The tunnel of a jump, over the finished picture and under the screen widgets.",
                |build| {
                    let format = build.env.frame.surface_format;
                    let pass = TunnelPass::new(build.env.device, format);
                    build.graph.add_pass(Box::new(pass));
                    Ok(())
                },
            )
            .with_ports::<TunnelPorts>()
            // Before the screen widgets, so that a game's own display stays.
            .in_slot(Slot::Display, 5),
        );
    }
}

/// Orrery's render features.
pub fn features() -> FeatureSet {
    FeatureSet::new().with(PointFeature).with(TunnelFeature)
}
