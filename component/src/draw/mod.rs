//! What Orrery draws itself: for now the tunnel of a jump. Only in builds that
//! draw (feature `gpu`).

mod tunnel;

use std::any::Any;
use std::sync::Arc;

use helio_core::PayloadContract;
use helio_feature_api::{pass_node, Feature, FeatureRegistrar, FeatureSet};
use helio_frame_api::{FrameNode, Slot};
use pulsar_scenedb::World;

use crate::jump::{self, Tunnel};
use tunnel::TunnelPass;

/// The tunnel to draw, as the host publishes it each frame.
pub const TUNNEL: PayloadContract<Tunnel> = PayloadContract::new("orrery.jump_tunnel");

/// The payload of [`TUNNEL`] for `world`, while a traveller is in a tunnel.
pub fn publish_tunnel(world: &World) -> Option<Arc<dyn Any + Send + Sync>> {
    jump::tunnel(world).map(|tunnel| Arc::new(tunnel) as Arc<dyn Any + Send + Sync>)
}

/// Whether frames have to be drawn for the tunnel.
pub fn tunnel_shows(world: &World) -> bool {
    jump::tunnel(world).is_some()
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
            // Before the screen widgets, so that a game's own display stays.
            .in_slot(Slot::Display, 5),
        );
    }
}

/// Orrery's render features.
pub fn features() -> FeatureSet {
    FeatureSet::new().with(TunnelFeature)
}
