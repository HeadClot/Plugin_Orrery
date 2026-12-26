//! What the plugin registers for a game, and for the editor's level.

use engine_backend::scene::game_hooks::{
    AssetChangedRegistration, AssetLinksChangedRegistration, GameSessionRegistration,
    TickPhaseRegistration,
};
use engine_backend::scene::{ClassSpec, ComponentsBuilder};
use engine_fs::watchers::AssetChangeKind;
use orrery_component::sync::{needs_steps, tick, StarSystems};
use orrery_component::{galaxy, jump, library, models, scripts, StarSystemComponent};
use pulsar_world_registry::{
    ScenePayloadRegistration, SceneSubsystemRegistration, ScriptFunctionsRegistration,
};
use ui_types_common::AssetKind;

/// The kind of asset a solar system file is.
const SYSTEM_FILES: &str = "orrery.system";

pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    p.components()
        .class::<StarSystemComponent>(ClassSpec::default());

    // Jump points work only in a game. What happened is told after the scripts.
    p.add(TickPhaseRegistration {
        origin: p.origin(),
        name: "orrery.jump",
        before_systems: Some(jump::tick),
        after_scripts: Some(crate::events::publish),
    });

    // Jump points watch what the player possesses.
    p.add(GameSessionRegistration {
        origin: p.origin(),
        name: "orrery.traveller",
        begin: None,
        possess: Some(|world, pawn, _| {
            jump::possessed(world, pawn);
            Ok(None)
        }),
        end: None,
    });

    // Time goes by only in a game.
    p.add(TickPhaseRegistration {
        origin: p.origin(),
        name: "orrery.time",
        before_systems: Some(tick),
        after_scripts: None,
    });

    // Keeps the bodies in the level, while editing and in the game.
    p.add(SceneSubsystemRegistration {
        origin: p.origin(),
        name: StarSystems::NAME,
        install: |scene| scene.register_subsystem(StarSystems),
    });

    // Nothing is handed to the renderer: this is how content asks for another
    // step when nothing in the level itself changes.
    p.add(ScenePayloadRegistration {
        origin: p.origin(),
        key: StarSystems::NAME,
        publish: |_, _| None,
        settling: needs_steps,
    });

    // A saved file reaches every open level that shows it.
    p.add(AssetChangeKind {
        origin: p.origin(),
        id: "orrery.system_files",
        kind_of: |path| {
            (library::is_system_file(path) || galaxy::is_galaxy_file(path))
                .then(|| AssetKind::Custom(SYSTEM_FILES.into()))
        },
    });
    p.add(AssetChangedRegistration {
        origin: p.origin(),
        name: "orrery.systems.reload",
        on_changed: |_, path| usize::from(library::is_system_file(path) && library::changed(path)),
    });

    p.add(AssetChangedRegistration {
        origin: p.origin(),
        name: "orrery.galaxy.reload",
        on_changed: |_, path| {
            if !galaxy::is_galaxy_file(path) {
                return 0;
            }
            galaxy::changed();
            1
        },
    });

    // The size of a model may be another one now.
    p.add(AssetChangedRegistration {
        origin: p.origin(),
        name: "orrery.models.reload",
        on_changed: |_, path| usize::from(models::changed(path)),
    });

    // A renamed file is found again.
    p.add(AssetLinksChangedRegistration {
        origin: p.origin(),
        name: "orrery.systems.relink",
        relink: |_| {
            library::places_changed();
            models::places_changed();
            0
        },
    });

    // The `orrery::` functions of scripts and Blueprints.
    p.add(ScriptFunctionsRegistration {
        origin: p.origin(),
        namespace: scripts::NAMESPACE,
        functions: scripts::all,
    });
}
