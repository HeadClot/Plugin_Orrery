# Orrery

A solar system layout tool for the [Pulsar engine](https://github.com/Far-Beyond-Pulsar/Pulsar-Native). Designers lay
out stars, planets, moons, asteroid belts and their orbits by hand, and get a system that a game can load.

An orrery is a mechanical model of a solar system.

> **Early development.** You can lay out a system on a map or by typing values, check it, let time run, save it, and place
> it in a level, and jump between systems. Automatic tests cover the file, the maths, the checks and the rules of editing
> well, but hardly the panels: those were tried by hand, though not every detail. The newest parts have tests that have
> not been run yet; the table below says which.

## Features

**Lay out a system**
- Stars, planets, moons, asteroid belts, rings, comets and pairs, on a map at true scale or spread out.
- Drag presets onto the map and drag orbits by their handles, or type exact values with units such as `1.5 AU`.
- Stations, satellites, gates and other man-made things, and bases on the ground.
- Your own presets, models, materials and values.
- Random systems from a seed, which keep what you locked.
- Undo, and a recovery copy after a crash.

**Check it**
- Warnings with one-click fixes. They never block saving.
- Habitable and capture zones, a time bar, and distance and travel time between two bodies.

**Use it in a game**
- Put a system in a level, with planets that move and turn, and levels or classes linked to bodies.
- Ask it questions from Rust and Blueprints.
- Packed with the game, and the same file gives the same positions on every machine.

**Jump between systems**
- Link points in two systems and fly through a tunnel between them.
- Set each point's colour, look, sound, timing and hazards; lock and reveal it from the game.
- See every system and link in one view, and place them in a galaxy measured in light years.

**Work with an AI assistant**
- With the editor's MCP server on, it can read, edit, check, link and place systems.

How far each part has been tried is under [What works today](#what-works-today).

![Orrery in the Pulsar editor: presets and the list of bodies on the left, the map in the middle, settings on the right, time and problems below](docs/images/map-top.png)
*The Halcyon sample, spread out so that everything can be read. The green band is the habitable zone.*

![Creating a solar system from the menu, and trying four starting points](docs/images/make-a-system.gif)
*From the menu to a system, and a few starting points to pick from.*

![A desert planet becomes one like Earth, moves to a mild orbit, grows, and gets a moon and a ring](docs/images/change-a-planet.gif)
*A desert planet becomes one like Earth. It is too hot there, so a button offers a milder orbit.*

![The Halcyon sample in a level: a sun, planets, a belt and a ringed giant](docs/images/level-system.png)
*The Halcyon sample in a level, made easy to see.*

![Flying from the whole system to its ringed giant in the level editor](docs/images/in-the-level.gif)
*From the whole system to its ringed giant, in the level editor.*

## The problem it solves

Building a solar system by hand is slow and hard to judge:

- Real distances are enormous. At true scale the planets are dots too small to see, so it is hard to work on them.
- Orbits are described by numbers that few people can picture. Changing one often moves something else.
- A system can look fine and still be broken: a moon its planet could never hold, or a comet that passes through its
  star.
- What matters to players is travel time, and most tools show only distance.

Orrery is designed around these points:

1. **Speed first.** Every common action is one drag, one click or one typed number.
2. **The designer is always right.** The tool warns about unrealistic setups. It never refuses or "corrects" them, and
   never blocks saving because of them.
3. **Nothing moves by surprise.** Values that follow from others are marked as such.
4. **Built for the game.** Travel time is shown beside distance.
5. **Same file, same system.** The same file at the same time gives the same positions on every machine.

It does not simulate gravity between bodies (orbits are fixed paths), sculpt planet surfaces or fly ships.

## What works today

| Part | State |
|---|---|
| The `.starsystem` file: reading, writing, keeping settings from newer versions | Works |
| Orbits, checked against a 50-digit calculation: within 1 metre at the Earth's distance from the Sun | Works |
| Belts, rings and clusters from a seed; units such as `1.5 AU`; game scales and travel time | Works |
| The map: zoom, pan, tilt, true scale or spread out, fly to a body | Works |
| Editing on the map: presets, orbit handles, snapping, undo, fill, pairs, new parents | New: tried by hand, its tests pass |
| Saving, a recovery copy after a crash, a warning when another program changed the file | New: tried by hand, its tests pass |
| Inspector, list of bodies, your own presets, panels you can arrange | New: tried by hand, its tests pass |
| Warnings with one-click fixes, random systems that keep what you locked | New: tried by hand, its tests pass |
| Zones on the map, a time bar, measuring two bodies, tools for AI assistants | New: tried by hand, its tests pass |
| A solar system in a level: spheres, rings, starlight, linked levels and classes, questions from Rust and Blueprints | New: tried by hand, its tests pass |
| Starting points to pick from, and simple choices (look, size, climate, moons) above the exact numbers | New: tried by hand, its tests pass |
| Own models and materials for planets and moons, and rounder balls | New: tried in the editor and in a packaged game, its tests pass |
| Stations, satellites, gates and other man-made things | New: tried in the editor and in a packaged game, its tests were not all rerun |
| Bases on the ground, planets that turn, own values | New: tried in Play and in a packaged game, their new rows in the inspector not clicked, tests not all rerun |
| Filling an orbit with copies of a structure | New: not clicked through, its tests were not all rerun |
| Jump points: linking two systems, and flying through a tunnel in a game | New: tried in Play, the newest parts hardly tried |
| Connections view, buoys, jump sounds, Play the look, calm and quality settings | New, newest: builds, hardly tried by hand |
| The galaxy file: places, distances, game nodes | New: tried in the editor, not in a game or a packaged game |
| Map edits show in the level at once; *Easy to see* sizes while editing; planets that move in Play | New: tried by hand, its tests pass |

## Install

Orrery builds only inside a Pulsar-Native checkout. It is not in the engine's plugin list yet, so for now you add it by
hand.

1. Clone this repository into the engine folder:

   ```
   git clone https://github.com/HeadClot/Plugin_Orrery plugins/vendor/orrery
   ```

2. In the engine's root `Cargo.toml`, add `plugins/vendor/orrery` and its `core`, `component`, `design` and `editor`
   folders to `members`, and these lines to `[workspace.dependencies]`:

   ```toml
   orrery_plugin = { path = "plugins/vendor/orrery" }
   orrery_core = { path = "plugins/vendor/orrery/core" }
   orrery_component = { path = "plugins/vendor/orrery/component" }
   orrery_design = { path = "plugins/vendor/orrery/design" }
   orrery_editor = { path = "plugins/vendor/orrery/editor" }
   ```

3. Add the plugin to the engine's list of installed plugins, in name order.

   In `plugins/installed/Cargo.toml`, under `[dependencies]`:

   ```toml
   orrery_plugin = { workspace = true }
   ```

   In the same file, in the `editor` list under `[features]`:

   ```toml
       "orrery_plugin/editor",
   ```

   In `plugins/installed/src/lib.rs`:

   ```rust
   pub use orrery_plugin;
   ```

4. Build and start the editor: `just run-linked --project-path <your project>`

Pulsar changes quickly. CI builds Orrery against the engine's latest `main`.

The plugin is on by default. To turn it off for one project, add this to that project's `Pulsar.toml`:

```toml
[plugins]
"pulsar.orrery" = false
```

## How to use it

### First steps

1. In the level editor choose *Create > Solar System*. It makes the file in `assets/systems/`, puts it in the level and
   opens its map. Undo takes it out of the level; the file stays. To make only the file, use *New > World > Solar System*
   in the content browser and double-click it.

2. **Pick a starting point** on the right, by its picture. Try as many as you like: each is one step to undo. *Surprise
   me* gives another system each time. *Keep this one* shows the choices for the whole system, and *Start from another
   picture* brings the pictures back.

   ![The map of a new system, and five pictures of starting points beside it](docs/images/starting-points.png)
   *A new system. The pictures on the right are what you get.*

3. Double-click a planet to fly to it and its moons. Press Home to see the whole system again.

   ![The map after flying to a planet: four moons, a ring and a shaded disc around them](docs/images/map-moons.png)
   *A planet with its four moons and its ring. The shaded disc is its capture zone; the orange dashes at the inner edge of
   the ring are its break-up distance. Both are off until you turn them on under Overlays.*

4. *Spread out* squeezes distances so that planets and moons are all readable. *True scale* shows real distances.
   *Tilted* shows which orbits are tilted.

   ![The same system seen from the side, with the comet selected](docs/images/map-tilted.png)
   *Tilted: the comet's orbit stands out. It is selected, so its handles and its values show.*

5. **Add bodies.** Drag a preset, such as *Earthlike* or *Asteroid belt*, from the list onto the map. Near a planet it
   becomes a moon; hold Shift to orbit the star instead. Double-click a preset to add it round the selected body.
6. **Shape orbits.** Drag a body along its orbit, or the orbit line to make it larger. A selected body has handles for
   the closest and farthest points, the tilt and the direction. The values, orbit time and travel time show beside the
   pointer, with what they snapped to.
7. **Right-click** a body for the rest: duplicate, copy, fill around it, make it half of a pair, give it a new parent,
   lock, hide or delete it. Every edit can be undone.
8. **Choose instead of typing.** For a planet, the inspector on the right starts with its look, size (small, medium,
   large), climate, the trip from the sun, moons and a ring. *Climate* moves only that planet. When its look does not suit
   where it is, a line says so, with a button to move it. With nothing selected you choose the sun, one or two suns, and
   how long trips take.

   ![The simple choices for a planet: pictures of looks, size, climate, trip, moons and ring](docs/images/simple-choices.png)
   *The simple choices for a planet.*

   **Type values the way you think.** Open *Advanced: exact numbers* below the choices. Those fields take `1.5 AU`, `2 earth`,
   `*1.2` or `+500 km`. Drag a field's name to change it; hold Shift for fine steps. With several bodies selected, a value is changed for all of
   them. Values marked *auto* are worked out from others.
9. **The outliner** on the left lists every body. Search by name or tag, hide or lock with the signs on the right, and
   drag a body onto another to give it a new parent.
10. **Make your own presets.** *Save as preset* writes the selected body to `assets/body_presets/` in your project, so
    everyone who works on it can use it.
11. **Save** with Ctrl+S. If another program changed the file meanwhile, the tab asks which version should stay. If the
    editor crashes, the tab offers your unsaved work the next time you open the file.

### Stations and other man-made things

Ten ready-made ones are in Presets under *Man-made*: orbital station, ring station, satellite, relay, telescope, shipyard,
jump gate, mining platform, derelict ship and ground base. Their shapes come with the tool, and your own model or object can
take their place.

![Stations and satellites round a planet on the map, the ready-made ones in Presets and the inspector of an orbital station](docs/images/stations.png)
*The "outpost" sample, flown to one of its stations.*

- Drop one on a planet, moon, asteroid or comet. It keeps its place beside it (*Stays put*) unless you choose *Goes round*.
- The inspector sets its shape, your own word for what it is, its longest side, its height above the ground and where its
  front points: at its planet, at the star, forward along its orbit, or turning by itself.
- Its size in the game stays the same at any size scale.
- Seen from far away, the structures of one planet are one mark with a number.
- A station marker can be turned into a real structure from its right-click menu. Name, orbit, colour and notes stay.
- *Generate* says when it would replace structures, and can lock them first.
- *Where* sets a structure *On the ground*: you give latitude, longitude, height and heading, and it stands upright there.
  The height is from the ground to the middle of the model (the ready-made ground base stands on its own floor). On a
  planet with a planet file it follows the hills: move it, or change the planet, and it keeps its height above the ground.
  On a planet with its own model or object the height counts from the exact ball, so set it by hand. The ground has no
  collision: a class on the base can bring its own floor.
- *Only shown within* leaves its model or class out of a running game until the camera is this near. A class starts anew
  each time.
- *Fill its orbit* (right-click, or A) spreads copies of a structure along its orbit, or along several tilted ones. It is
  not offered for a base or for one with a linked level.

### Problems

The list below the map shows what does not work or is not realistic, worst first. It follows every change.

![The list of problems below the map, with a button on each line](docs/images/problems.png)
*The "broken" sample, made to show the warnings.*

- Each line says what is wrong and what value would be right. Click it to fly to the body.
- Most lines have a button that fixes it. One undo takes the fix back.
- *Intended* hides a warning for a choice you made on purpose, with a reason if you like. It comes back when the orbit,
  size or mass of that body changes. Errors cannot be hidden, but they never stop you from saving.
- The errors of a saved system are also in the editor's own Problems panel.

The limits are rules of thumb for bodies that move under gravity, not a simulation.

### Random systems

*Generate* (G) makes planets and moons for the whole system, or moons for the selected body. *Reroll* tries another seed.
Each try is one step to undo.

- The same seed and settings always give the same system, as long as the same things are locked.
- Lock a body to keep it as it is, with everything round it. Lock one value in the inspector to keep only that value:
  the rest of the body is made again.

### Zones on the map

*Overlays* in the bar above the map chooses what is drawn over it. It changes nothing in the file.

| Overlay | What it shows |
|---|---|
| Habitable zone (green) | Where water can be liquid on a planet with air |
| Frost line (blue) | Ice lasts beyond it |
| Capture zones (violet) | How far a planet can hold on to moons at all. Up to about half of that is safe. For a moon, select it |
| Break-up distance (orange) | Nearer than this, a large moon is pulled apart. Zoom in on a planet to see it |

The first two follow the brightness of the star. Where a second star would pull planets away they are left out: two stars
close together share one zone round both, or have none.

### Time

The bar below the map shows the system on any day.

![The planets going round on the tilted map](docs/images/time.gif)
*The Halcyon sample at 50 days a second.*

- Play runs time on (Space), the arrow runs it back, and the list beside it sets the speed, from real time to 100 years a
  second.
- Drag the slider (10 years either way), or type any day up to 10,000 years away: `400`, `3 years`, or a date such as
  `2950-06-01`.
- A yellow frame round the day means that you are not looking at day 0, where bodies start. A body you drag then ends up
  where you drop it *on that day*. Time stands still while you hold a body, and stops once you move it.
- *Back to epoch* goes back to day 0. Time never changes the file and is not a step to undo.

### Measuring

Press M or *Measure*, then click two bodies. The card shows their distance and travel time now, and the closest and
farthest they get within 30 days to 10,000 years from day 0. Click a day in the card to see it on the map.

![A line between two planets, and a card with distances and travel times](docs/images/measure.png)
*From Veyra to Osmund: now, and the closest and farthest within 10 years.*

### Your own presets

*Tried in the editor; its tests were not all rerun.*

![Making a ring station called "depot" with New custom body: a name, what it starts as, then Create and place](docs/images/new-custom-body.gif)
*A new kind of station, made and placed in one go.*

![Saving a planet and its two moons as a preset, then dragging it onto the map](docs/images/own-preset.gif)
*A planet saved with its moons comes back as a family.*

- **New custom body**, at the top of *Presets*, asks for a name and, if you like, a model, material, class or level of
  the project. *Man-made* starts from a station, satellite or base; *Natural* from a planet, moon or asteroid. The rest
  is changed in the inspector, once one is on the map. A right click on a shipped preset starts from that one.
- **Save as preset** keeps the selected body, with everything round it if you leave that on. Dropping it again adds the
  whole family in one step, named after the new body. An older Orrery adds the body alone.
- Your own presets have a small dot. A right click renames one, moves it to another group or to one you make up, puts
  the selected body of the same kind in its place, duplicates or deletes it.
- A deleted preset's file moves to `.pulsar/trash/orrery/` in the project. Bodies placed with it stay.
- A preset is one `.bodypreset` file in `assets/body_presets/`. A name in yellow means a file it asks for is missing;
  the tooltip says which.

### Own values

*Asking from a Blueprint is tried in Play and in a packaged game. Adding values by clicking is not.*

At the bottom of a body's settings, *Own values* keeps what your game wants to know: a text, a number or a yes or no, such
as `faction` or `docks`. A preset saved from the body keeps them. Blueprints ask with *Own Text*, *Own Number* and *Own
Yes or No*, each with the answer to give when the body does not have the value.

### AI assistants

With the editor's MCP server on, an assistant can work on an open system: `orrery_list_bodies`, `orrery_add_body`,
`orrery_edit_body`, `orrery_delete_body`, `orrery_check`, `orrery_save`, `orrery_list_presets` and `orrery_save_preset`.
They follow the same rules as the inspector, and each change to a system is one step to undo.

- Deleting takes along everything that goes round the body, unless `keep_children` is true. Locked bodies and the middle
  of the system stay.
- With several systems open, `file_path` says which one is meant. It must be the full path.

### In a level

1. Choose *Solar System* in the level editor's Create menu, or press *Put in the level* on the map of a system. Every star,
   planet and moon appears, and every ring.
   - *Easy To See In Editor* shows them large and close together while you edit, with the rocks of the belts. Turn it off to
     see the real sizes and places. The game always has the real ones, so do not put your own objects beside a planet while
     it is on. Systems from the Create menu start with it on.
   - *Planets Move* lets them go round in the game, *Days Per Second* says how fast. While you edit, everything stays where
     it is on day 0.
   - *Planets Turn* lets planets, moons and rocks turn round their own axis in the game, with what stands on their ground.
     *Turn Hours Per Second* says how many hours of their own day pass in a second, and below the system's file you see how
     fast the ground then moves. It is off unless you switch it on. A body with a linked level or class, or with objects of
     your own under it, does not turn. Physics on turning ground has not been tried.
   - What should travel with a planet has to be under it in the Hierarchy.

   ![A solar system in the level editor, with a sun, planets, a belt and a ringed giant](docs/images/level.png)
   *The Halcyon sample in the level editor, easy to see.*

   ![A brown giant planet with a banded ring and two moons](docs/images/level-ring.png)
   *Its ringed giant from nearby.*

2. **Origin body** puts the body the player is at in the middle of the world, where things are most exact.
3. **Star light** lights every body from its star. It casts no shadows. *Light strength* starts at 6, and *Night light* (0.05) lets planets and moons glow a little, so that night sides are not black. Set it to 0 for black night sides.
4. **Your own look.** Select a body on the map and open *My own look* in the inspector:
   - *Planet* gives the body real ground, with mountains and biomes, from a `.planet` file. It needs the
     [Gaea](https://github.com/HeadClot/Gaea) plugin. *Planet seed* gives several bodies different land from one file. It
     goes before a model and material. Without Gaea, and in the large and near view, you see the plain ball.
     With Gaea there are three buttons: *New planet* makes a file that suits the body, *Edit planet* opens the one it has,
     and *Climate from the orbit* makes that planet as warm as its stars and its air keep it. A base that is
     set on the ground stays on it, also when the planet changes later; that is worked out while the system is open here,
     so open and save it after you changed a planet file on its own. One from an older file, or a locked one, can hang in
     the air or stick in a mountain: the problem list says so, and a click puts it on the ground for good. The height is
     for Gaea's ground: if the plugin is missing later, the base does not touch the plain ball.

     ![Veyra on the map, with the picture of its planet file and the three buttons in the inspector](docs/images/own-planet.png)

     ![New planet gives a lava world a file of its own, and Edit planet opens it](docs/images/new-planet.gif)
     *A new planet for a lava world. The loading is cut out.*

     ![Veyra moves to a frozen orbit; Climate from the orbit freezes its planet too](docs/images/climate-from-orbit.gif)
     *Moved to a cold orbit, then the planet takes its climate from there.*

     ![Two bases are off the ground; a click on each line puts them on it](docs/images/on-the-ground.gif)
     *Two bases are put on the ground from the problem list.*

   - *Material* dresses the ball in a material of your project.
   - *Model* shows a model in place of the ball, with the model's own materials. Its longest side becomes the width of the
     body. *Turn* and *Move* set it straight, and *Centre* puts its middle in the middle of the body.
   - *Level or object* loads a `.level` file or a class there, at its own size. It goes before a planet, model and material.

   If something chosen here is missing, the problem list says so. For a planet, model or material the plain ball is shown.
   Link a level to one body only for now: the engine cannot show the same level twice. A class can be used on many.
5. The map and the level are separate tabs. Changes are made on the map:
   - **From the level to the map:** select the system, or anything of a planet or moon, and press the planet button in the
     header of the Hierarchy. The map opens with that body picked. With nothing selected it opens the level's only system.
     The system's properties have the same as a button, *Open in Orrery*, below its file.
   - **From the map to the level:** *Show in the level* selects the body and moves the camera to its lit side. It reads *Put
     in the level* when no open level has the system.
   - Changes on the map show in the level at once, also before you save. A packaged game has what was saved.
   - *Go > Focus Selected* stops outside a planet, so that all of it is in view.
6. You can rename or move the file, in the content browser or outside the editor: levels that are open follow it, and
   others do when you open them. Each file has its own id for that. A file made with an older Orrery gets one when you
   change and save it on the map; save the level after that too. When you copy a file, both have the same id, so a level
   cannot tell which of the two you moved.
7. A packaged game gets the `.starsystem` file and the classes by itself. A level that a body links to has to be listed
   in the project's `Pulsar/project.json`, under `levels`.

Game code asks through the object the solar system is on. In Rust, `days` after time zero:

```rust
use crate::plugins::StarSystem;

if let Some(system) = StarSystem::on(cx.world, star_system_object) {
    if let Some(moon) = system.body("Moon") {
        let metres = system.world_position_m(cx.world, moon, 0.0);
    }
}
```

Blueprints have the same under *Solar System*: Has Body, Current Day, Body Position, Body Velocity, Body Front, Body Type
Name, Body Parent, Body Number, Body Object and Center On Body, and the nodes for [own values](#own-values) and
[jump points](#jump-points-between-systems).

### Jump points between systems

Select a jump point (or a structure, such as a jump gate) and use **Leads to** in the inspector. Choose another system of the project and one of its points, or **Make one there** to add a point far from that system's star. With **Two-way** on, both ends lead to each other. **Go to the other end** opens the other system with that point selected, and the problem list reports an end that is missing or does not lead back. A broken link also offers **Pick again**. The list warns about a linked point that moves along its orbit (**Hold it**) or lies inside a planet or star (**Move the point**), and notes a system with no way in or out. Deleting a point that others lead to asks first and names those systems. Linked systems are packed with the game. A copied system file gets an id of its own when a system is opened or *Connections* is shown, and its links that do not lead back are reported. **Opening** chooses what surrounds the way in: clear glass, glowing skin, no ball, swirling threads or a dark ring.

![The inspector of a jump point: what it leads to, with Go to the other end, Change, Unlink and Play the look](docs/images/jump-inspector.png)

#### Flying through

In a game, a ship that comes within a point's arrival distance wakes it. Fly into its mouth and you go through a tunnel, in the colour of the star at each end unless *Point colour* says otherwise, and come out at the other end, facing away from the point, with the speed you came with (up to a limit). The inspector sets each point's mouth width, time in the tunnel, fastest way out, which way out, whether it waits for the game to ask, and whether it is hidden at first.

- **Who flies:** the object the player possesses, or the one the game names with *Set Traveller*, or else the level's camera object. The game's free camera cannot be taken through.
- **Far out:** physics stops moving things that are thousands of kilometres from the middle of the world. Use *Center On Body* on the point before the last approach.
- **Ships with their own flight code:** a physics body is given its speed. Code that keeps a speed of its own takes it from *On Jump Arrived*.
- **What stays behind:** every body of the old system is made anew, so linked classes start again. Keep what must be remembered in the game instance.
- **Events:** *On Jump Point Woke*, *Jump Point Opened*, *Jump Started*, *Jump Arrived*, *Jump Refused* and *Jump Failed*.
- **Nodes:** *Jump Point Count*, *Jump Point*, *Jump Point State*, *Jump Point Distance*, *Jump Destination*, *Lock Jump Point*, *Reveal Jump Point*, *Jump*, *Cancel Jump* and *Set Traveller*. Saved games keep what is locked and revealed.

![A jump point in a running game: a glass ball in a cloud of gas, with two buoys to the left](docs/images/jump-point.png)

#### What you can set on a point

Each end of a link has its own settings, in the inspector.

| Group | Settings |
|---|---|
| Look | *Point colour* (the star's colour unless you choose one), *Gas cloud size* (0 removes the cloud), *Opening* (clear glass, glowing skin, no ball, swirling threads, dark ring), *Buoys* |
| Travel | *Jump starts* (by flying in, or when the game says), *Mouth width* (200 m), *Time in tunnel* (12 seconds), *Fastest way out* (500 m/s), *Way out, turned* and *tipped* |
| Hazards | *Unstable*, *How unstable* (0 to 100), *Stays open*, *Stays shut*, *Damage a hit*, *If it shuts on a ship* (off course, nothing changes, thrown back) |
| Sound | *Opening sound* and *Tunnel sound*, from files of the project |
| Access | *Hidden at first*; the game can also lock and reveal it |

The shape of the tunnel cannot be changed, and a point takes no materials or models of your own.

#### Look, sound and comfort

- **The tunnel** is a winding cave with lit walls; over its second half the colour turns into that of the system ahead, and a ragged way out opens onto it.
- **Buoys:** lamps lead to the mouth from the side ships come out on. *Buoys* sets how many pairs, and 0 turns them off. They are scenery.
- **Sounds:** *Opening sound* and *Tunnel sound* take files of the project. There are no built-in sounds, so without them a jump is silent. They need the audio plugin.
- **Unstable:** a point can open and shut, with lightning and rock in its tunnel that a ship has to steer round.
- **Play the look** in the inspector shows the point opening, its tunnel and the way out in the level, without pressing Play.
- **Calm Jumps** on the solar system object softens shaking and flashing. **Jump Quality** there (1 to 3) lowers the cost on slower graphics cards.

![The entrance of a jump point: a swirl round a glass ball in a blue cloud, then into the tunnel](docs/images/jump-entrance.gif)

![Travel through the tunnel: its colour turns from blue to the orange of the far point](docs/images/jump-travel.gif)

#### Connections, the view of every system

Where each system sits is kept in one file of the project, `assets/galaxy.galaxy`, in light years. It holds places
only: links stay in the system files, so the two cannot disagree. Moving a system writes it at once, and *Undo* in
*Connections* takes the move back. Until the first move there is no file.

![Dragging Sol in the Connections view: the distances on its links change as it moves, and the inspector shows its place](docs/images/galaxy-move.gif)

- The distance is shown on each link (*Distances*), over a light year grid (*Grid*).
- Choose a system to type its place, or to see the nearest ones. Shift-click a second system to measure to it.

  ![A dashed line from Twin suns to Outpost, with 7.38 light years on it and in the inspector](docs/images/galaxy-measure.png)

- *Arrange* asks first once there is a file, because it changes every distance.

  ![Arrange asks, moves every system, and Undo takes it back](docs/images/galaxy-arrange.gif)

- A system file that is gone leaves a broken link and a place in the galaxy file, each with a button to clear it.

  ![The problem list after a system file was deleted: Unlink for the link and Remove for its place](docs/images/galaxy-missing.png)

- In a game, the nodes *Get Star System Place*, *Is Star System Placed* and *Get Distance Between Systems* read the
  file. From Rust: `orrery_component::galaxy`.

![The Connections view: five star systems with their links, one of them one-way, and the selected link in the inspector](docs/images/connections.png)

**Connections** in the toolbar shows every solar system of the project and the links between them. Drag systems to arrange your galaxy, and drag from a system's **+** to another to link them. A renamed system file is followed. Hidden points are left out of *Jump Point Count* and *Jump Point* until the game reveals them. AI assistants can list, link and unlink with `orrery_list_connections`, `orrery_link_jump` and `orrery_unlink_jump`. The problem list warns about objects placed by hand under a body of a system with jump points, because after a jump they would be in the next system.

### Keys and mouse

The button at the right of the toolbar lists every command with its key. You can change the keys in the editor's
settings. The panels can be dragged and resized; *Reset layout* puts them back.

| Mouse and keys | What they do |
|---|---|
| Wheel | Zoom in or out at the pointer |
| Drag a body, an orbit or a handle | Change it. Alt: no snapping |
| Drag empty space | Pan |
| Right-drag or middle-drag | Tilt and turn |
| Point at a body or an orbit | See its distance and how long one round takes |
| Click | Select. On empty space: select nothing |
| Shift-click or Ctrl-click | Select several |
| Right-click | The menu |
| Double-click, or F for the selected body | Fly to it |
| Space | Play or stop time |
| M | Measure between two bodies |
| G | Generate random planets and moons |
| Home | Show the whole system |
| 1 / 2 | True scale / Spread out |
| T | Top or tilted view |
| Escape | Cancel a drag, close a card, or give up a day you are typing |
| Ctrl+D | Duplicate to the next free orbit |
| Ctrl+C / Ctrl+X / Ctrl+V | Copy / cut / paste |
| Delete | Delete, with everything round it |
| Shift+Delete | Delete, but keep what goes round it |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+S | Save |
| Ctrl+F | Find a body |
| S | Snapping on or off |
| A | Fill |
| P | Give a new parent |
| L | Lock or unlock |
| H / Shift+H | Hide / show everything hidden |

The camera jumps instead of flying when *Reduce Motion* is on in the editor's settings.

### Samples

Copy one from `samples/` into your project and double-click it.

| File | What it shows |
|---|---|
| `halcyon` | A made-up system with moons, a belt, a ring and a comet |
| `outpost` | One planet and its moon with every kind of structure |
| `real_sun` | The Sun, its eight planets and the Moon |
| `twin_suns` | Two stars round a shared balance point |
| `broken` | One of each mistake the warnings look for. Try the fixes on it |
| `crowded` | 200 bodies and 5 belts, for measuring speed |
| `sol`, `alpha_centauri` | Our solar system and our nearest neighbour, with a jump between them. Put both in `assets/systems` |

## Known limits

- The game does not draw belts: at real size their rocks are too far apart to see one. Rings and small clusters are drawn.
  None of them can be hit.
- A file cannot be dragged from the content browser into a level: the engine does not know plugin files there. Use *Put in
  the level* on the map.
- A level can be linked to one body only, because the engine cannot show the same level twice
  ([reported](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/2657)).
- If you close a tab that was already open when the editor started and choose *Discard changes*, Orrery offers the
  discarded work again the next time you open that file. Choose *Throw it away*. The engine keeps such tabs alive after
  they are closed, so Orrery is not told. Open levels can show the discarded work until the editor starts again
  ([reported](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/2653)).
- A default key that you *remove* in the settings can come back until the settings are applied again.
- A jump cannot take the game's free camera through, only a possessed object, a named one or the level's camera object.
- A ship thousands of kilometres from the middle of the world cannot fly to a jump point until *Center On Body* puts the
  point in the middle.

## For developers

| Crate | Folder | What |
|---|---|---|
| `orrery_plugin` | `.` | The root: the one place that registers the file type and its editor |
| `orrery_core` | `core/` | The file, orbits, units, belts, game scales and the rules of a jump. No engine, no UI |
| `orrery_design` | `design/` | The map's maths, the presets and the rules of editing. No engine, no UI |
| `orrery_component` | `component/` | Solar systems in levels, jumps and their tunnel, and the questions game code can ask. The part a game links |
| `orrery_editor` | `editor/` | The tab that opens a system, and the map drawn on the graphics card |

`.starsystem` is JSON. Only what the designer decided is saved; gravity, density and orbit time are worked out. Bodies
are sorted by id, so two people's changes usually merge.

Run from the engine folder:

```
cargo test -p orrery_core                          the file and the maths
cargo test -p orrery_design                        the map's maths, editing, checks and generating
just test-crate-release orrery_component           solar systems in levels, with the libraries they load
just test-crate-release orrery_editor              reading and saving files, the map's shader
cargo check -p orrery_plugin --tests               the plugin against the engine
sh plugins/vendor/orrery/samples/make.sh           write the samples again
```

`core/tests/reference_orbits.csv` is the independent 50-digit calculation. `make_reference_orbits.py` beside it makes
it. Rules for contributors, people and AI agents alike, are in [AGENTS.md](AGENTS.md).

## Licence

[MPL-2.0](LICENSE)
