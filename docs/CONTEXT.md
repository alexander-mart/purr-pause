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

## Command line

The CLI flags in `src/cli.rs` override the file values before the break loop starts.
The command-line arguments have priority.

## Captions

The break captions are Russian.
The text comes from `RhythmSnapshot`.
The caption code is in `src/present/overlay.rs`.
The font is 5 by 7 pixels in `src/present/font.rs`.
This caption work is committed and pushed.

## Installation

`packaging/install.sh` installs the program for one user.
The script copies the binary to `~/.local/bin`.
The script copies the `.desktop` file to `~/.local/share/applications/`.
The script runs `update-desktop-database` when that command exists.
`packaging/build-deb.sh` builds a local thin `.deb` with `dpkg-deb`.
The script does not use debhelper.
The script does not upload the package to Debian.
The package installs the binary to `/usr/bin/purr-pause`.
The package installs the desktop file to `/usr/share/applications/`.
`packaging/README.md` states when to use each method.

## Cat

The selected silhouette is poster-a.
The reference file is `/tmp/purr-pause-cat-prototypes/poster-a.png`.
The reference file stays outside the repository.
`src/present/cat.rs` draws that side-view pose on a cream panel.
The program does not play a walk animation.
Six static prototype frames are in `/tmp/purr-pause-cat-prototypes`.
The prototype styles are poster, ink, and geometric.
A separate pixel-art pair does not exist.

## Tests

`cargo test` runs the unit tests for rhythm, the CLI, configuration, X11 pack and stride, captions, and the cat.
You can build a release binary on this machine.
The tree can contain `purr-pause-x86_64`.
Do not commit that binary.

## Next work

Add a walk cycle only after a later decision.
Finish the Wayland presenter when the project needs it.
Add sound through PipeWire or ALSA when the core is ready.
The specification describes the sound.
