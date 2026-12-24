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
- Text people read goes in `editor/locales/en.yml`, in plain English.
- Never read or write a file on the thread that draws. Use `cx.in_task` (`ui_common::in_task`), as `editor/src/panel.rs` does.
