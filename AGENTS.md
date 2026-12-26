# Orrery: rules for agents

- `core/` and `design/` take no engine crate and no UI crate. Put logic there and test it there.
- Only the root crate registers anything.
- A position is a function of the system and a time. Never add up steps.
- Use `libm` for sines, cosines, powers and cube roots, never the methods of `f64`: every platform must give the same
  digits. `core/tests/orbits.rs` holds the exact ones. A change that alters them moves bodies in existing games.
- Never change `core/src/random.rs`: seeds would give other belts.
- A new field in the file is optional and has a default. When a field's meaning changes, raise `FORMAT`, bring older
  files forward in `core/src/io.rs` and keep an old file as a test.
- A new number in a body goes into `numbers_of` in `core/src/io.rs`.
- Text people read goes in `editor/locales/en.yml`, in plain English, and in the six other languages beside it.
- Never read or write a file on the thread that draws. Use `cx.in_task` (`ui_common::in_task`), as `editor/src/panel.rs` does.
- What the map draws and what a click finds must come from the same numbers: `View` in `design/src/view.rs`. Map axes
  have Z up; the core has Y up. Only `chart.rs` converts.
- Work out map places from what the camera looks at, in `f64`, and make them short only as pixels. Otherwise a moon
  far from the star shakes.
- The map draws again only when something in `Drawn` (`editor/src/map/mod.rs`) changes. Add to it what a new thing on
  the map depends on.
- `f64` methods are fine for pixels. Anything that ends up in a file or in the game still needs `libm`.
- Words such as `from` are reserved in the shader and stop the editor when the map opens. The test in
  `editor/src/map/renderer.rs` finds them.
- What an edit does is in `design/src/edits/`, and what a drag does in `design/src/grab/`. The tab only calls them. Every
  edit goes through `StarSystemEditor::edit`, which makes it one step to undo.
- A step of a drag starts from the body as it was when the drag began. Never add steps up.
- A check is one more `Check` in `design/src/checks/`, with a key that never changes, its words in `en.yml`
  (`editor/src/problems/text.rs` picks them) and one mistake in the `broken` sample. `real_sun` must stay without errors
  and warnings.
- A fix is an edit in `design/src/checks/fix.rs`. It leaves the system alone when it finds no good place.
- Generate (`design/src/generate/`) may depend only on the seed, the settings and what is locked. What will be made again
  is set aside first (`keep.rs`), or its old place would change the result.
- Presets are data: `design/presets/built_in.json`.
- Reading, saving and the recovery copy are in `editor/src/file/`. Files are written whole or not at all.
- The inspector is one table: `design/src/fields/`. A new value is one more line there, with its name and tooltip in
  `en.yml`. The inspector itself knows no field by name.
- What an assistant can do is in `design/src/assist.rs`, on the same table of fields as the inspector. The tab's side is
  `editor/src/assistant.rs`. A request with a mistake in it changes nothing.
- The moment that is shown belongs to the map (`editor/src/map/clock.rs`), never to the system. A new edit that depends on
  where bodies are takes `Map::days`.
- The dock needs a place of known size (the end of `render` in `editor/src/panel.rs`). Measured by its contents, a side
  with only one group of tabs can get height 0 and look empty.
- `on_release` does not run when a tab that the engine restored at startup is closed: the engine's dock keeps it. Do not
  build anything on it that must happen.
- What the plugin does in the level editor is in `editor/src/level/`: Create, the ways to the map and back, and Focus. Tabs
  are opened through `editor/src/open.rs`, always from a thread of its own. `create` of a `CreateEntry` runs while the
  editor draws and the level is locked: only start work there.
- `component/` is what games link. It never uses `orrery_design` or `orrery_editor`, and names lights and sub-levels by
  class name. Only `belts.rs` uses the meshes' crate, to fill in a mesh made in code. All rocks of a belt are one mesh:
  above about 1000 rocks, objects of their own are too slow.
- *Easy to see* (`component/src/easy.rs`) is only for looking while editing. A `Clock` on the component means a game runs:
  then real sizes and places count.
- The simple choices are in `design/src/simple/` and the starting points in `design/src/starts.rs`, with their systems in
  `design/starts/`. Pictures are drawn in `design/src/tile.rs`; look at them with the example `tiles`.
- Each file has an `id`, which levels remember to find it after a rename. The engine's own asset ids can be lost on
  Windows (Pulsar-Native issue 2674), so they are only the fallback for files without one.
- What the map has not saved yet reaches levels through `library::show_unsaved`. Whoever gives it up calls
  `drop_unsaved`.
- What a body becomes in a level is worked out in `component/src/wanted.rs`, without engine objects. `sync.rs` compares
  that with the level and touches only what differs: linked content must keep running when another body changes.
- Gaea, which makes the ground of planet files, is optional and never linked. `editor/src/gaea.rs` finds its tools by name and
  is the only place that knows them. What to ask, and what follows from the answers, is in `design/src/planets.rs` and
  `design/src/checks/ground.rs`.
- The engine's sphere has a radius of 100 m at scale 1.
- The light of a star is a point light with shadows off. Shadows from spheres as large as planets turn near things black.
- Colours are in `core/src/color.rs`, so the map and the game agree.
- Man-made things are `Kind::Structure`. Ask a rule function on `Kind` (`may_go_round`, `has_substance`) instead of
  comparing kinds. Their size in the game never follows the size scale. Their shapes are made in code from
  `core/src/craft.rs`; the map and tiles draw signs from the same parts (`design/src/sign.rs`), so change them together.
- A structure in a level is turned by `core/src/facing.rs`, a function of the file, the days and the seconds.
