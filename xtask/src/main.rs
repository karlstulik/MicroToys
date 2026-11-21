//! Cheat sheet for the Cargo commands used in this repo.
//!
//! Invoked as `cargo cmds` (alias in `.cargo/config.toml`). Cargo's own `help`
//! is a built-in, so this cannot live under that name.

/// One `cargo tune -- <name>` entry. `name` is a `spec::FEATURES` label with
/// spaces written as `_`. `aliases` are the extra spellings accepted by
/// `bench::parse_feature`.
struct Tune {
    name: &'static str,
    aliases: &'static str,
}

/// Every feature the bench accepts, in `spec::FEATURES` order.
const TUNES: &[Tune] = &[
    Tune {
        name: "dirt_lump_chains",
        aliases: "lump, lumps, mound, mounds",
    },
    Tune {
        name: "rally_fields",
        aliases: "field, rally",
    },
    Tune {
        name: "puddles",
        aliases: "",
    },
    Tune {
        name: "mud_patches",
        aliases: "mud",
    },
    Tune {
        name: "rolling_stretches",
        aliases: "rolling",
    },
    Tune {
        name: "road_ramps",
        aliases: "crest, crests, road_ramp",
    },
    Tune {
        name: "stones",
        aliases: "",
    },
    Tune {
        name: "hills",
        aliases: "",
    },
    Tune {
        name: "dips",
        aliases: "",
    },
    Tune {
        name: "lakes",
        aliases: "",
    },
    Tune {
        name: "surface_sections",
        aliases: "section, surface",
    },
    Tune {
        name: "zigzag_climb",
        aliases: "",
    },
    Tune {
        name: "woods",
        aliases: "",
    },
    Tune {
        name: "lone_tree_chance_%",
        aliases: "",
    },
    Tune {
        name: "loose_rocks",
        aliases: "",
    },
    Tune {
        name: "peak_boulders",
        aliases: "",
    },
    Tune {
        name: "boulder_clumps",
        aliases: "",
    },
    Tune {
        name: "boulder_rings",
        aliases: "",
    },
    Tune {
        name: "single_boulders",
        aliases: "",
    },
    Tune {
        name: "grass_and_bush_patches",
        aliases: "",
    },
    Tune {
        name: "bridges",
        aliases: "bridge",
    },
    Tune {
        name: "jump_crossings",
        aliases: "jump, jump_crossing",
    },
    Tune {
        name: "flat_crossings",
        aliases: "flat, flat_crossing",
    },
    Tune {
        name: "tyre_track_laps",
        aliases: "tyre, tyres, tracks",
    },
];

fn help() -> String {
    let mut out = String::from(
        "\
MicroToys

  cargo run --release             play
  cargo dev                       fast iteration (Bevy linked as a DLL)
  cargo run -- <seed>             fixed map; also -- --seed <seed>
  cargo tune -- [feature]          feature bench; pick another in the features window (cargo tune -- 42 mud)
  cargo tune -- mapgen            map generator tuner: whole random map, sliders for the generator's rules and limits
  cargo build-release             compile the play build
  cargo build-dev                 compile the fast-iteration build
  cargo build-tune                compile the feature bench
  cargo test                      unit tests
  cargo clippy                    lints
  cargo cmds                      this list

",
    );
    let width = TUNES.iter().map(|t| t.name.len()).max().unwrap_or(0);
    for tune in TUNES {
        out.push_str("  cargo tune -- ");
        out.push_str(tune.name);
        if !tune.aliases.is_empty() {
            out.extend(std::iter::repeat(' ').take(width - tune.name.len() + 2));
            out.push_str(tune.aliases);
        }
        out.push('\n');
    }
    out.push_str(
        "
  MICROTOYS_SEED=<u64>            fixed map (the CLI seed wins)
  MICROTOYS_TUNE=key=value,...    override tuning.rs; MICROTOYS_TUNE_DUMP=1 lists changes
  MICROTOYS_MAP=theme=2,cross=jump,puddles=0,mud_patches=4
  MICROTOYS_SHOT=<file.png>       screenshot after MICROTOYS_FRAMES (default 60), then quit
  MICROTOYS_RES=<W>x<H>           window size (default 1024x896)
  MICROTOYS_THEME=<0..4>          meadow, racetrack, desert, snow, autumn
  MICROTOYS_CROSS=none|flat|jump|bridge
  MICROTOYS_LEVEL=<0..2>          same part level in every slot
  MICROTOYS_PARTS=a,b,..          one option per slot (engine, tyres, suspension, aero, body, nitro)
  MICROTOYS_START=<screen>        career, split, multiplayer, menu, controls, graphics, help, shop, race, results, cupresults
  MICROTOYS_BUY=<i>               MICROTOYS_DIRT=<0..1>  MICROTOYS_AUTO=1
",
    );
    out
}

fn main() {
    print!("{}", help());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Labels inside `pub const FEATURES` in `src/track/spec.rs`.
    fn spec_features() -> Vec<String> {
        let spec = include_str!("../../src/track/spec.rs");
        let start =
            spec.find("pub const FEATURES:").expect("FEATURES array") + "pub const FEATURES:".len();
        let rest = &spec[start..];
        let body = &rest[..rest.find("];").expect("end of FEATURES")];
        body.lines()
            .filter_map(|line| {
                let line = line.trim();
                let quoted = line
                    .strip_prefix('"')?
                    .strip_suffix("\",")
                    .or_else(|| line.strip_suffix('"'))?;
                Some(quoted.replace(' ', "_"))
            })
            .collect()
    }

    #[test]
    fn lists_every_tune_feature() {
        let text = help();
        let listed: Vec<&str> = TUNES.iter().map(|t| t.name).collect();
        assert_eq!(listed, spec_features(), "TUNES drifted from spec::FEATURES");
        for name in listed {
            assert!(
                text.contains(&format!("cargo tune -- {name}")),
                "help text missing {name}"
            );
        }
    }

    #[test]
    fn lists_compile_commands() {
        let text = help();
        for cmd in ["cargo build-release", "cargo build-dev", "cargo build-tune"] {
            assert!(text.contains(cmd), "help text missing {cmd}");
        }
    }
}
