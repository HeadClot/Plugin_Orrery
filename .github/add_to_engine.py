"""Adds Orrery's crates to the engine's workspace, for CI.

The engine does not list Orrery yet, so its Cargo.toml needs a line per crate in
`members` and one in `[workspace.dependencies]`. Run from the engine's root, with
Orrery checked out at plugins/vendor/orrery. Does nothing if they are already there.
"""

from pathlib import Path

ROOT = "plugins/vendor/orrery"
# Package name and folder under ROOT ("" is the root crate).
CRATES = [
    ("orrery_plugin", ""),
    ("orrery_component", "component"),
    ("orrery_core", "core"),
    ("orrery_design", "design"),
    ("orrery_editor", "editor"),
]


def add_after(text, anchor, lines):
    """Puts `lines` straight after the line that is exactly `anchor`."""
    marker = f"\n{anchor}\n"
    if text.count(marker) != 1:
        raise SystemExit(f"expected one '{anchor}' line in the engine's Cargo.toml")
    return text.replace(marker, marker + "".join(f"{line}\n" for line in lines))


def main():
    manifest = Path("Cargo.toml")
    text = manifest.read_text(encoding="utf-8")
    if ROOT in text:
        print("The engine already lists Orrery.")
        return
    folders = [(name, f"{ROOT}/{folder}".rstrip("/")) for name, folder in CRATES]
    text = add_after(text, "members = [", [f'    "{path}",' for _, path in folders])
    text = add_after(
        text,
        "[workspace.dependencies]",
        [f'{name} = {{ path = "{path}" }}' for name, path in folders],
    )
    manifest.write_text(text, encoding="utf-8", newline="\n")
    print("Added Orrery to the engine's workspace.")


if __name__ == "__main__":
    main()
