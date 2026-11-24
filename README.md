# MicroToys

A top-down toy-car racing game written in Rust with [Bevy](https://bevyengine.org/).

## Features

- Career mode with four cups of increasing difficulty, points per race and cup standings (progress is saved to disk)
- Showroom for choosing and upgrading your car
- Procedurally generated tracks with terrain and scenery
- AI opponents, minimap, sound effects and visual effects

## Run

Requires [Rust](https://rustup.rs/).

```bash
cargo run --release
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
