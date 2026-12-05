# purr-pause project context

This file is the only project-state record. Agents obey `.cursor/rules/workflow.mdc`.

## Purpose

purr-pause is a small native break reminder for GNU/Linux.
The program does not use Qt, GTK, or Electron.
The specification is `docs/SPEC-mvp-v0.0.1.md`.
The package version in `Cargo.toml` is 0.0.2.

## Presenter

The X11 presenter in `src/present/x11.rs` is the primary draw path.
The presenter uses a pixmap and PutImage.
The presenter honors pixmap depth and stride.
The full-screen phase grabs the keyboard.
The small window and the full window set `WM_CLASS` to `purr-pause`.
Wayland support is only a stub in the dependencies.
The MVP uses X11 when X11 is available.
The program draws the cat and the captions by a blit into a buffer.
The draw code is in `src/present/`.

## Configuration

The configuration file is `~/.config/purr-pause/config.edn`.
The file uses EDN-LD.
The file must contain `:context`.
The prefix is `urn:purr-pause:config:`.
Each setting in the test context has a Russian `rdfs:comment`.
See `src/config.rs` and the test `described_context_loads`.
The presenter reloads the file about once a second.
A reload keeps the current break mode.
CLI flags stay stronger than the file.
The test is `reload_keeps_cli_stronger_than_file`.

## Command line

The CLI flags in `src/cli.rs` override the file values before the break loop starts.
The same overrides stay stronger after a live reload.
The command-line arguments have priority.

## Captions

The break captions are Russian.
The text comes from `RhythmSnapshot`.
The caption code is in `src/present/overlay.rs`.
The font is 5 by 7 pixels in `src/present/font.rs`.
The drawer wraps a line on spaces.
A glyph stays inside the 240 pixel frame.
The test is `long_line_wraps_without_clipping_glyphs`.

## Installation

`packaging/install.sh` installs the program for one user.
The script copies the binary to `~/.local/bin`.
The script writes the `.desktop` file to `~/.local/share/applications/`.
The menu name is `purr-pause` plus the version from `Cargo.toml`.
The script installs hicolor icons at 48 and 256 pixels.
The icon name is `purr-pause`.
`Exec` is the absolute path of that user binary.
The script runs `update-desktop-database` when that command exists.
The script sets `Icon=purr-pause` on an existing Plank dock item.
`packaging/build-deb.sh` builds a local thin `.deb` with `dpkg-deb`.
The script does not use debhelper.
The script does not upload the package to Debian.
The package installs the binary to `/usr/bin/purr-pause`.
The package installs the desktop file to `/usr/share/applications/`.
The package installs the same hicolor icons.
The package `Exec` is `/usr/bin/purr-pause`.
On this machine the user desktop file overrides the package file.
`packaging/README.md` states when to use each method.
Do not commit a `.deb` from the repository root.

## Cat

The selected silhouette is poster-a.
The reference file is `/tmp/purr-pause-cat-prototypes/poster-a.png`.
The reference file stays outside the repository.
`src/present/cat.rs` stores a packed mask of that pose.
The presenter blits the mask on a cream panel.
The cat has one yellow eye.
The cat has a small vertical bob.
The program does not play a walk animation.
Six static prototype frames are in `/tmp/purr-pause-cat-prototypes`.
The prototype styles are poster, ink, and geometric.
A separate pixel-art pair does not exist.

## Tests

`cargo test` runs the unit tests for rhythm, the CLI, configuration, X11 pack and stride, captions, and the cat.
Link with `RUSTFLAGS="-L .local-lib"` on this machine.
`.local-lib` holds a `libxcb.so` symlink.
Do not commit `.local-lib`.
You can build a release binary on this machine.
The tree can contain `purr-pause-x86_64`.
Do not commit that binary.

## Sound

`assets/purr.wav` is a 25 second public-domain purr.
The source note is `assets/PURR-SOURCE.txt`.
The purr plays in phase 1 and in phase 2 when `:purr-enabled` is true.
The SPEC comment for `:purr-enabled` states both phases.
The player uses PipeWire when that device accepts playback.
Otherwise the player uses ALSA.
A live reload updates the volume and the enable flag.

## Next work

Give the small cat a real transparent ground on X11.
Use ARGB or XShape.
Do not paint a cream panel as a fake transparent ground.
Move the small cat along the bottom of the screen.
Keep the walk speeds in a declarative table.
Draw a rounded backing only under the caption text.
Do not change the 5 by 7 font.
A click on the cat plays a short reaction and the purr.
That click does not dismiss phase 2.
Add a walk cycle only after a later decision.
Finish the Wayland presenter when the project needs it.
