# MicroToys

![MicroToys gameplay showcase: races on several track themes, jumps, the garage and the game modes](screenshots/showcase.webp)

A top-down toy-car racing game written in Rust with [Bevy](https://bevyengine.org/).

## Features

- Career mode with four cups of increasing difficulty, points per race and cup standings (progress is saved to disk)
- Showroom for choosing and upgrading your car
- Procedurally generated tracks with terrain and scenery
- AI opponents, minimap, sound effects and visual effects

## Download

Get a build from [GitHub Releases](https://github.com/karlstulik/MicroToys/releases).

| System | Status |
| --- | --- |
| Windows 10/11, 64-bit | Supported |
| Linux, 64-bit | Experimental |
| macOS on Apple Silicon | Experimental |

The builds are not signed by a registered developer. On Windows, SmartScreen may warn you (More
info > Run anyway). On macOS, the first launch is blocked until you allow it in System Settings >
Privacy & Security.

## Saves

| System | Folder |
| --- | --- |
| Windows | `%APPDATA%\MicroToys` |
| macOS | `~/Library/Application Support/MicroToys` |
| Linux | `$XDG_DATA_HOME/microtoys`, or `~/.local/share/microtoys` |

Set `MICROTOYS_DATA` to use another folder.

## Run from source

Requires [Rust](https://rustup.rs/).

```bash
cargo run --release
```

## Package a release

Releases are built on your own computers; each script packages only for the system it runs on, into
`dist/`, and attaches the package to a draft GitHub release `v<version>`, creating the draft if
needed. Check the draft and publish it on GitHub.

Uploading needs the [GitHub CLI](https://cli.github.com/), signed in with `gh auth login`, and a
commit that is pushed with no uncommitted changes. Run the script for each system on that same
commit. To only make the package, add `-NoUpload` (Windows) or `--no-upload` (Linux and macOS).

Windows:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\package.ps1
```

Linux (64-bit) or an Apple Silicon Mac (the libraries Linux needs are listed in the script):

```bash
bash scripts/package.sh
```

## Version

Current version: see `Cargo.toml` or run `cargo run --release -- --version`; it is also shown on the
title screen. Changes are listed in [CHANGELOG.md](CHANGELOG.md). Raise the version with
`cargo bump <major|minor|patch>`.

## Controls

| Action | Keyboard | Gamepad |
| --- | --- | --- |
| Accelerate / brake | W / S or Up / Down | Triggers / stick |
| Steer | A / D or Left / Right | Left stick |
| Menu select | Arrow keys, Enter | Stick, confirm button |
| Back | Esc | Back button |

## Project layout

- `src/main.rs` – app setup and Bevy glue
- `src/game.rs`, `src/career.rs` – game state and career mode
- `src/car.rs`, `src/input.rs` – car physics and input
- `src/track/` – track layout, road, terrain, scenery and textures
- `src/ui/`, `src/showroom.rs`, `src/minimap.rs` – menus, HUD and showroom
- `src/gfx.rs`, `src/fx.rs`, `src/sfx.rs` – graphics helpers, effects and audio
