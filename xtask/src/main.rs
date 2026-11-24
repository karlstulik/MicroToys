//! Cheat sheet for the Cargo commands used in this repo.
//!
//! Invoked as `cargo cmds` (alias in `.cargo/config.toml`). Cargo's own `help`
//! is a built-in, so this cannot live under that name. `cargo bump` (same package)
//! raises the game version; see `src/version.rs`.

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
    Tune {
        name: "bumpy_road",
        aliases: "bump, bumps",
    },
    Tune {
        name: "raised_kerbs",
        aliases: "kerb, kerbs",
    },
    Tune {
        name: "run_off_strips",
        aliases: "runoff, run_off",
    },
    Tune {
        name: "ice_patches",
        aliases: "ice, ice_patch",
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
  cargo bump <major|minor|patch>  raise the version in Cargo.toml and date CHANGELOG.md
  cargo run -- --version          print the game version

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

/// `x.y.z` raised by `how`: `major`, `minor`, `patch`, or an explicit `x.y.z`.
fn next_version(current: &str, how: &str) -> Result<String, String> {
    let parse = |v: &str| -> Option<[u32; 3]> {
        let p: Vec<u32> = v.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
        p.try_into().ok()
    };
    let [ma, mi, pa] = parse(current).ok_or(format!("Cargo.toml version {current} is not x.y.z"))?;
    Ok(match how {
        "major" => format!("{}.0.0", ma + 1),
        "minor" => format!("{ma}.{}.0", mi + 1),
        "patch" => format!("{ma}.{mi}.{}", pa + 1),
        v => {
            let new = parse(v).ok_or(format!("{v} is not major, minor, patch or x.y.z"))?;
            if new <= [ma, mi, pa] {
                return Err(format!("{v} is not newer than {current}"));
            }
            v.to_string()
        }
    })
}

/// `Cargo.toml` text with the package version replaced, and the old version.
fn set_cargo_version(toml: &str, how: &str) -> Result<(String, String, String), String> {
    let line = toml
        .lines()
        .find(|l| l.starts_with("version = \""))
        .ok_or("no version line in Cargo.toml")?;
    let old = line.trim_start_matches("version = \"").trim_end_matches('"').to_string();
    let new = next_version(&old, how)?;
    let text = toml.replacen(line, &format!("version = \"{new}\""), 1);
    Ok((text, old, new))
}

/// `CHANGELOG.md` text with the `[Unreleased]` notes moved under a new `[new] - date` heading
/// (a fresh empty `[Unreleased]` stays on top).
fn release_changelog(log: &str, new: &str, date: &str) -> Result<String, String> {
    const UNRELEASED: &str = "## [Unreleased]";
    if !log.contains(UNRELEASED) {
        return Err("CHANGELOG.md has no `## [Unreleased]` heading".into());
    }
    Ok(log.replacen(UNRELEASED, &format!("{UNRELEASED}\n\n## [{new}] - {date}"), 1))
}

/// Today's date (UTC) as YYYY-MM-DD, without a date crate.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02}")
}

/// `cargo bump <major|minor|patch|x.y.z>`: raises the game version in `Cargo.toml` and dates the
/// `[Unreleased]` notes in `CHANGELOG.md`.
fn bump(how: &str) -> Result<(), String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let (toml_path, log_path) = (root.join("Cargo.toml"), root.join("CHANGELOG.md"));
    let read = |p: &std::path::Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    let (toml, old, new) = set_cargo_version(&read(&toml_path)?, how)?;
    let log = release_changelog(&read(&log_path)?, &new, &today())?;
    std::fs::write(&toml_path, toml).map_err(|e| e.to_string())?;
    std::fs::write(&log_path, log).map_err(|e| e.to_string())?;
    println!("MicroToys {old} -> {new}");
    println!("Next: check CHANGELOG.md, build (updates Cargo.lock), commit, then `git tag v{new}`.");
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("bump") => {
            let Some(how) = args.get(1) else {
                eprintln!("Usage: cargo bump <major|minor|patch|x.y.z>");
                std::process::exit(2);
            };
            if let Err(e) = bump(how) {
                eprintln!("cargo bump: {e}");
                std::process::exit(1);
            }
        }
        _ => print!("{}", help()),
    }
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
    fn bumps_versions() {
        assert_eq!(next_version("1.2.3", "patch").unwrap(), "1.2.4");
        assert_eq!(next_version("1.2.3", "minor").unwrap(), "1.3.0");
        assert_eq!(next_version("1.2.3", "major").unwrap(), "2.0.0");
        assert_eq!(next_version("1.2.3", "1.10.0").unwrap(), "1.10.0");
        assert!(next_version("1.2.3", "1.2.3").is_err());
        assert!(next_version("1.2.3", "banana").is_err());
        let (toml, old, new) =
            set_cargo_version("[package]\nname = \"m\"\nversion = \"1.0.0\"\n", "minor").unwrap();
        assert_eq!((old.as_str(), new.as_str()), ("1.0.0", "1.1.0"));
        assert!(toml.contains("version = \"1.1.0\""));
        let log = release_changelog("# C\n\n## [Unreleased]\n\n- x\n", "1.1.0", "2026-01-02").unwrap();
        assert_eq!(log, "# C\n\n## [Unreleased]\n\n## [1.1.0] - 2026-01-02\n\n- x\n");
        assert_eq!(today().len(), 10);
    }

    #[test]
    fn lists_compile_commands() {
        let text = help();
        for cmd in ["cargo build-release", "cargo build-dev", "cargo build-tune"] {
            assert!(text.contains(cmd), "help text missing {cmd}");
        }
    }
}
