# MicroToys – AI reference

Top-down toy-car racing game. Rust 2021, Bevy 0.20 (`wav` feature only). Binary crate `microtoys`, plus a tiny `xtask` package that prints `cargo cmds`. ~11k lines, no asset files apart from the music (textures and sound effects are generated at runtime).

## Commands

```bash
cargo run --release          # play
cargo dev                    # fast iteration: `run --features dev` (Bevy dynamically linked; not for release)
cargo tune -- puddles        # `run --features dev,bench`: small window, infinite eastbound strip (sliding window, tiled dirt), ramping sliders (see `src/bench.rs`, `src/track/bench.rs`)
cargo tune -- 42 mud_patches # optional seed before feature name; aliases: mud, jump, crest, ...
cargo tune -- mapgen        # map generator tuner: whole random map on autopilot + sliders for the generator's rules and limits (`src/plugins/mapgen.rs`)
cargo tune -- 7 sheet 24  # contact sheet of 24 random roads from seed 7 -> sheet.png (no window)
cargo build-release          # compile the play build (`build --release`)
cargo build-dev              # compile the fast-iteration build (`build --features dev`)
cargo build-tune             # compile the feature bench (`build --features dev,bench`)
cargo test                   # unit tests (car, career, gfx, input, net, track, tuning, ui)
cargo clippy                 # main.rs allows too_many_arguments / needless_range_loop on purpose
cargo cmds                   # cheat sheet of the commands above (`xtask`; `cargo help` is reserved)
cargo bump minor             # raise the version (major|minor|patch|x.y.z) in Cargo.toml and date CHANGELOG.md (`xtask`)
```

Debug environment variables (read in `src/main.rs`):

- `cargo run -- <seed>` (or `-- --seed <seed>`) – fixed random map from the command line; overrides `MICROTOYS_SEED`
- `MICROTOYS_TUNE=key=value,key=value` – override tuning values (see `src/tuning.rs`); `MICROTOYS_TUNE_DUMP=1` prints the changed ones at start-up
- `MICROTOYS_MAP=theme=2,cross=jump,hairpin=2,corner=0` – ask the generator for a theme, crossing (`none|flat|jump|bridge`) and element counts (names from `track::element_names`, spaces as `_`); best effort, see `track/spec.rs`. Road features (see `spec::FEATURES`: puddles, mud, stones, hills, lakes, woods, boulders, `bridges`/`jump_crossings`/`flat_crossings` as 0 or 1, ...) use the same syntax: `puddles=0`, `mud_patches=4`, `stones=20`, `bridges=1`
- `MICROTOYS_SEED=<u64>` – fixed random map
- `MICROTOYS_DATA=<folder>` – keep the saves there instead of the user's data folder (`src/paths.rs`); no old saves are copied in. Set it to a scratch folder for any debug or automated run: several `MICROTOYS_START` screens overwrite the saves
- `MICROTOYS_SHOT=<file.png>` – save a screenshot after `MICROTOYS_FRAMES` frames (default 60), then quit
- `MICROTOYS_RES=<W>x<H>` – window size (default 1024x896)
- `MICROTOYS_LEVEL=<n>` – fit part n (0 stock, 1, 2) in every slot
- `MICROTOYS_PARTS=a,b,..` – fit an option per slot in shop order (engine, tyres, suspension, aero, body, nitro)
- `MICROTOYS_THEME=<0..4>` – force theme (meadow, racetrack, desert, snow, autumn)
- `MICROTOYS_CROSS=none|flat|jump|bridge` – force the crossing type (ignored on paved themes)
- `MICROTOYS_START=career|calendar|event|split|title|main|multiplayer|menu|controls|graphics|help|shop|race|results|cupresults`, `MICROTOYS_BUY=<i>`, `MICROTOYS_DIRT=<0..1>`, `MICROTOYS_AUTO=1` (AI drives the player) – jump to a screen / set up a state

Use SEED + SHOT to verify visual changes headlessly-ish. Dev profile is `opt-level = 1` (deps at 3), so debug runs are playable.

## Architecture

Game logic is plain Rust in a `Game` resource; Bevy is glue, organised as plugins. The `Frame` sets chain systems each frame: `game_update → fit_view → sync_track → render_dynamic → showroom → hud → minimap → play_sfx → shot`.

| File | Role |
| --- | --- |
| `main.rs` | Seeds RNG, builds the `App` from `DefaultPlugins` + `MicroToysPlugins` |
| `plugins/` | One small plugin per concern (`logic`, `scene`, `showroom`, `hud`, `minimap`, `audio`, `window`, `debug`); per-frame order via the `Frame` system sets in `plugins/mod.rs`. Debug env vars live in `plugins/debug.rs` |
| `game.rs` | `Game` resource, `State` (Countdown/Race/Results/Shop/CupSelect/CupResults), `Page` (Main/Career/Options/Difficulty/Help), `Mode`, rules |
| `car.rs` | Car physics, AI, collisions, `Tune` (6 slots of swappable parts plus 3 tuning dials, applied to a car as `Mods`; `Look` is the cosmetic add-on levels derived from it), `LAPS`=4 |
| `drivers.rs` | The 20 AI drivers (plain Rust, own RNG): six skills each (`car::PACE`..`NITRO`, fed to `Car::aspects` and used by `ai_controls`), xp/levels, a purse, and a garage of one `Tune` per car design. After every real race (`Game::update_drivers`) the drivers in it bank their place, the rest race off screen (`Drivers::after_race`), and everyone learns, shops (`Driver::manage`) and sets dials for the road (`Driver::prepare`). Career cups and quick play draw rivals by rank window (`career::FIELD_RANKS` / `QUICK_RANKS`). World saved to `drivers.sav` (gitignored); a new career resets it. Online play still uses the stock `RIVALS` |
| `career.rs` | Calendar (`day` from `START_DATE`, +1 per career race or Skip Day), scheduled `Event`s (cup or single race, joined → `full`, days booked, missed if not raced on the start day; own saved RNG `ev_rng`), the dashboard in `game.rs::update_dashboard`. Four cups, points, standings, the cup's three rival drivers; saves to `career.sav` (key=value text, written via tmp file + rename; gitignored) |
| `track.rs` + `track/` | Procedural circuit: `layout` (grid cells + road shapes), `road` (smooth ribbon, banking, puddles), `terrain`, `mesh`, `scenery` (largest file), `textures` (32x32 tiles, themes) |
| `ui/` | `Hud` description (`mod.rs`), 2D drawing (`draw.rs`), menu screens and the shop (`screens.rs`), the shared garage panels, cards, arrows and rows (`widgets.rs`) |
| `input.rs` | Merges WASD + gamepad into the arrow/Enter/Esc keyboard input the logic reads – add new bindings here, not in game code |
| `gfx.rs` | `Color`, `GMesh` (CPU triangle mesh uploaded to Bevy), tiny RNG (`gfx::rng`, seeded via `srand`) |
| `net.rs` | Online play over UDP (std sockets, no extra crate): wire format, `Host`, `Client`, loopback test. Plain Rust, no Bevy. The `online_*`/`net_*` methods at the end of `game.rs` connect it to the race |
| `graphics.rs` | Automatic and saved graphics settings: the first-run test (`FrameWatch`, `AUTO_LEVELS`, run with v-sync off), the later step-down when frames stay slow, and `settings.sav` in the data folder (skipped with `MICROTOYS_SHOT` / `MICROTOYS_AA` and in the tuner) |
| `tuning.rs` | Table of live-tunable numbers (ramps, bridges, jump and grip physics): one `tunables!` row each, read as `tuning::ramp_h()`. Overrides come from `tuning.txt` (gitignored) then `MICROTOYS_TUNE`. Add new tweakable numbers here, not as `const`s |
| `bench.rs` | CLI feature names, minimal `MapSpec` per feature, which `tuning.rs` rows appear in the bench window |
| `plugins/mapgen.rs` | Feature `bench` only, `cargo tune -- mapgen`: the full game on autopilot plus a tuner window for the `Map generator/*` rows of `tuning.rs` (crossing chances, loop detours, tries, section counts, hills/lakes/woods/rock and road-feature limits and rules: ramps, humps, pools). One tab per `Map generator/<group>`, plus Stats, Elements (per-element counts) and Theme; `gen_rule_*` rows are checkboxes and `_min`/`_max` pairs share one range slider; Live apply starts off. Same seed is rebuilt on every change; "New seed" draws another, "Sample 24" averages a batch of layouts (`track::sample_layouts`) |
| `plugins/bench.rs` | Feature `bench` only: preview, a feature list, and a tuner window of sliders; rebuilds the map after a new feature or a track-baked slider change |
| `track/spec.rs` | `MapSpec`: theme / crossing / per-element and feature counts (`MICROTOYS_MAP` or the feature bench). With counts set, `Layout::random` tries 600 loops instead of 30 and keeps the closest; `spec::last_counts` reports what the map really has |
| `paths.rs` | Where `career.sav` and `drivers.sav` live (per-user data folder; a temp folder in unit tests), atomic writes, and the one-time copy of saves from the old place. `tuning.txt` stays in the working directory |
| `scripts/package.ps1`, `scripts/package.sh` | Release packages in `dist/`, built locally only (no CI / cloud builds): `.ps1` on Windows, `.sh` on Linux or an Apple Silicon Mac (both labelled experimental). Each builds only for the system it runs on and attaches the package to a draft GitHub release `v<version>` with `gh` (`-NoUpload` / `--no-upload` to skip), so running either script without that flag uploads; publishing the draft is done by hand. Keep the two scripts' upload checks the same |
| `version.rs` | Game version: `VERSION` from `Cargo.toml` (single source), `COMMIT` short git hash from `build.rs`; `label()` shown on the title screen, main menu and window title; `--version` flag in `main.rs`; `save_header` / `check_save` tie saves to the major version |
| `fx.rs`, `sfx.rs`, `minimap.rs`, `showroom.rs` | Particles/effects, synthesised WAV sounds, corner minimap, shop test-drive camera / garage turntable |

## Key concepts

- **Grid track**: map is `COLS`x`ROWS` = 8x7 cells of `PIECE` = 128 px (`SCREEN_W`x`SCREEN_H` = 1024x896). Road shapes (Straight 1 cell, Corner 1, Sweeper 2x2, Chicane 3x2, Hairpin 3x3) are rotated/mirrored into a closed loop. Land texture extends 640 px margin around the screen.
- **Diagonal pieces**: `dogleg` (3x2, 45° cut-across) and `chamfer` (2x2, 90° turn as two 45° bends) in `track/layout.rs`; their lines are polylines rounded by `rounded()`.
- **Crossings / jump ramps**: ~60% of maps start from a figure-8 (`layout::figure_eight`) that passes through one cell twice (`crossing_cell`); that cell and its 4 neighbours stay plain straights. In `build_road` the horizontal pass gets ramps (`RAMP_H`/`RAMP_LEN`) and a trench (`GAP_HALF`; `Road::lift`/`gap`/`no_wall`) that cars leap, while the vertical pass runs along the trench floor at the same height. Lumps, puddles and mud keep clear of it.
- **Online play** (`Mode::Online`, `State::Lobby`, `net.rs`): host-authoritative, up to 4 humans, the rest of the 4 cars are AI run by the host. The host runs the normal race (`update_race_online`), driving guests' cars from their received `Input`, and sends 30 Hz snapshots. A guest runs the same physics on its own car (prediction) and replays the host's controls (`net_ctl`) for the others, then eases everything towards each snapshot (`follow_host`); laps, places and results are the host's. On every machine `cars[0]` is the car that machine drives (`net_order` maps to the host's numbering) so camera, HUD and sounds need no changes. Packets are idempotent state, so there is no resend logic; the map comes from the host's seed (`srand` + `Track::generate`). To try it on one PC: run two copies, Multiplayer > Host Online Game in one, Join Online Game `127.0.0.1` in the other. Changing a packet layout means bumping `net::VERSION`.
- **Scenery is two-phase**: `plan` runs before terrain is finalised (levels ground under big objects); `Scenery::emit` builds meshes afterwards on the final terrain.
- **Pseudo-3D**: scene is drawn in screen pixels with y flipped; heights via `depth_z`; `FAR_SCALE` = 1.0 (no perspective). `draw_poly` / `draw_poly_shaded` are the polygon primitives.
- **Surfaces** (`Surface`) affect car speed/grip; suspension, tyre and body parts soften penalties.
- **Randomness** goes through the global `gfx::rng`; don't use another RNG or seeded runs stop being reproducible.

## Conventions

- Module and public items have `///` / `//!` doc comments explaining intent; match that style.
- Prefer small helper functions over wide parameter lists only when it helps readability (the lint allow is intentional).
- No external assets: generate textures/sounds in code. The one exception is the music: each tune is composed in LMMS (`music/<name>.mmp`) and its render `music/<name>.wav` (a whole number of bars, 32 kHz stereo) is built into the binary by `plugins/music.rs`: `menu` (32 bars at 150 bpm) for the title screen and menus, `garage` (also split-screen car select), `career` (also the online lobby), `results` and `champion` (cup results) for the screens between races, and the race playlist `green-flag`, `outlaw-run`, `pit-lane`, `victory-lap`, `thunder-oval`, `last-lap`, `iron-mile`. Volumes for music and effects are set in Options > Sound and saved with the graphics settings. A new render must loop seamlessly: cut the second pass of the song repeated (not a single pass) and crossfade its last 10 ms into the end of the first pass, because synth phases differ between passes.- Keep game rules out of Bevy systems; put them in `game.rs` / `car.rs` so they stay unit-testable.
- Don't commit `target/`, `career.sav`, `drivers.sav` or their `.tmp` files.
- **Versioning**: semver, the number lives only in `Cargo.toml`. Add user-visible changes under `## [Unreleased]` in `CHANGELOG.md`. Major = breaks saves or online play with older builds (also bump `net::VERSION` for packet changes), minor = features, patch = fixes. Both save files start with `version=` (`version::save_header`) and load only within the same major (`version::check_save`); within a major the format may only gain keys (old builds ignore unknown ones), never rename, drop or reinterpret them. A format break means a major bump plus an upgrade path in `check_save`, or old saves are dropped. Release with `cargo bump`, commit, `git tag vX.Y.Z`.
- Keep `screenshots/README.md` up to date: a list of images grouped by artifact type (surfaces, crossings, ...). Update it whenever a screenshot is added, renamed or removed.
