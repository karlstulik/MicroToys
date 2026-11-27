# Changelog

All notable changes to MicroToys are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the game uses
[semantic versioning](https://semver.org/):

- **major** – breaks older saves (`career.sav`, `drivers.sav`) or online play with older builds.
  Saves record the version that wrote them and load only in builds of the same major version, so
  within a major the save format may only gain new keys. A major release either upgrades the
  previous major's saves (`version::check_save`) or starts players fresh
- **minor** – new features, tracks, cars or modes
- **patch** – fixes and tuning

Add notes under `[Unreleased]` as you go. `cargo bump <major|minor|patch>` sets the new version in
`Cargo.toml` and moves those notes under a dated heading; then commit and tag it (`git tag v1.1.0`).

## [Unreleased]

### Added

- Start beeps during the race countdown: one for each of 3, 2, 1 and a higher, longer one at the
  start.

## [1.2.0] - 2026-11-27

### Added

- Theme music on the title screen and in the menus.
- Music during races: seven songs that take turns, one per race.
- Music for the garage, career calendar, race results, cup results, split-screen car select and
  online lobby.
- Options > Sound: separate volume settings for music and for sound effects, saved between runs.
- The first time the game runs, it tests the computer behind the title screen and picks the
  graphics settings that run smoothly, with anti-aliasing on fast computers. Options > Graphics >
  Preset: Auto runs the test again.
- Graphics settings are now saved.

### Changed

- The game does less work each frame, to run more smoothly on slower computers: older tyre tracks
  are redrawn only when they change, as are on-screen text and boxes.

### Fixed

- On the home screen the camera now stays with the car it follows at any window size, instead of
  stopping at the edge of the circuit in a window that isn't maximized.
- Laps and the end of the race now count at the chequered finish line. They counted at a point
  before it, so the race ended before your car got there.

## [1.1.0] - 2026-11-27

### Added

- Downloadable builds from GitHub Releases for Windows, plus experimental ones for Linux and Apple
  Silicon Macs.

### Changed

- Saves are now kept in your user data folder (Windows: `%APPDATA%\MicroToys`) instead of the
  folder the game is started from. Older saves found there, or next to the game, are copied over
  the first time; the originals are left alone.

- Cars bounce more on their springs, each design in its own way: the pickup and muscle car heave
  slowly, the hatchback hops about, the open-wheeler barely moves. Suspension, tyre, aero and body
  parts and the downforce, tyre pressure and ride height dials change the bounce too.
- The "Brake bias" tuning dial is now "Brake strength" (Weak to Strong): strong brakes slow the car
  harder (AI drivers brake later too) at a small cost in acceleration. Drift looseness now comes
  from the differential, tyre pressure, downforce and steering dials.
- A career cup now keeps the same three rivals for all its races (they are drawn once, before the
  first race), so every race of a cup is against the same tier. A garage visit during a race no
  longer swaps the rivals either.
- Quick play opens the same garage as a career: a carousel of every car (all free), each with its
  own free upgrades, tuning and paint; Back returns to the carousel to switch cars, also from the
  Tab garage during a race. The old "Choose your car" screen is gone. While you browse the
  carousel the cars spin on turntables and none drives on the track until you pick one.
- The car carousel has left and right arrow buttons, and buying a car or an upgrade asks for
  confirmation first.
- The garage has a Cars tab beside Upgrades, Tuning and Paint, to get to the car carousel
  and buy or switch cars.
- The garage tabs share one look: the same panels, cards and arrow buttons, with arrows and
  dots on both the car and part carousels. The tab buttons stay put while you browse cars.
- The shop before a career race, between the races of a cup too, has the same Cars tab as the
  garage, so you can buy or switch cars during a tournament.
- In a career, the garage has a Back button on every tab that returns to the career screen (it
  replaces Done).

### Added

- Dirt berms: most bends, and nearly every sharp corner, on every surface have a mound of earth,
  snow or grit heaped along the outside: the road banks up to it all the way across, and its peak and back lie under the barrier and past the track's edge, where the ground itself slopes away behind it. Puddles, ice and mud never lie on a berm. Berms carry on a little further on the way out of a corner. On dirt they stand much taller. A car sliding wide leans
  into it and is swung along the road with its speed kept, and a drift ridden along a berm earns
  extra nitro. A tidy line never touches it. Tunable under "Dirt berms", including their height,
  how much of the road they take up and how their ends fade (`cargo tune -- berms`) and in the
  map tuner (Road/Surfaces); `MICROTOYS_MAP` takes `dirt_berms=<n>`.

- Better roads: the map generator now also scores the rhythm of a lap (a straight leading into a
  heavy braking zone, no long runs of hairpins or plain corners, variety, not hugging the map edge),
  the road eases into bends where shapes join (smoothing near each hand-over), and the road often
  widens into a braking zone before a sharp bend. Tunable under `Map generator/Loop`
  (`gen_rule_flow`, `gen_flow_*`) and `Map generator/Road/Shape` (`gen_join_*`, `gen_brake_zone`).
- Less crowded maps: circuits no longer fill the whole map. The generator favours laps that leave one
  big patch of open land, avoids thin slivers of land squeezed between roads and laps that ring all
  four map edges, and the bare loop often starts inside the map border. Laps are shorter (30 cells
  instead of 36, `gen_lap_length`) to leave that room, lap lengths within two cells of the target
  now count as equal so these scores get a say, and 200 loops are tried per map instead of 100
  (`gen_rule_open`, `gen_open_*`, `gen_loop_inset`, `gen_lap_slack`, `gen_tries`).
- `cargo tune -- [seed] sheet [count]` saves a contact sheet of random roads to `sheet.png`
  (`MICROTOYS_SHEET=<file>` to change it) to judge generator changes at a glance.
- Map generator tuner: the sliders in each sub-tab are grouped under collapsible headings
  (e.g. Ramps: Rules / Placement / Ramp shape; Mounds: Lump chains / Clusters / Rally fields ...).
- Getting air off a ramp or crest now charges the nitro tank while the car is airborne
  (tunable: `air_nitro`).
- Quick play: Tab during a race opens the garage on the same map with the race paused; Tab again (or
  Start Race) resumes the race where it was. Parts and tuning are free in quick play.
- The pre-race shop/garage menu can be hidden (Tab or the corner button) to see the next track, which
  is already built there and reused by the race, undimmed behind it.

### Changed

- Map generator tuner: everything about the road sits in one Road tab with sub-tabs: Shape, Surfaces
  (sections and berms), Hazards (puddles, mud, stones, wetness), Tracks, Ramps, Rolling and Mounds.
  This replaces the Surfaces, Fluids, Jumps and Starting tracks tabs. The slider headings inside a
  sub-tab now start collapsed.
- Map generator tuner: road width (`gen_road_width`, 50–100% of full) and the sharpest inside
  barrier curve (`gen_inner_radius`, was a fixed 24 px) are sliders in the Road tab
  (`Map generator/Road/Shape`), together with join smoothing and braking zones. The road still narrows through sharp bends to keep that curve round.
- The road narrows through sharp bends so the barrier on the inside keeps a round curve (outer edge
  radius of at least 24 px) instead of closing to a point.
- Roads are 50% wider (half-width 64 → 96 px). The grid pieces grew from 160 to 240 px (road + barrier + a 16 px gap between neighbours) with them
  so neighbouring roads and barriers still never touch; cars keep their on-screen size.
- Every map now has about the same lap length whatever its theme: the generator keeps the loop
  closest to a target (`gen_lap_length`, 36 cells) instead of preferring longer loops, and racetracks
  no longer get extra length.
- Races start at 300% camera zoom (was 200%); the demo race behind the title screen and menu now
  follows its car at 200% instead of showing the whole map.

### Fixed

- Starting a quick race no longer overwrites the career save.
- Trees, rocks, bushes, grass and boulders no longer spawn on the road, kerb or barrier.
- Raised kerbs follow the road's own edge, so they lie on the road just inside the barrier
  where it narrows (they used to end up behind the barrier).
- Trees, pines and cacti no longer sit on or overlap the track barriers.
- Tyre walls no longer run over the thin set-back fence of a neighbouring stretch after a bend.
- Bridges no longer have a round, bend-shaped line painted across the road just off the deck.

## [1.0.0] - 2026-11-24

First versioned release.

- Career mode: calendar of events, four cups, 20 AI drivers who race, learn and shop between events
- Quick race, split screen and online play (up to 4 players over UDP)
- Procedural tracks on five themes with crossings, jumps, bridges, puddles, mud and scenery
- Garage and shop: six part slots, three tuning dials, paint and test drive
- Version shown on the title screen, main menu and window title; `microtoys --version`
- Save files record the game version and load only in builds of the same major version
