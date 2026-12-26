//! What the plugin registers for a game that draws (and the editor).

use engine_backend::subsystems::render::RenderFeatureRegistration;
use orrery_component::draw;
use pulsar_world_registry::ScenePayloadRegistration;

pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    // A jump point from outside, and the tunnel of a jump.
    p.add(RenderFeatureRegistration {
        origin: p.origin(),
        features: draw::features,
        configure: |config| config,
    });
    p.add(ScenePayloadRegistration {
        origin: p.origin(),
        key: draw::TUNNEL.key(),
        publish: |world, _| draw::publish_tunnel(world),
        settling: draw::tunnel_shows,
        temporal: false,
    });
    p.add(ScenePayloadRegistration {
        origin: p.origin(),
        key: draw::PORTAL.key(),
        publish: |world, _| draw::publish_portal(world),
        settling: draw::portal_shows,
        temporal: false,
    });
}
