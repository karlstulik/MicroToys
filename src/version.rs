//! Game version.
//!
//! The version number lives in one place, `version` in `Cargo.toml`, and follows semantic
//! versioning (`MAJOR.MINOR.PATCH`): major for changes that break saves or online play with older
//! builds, minor for new features, patch for fixes. Raise it with `cargo bump <major|minor|patch>`
//! (see `xtask/`), which also starts the matching section in `CHANGELOG.md`.
//!
//! `build.rs` adds the short git commit the build was made from, so screenshots and bug reports
//! can be traced back to the exact code.

/// The version from `Cargo.toml`, e.g. `1.0.0`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Short git commit of the build, with `-dirty` when there were uncommitted changes; empty when
/// git was not available at build time.
pub const COMMIT: &str = env!("MICROTOYS_COMMIT");

/// The version as shown to players: `v1.0.0`, plus the commit in non-release builds
/// (`v1.0.0 (655457a)`).
pub fn label() -> String {
    if cfg!(debug_assertions) && !COMMIT.is_empty() {
        format!("v{VERSION} ({COMMIT})")
    } else {
        format!("v{VERSION}")
    }
}

/// One line for `microtoys --version`: name, version and commit.
pub fn long() -> String {
    if COMMIT.is_empty() {
        format!("MicroToys {VERSION}")
    } else {
        format!("MicroToys {VERSION} ({COMMIT})")
    }
}

/// Major part of a `MAJOR.MINOR.PATCH` version.
fn major(v: &str) -> Option<u32> {
    v.split('.').next()?.trim().parse().ok()
}

/// First line of every save file (`career.sav`, `drivers.sav`): the version that wrote it.
pub fn save_header() -> String {
    format!("version={VERSION}\n")
}

/// Save text this build can read, or `None`.
///
/// Saves are tied to the major version: any save from the same major loads (older or newer minor
/// and patch versions alike, so within a major the save format may only gain keys, which older
/// builds ignore, never change or drop them). A save without a `version=` line or from another
/// major is refused and the game starts fresh. When a major release changes the format, add the
/// upgrade from the old major here instead of dropping those saves.
pub fn check_save(text: &str) -> Option<&str> {
    let saved = text.lines().find_map(|l| l.strip_prefix("version="))?;
    (major(saved)? == major(VERSION)?).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_load_within_the_same_major_only() {
        let m = major(VERSION).unwrap();
        let ok = format!("{}money=5\n", save_header());
        assert!(check_save(&ok).is_some());
        assert!(check_save(&format!("version={m}.99.7\nmoney=5\n")).is_some(), "newer minor");
        assert!(check_save(&format!("version={}.0.0\n", m + 1)).is_none(), "newer major");
        if m > 0 {
            assert!(check_save(&format!("version={}.9.9\n", m - 1)).is_none(), "older major");
        }
        assert!(check_save("money=5\n").is_none(), "no version line");
        assert!(check_save("version=banana\n").is_none());
    }

    #[test]
    fn version_is_semver() {
        let parts: Vec<&str> = VERSION.split('.').collect();
        assert_eq!(parts.len(), 3, "{VERSION} is not MAJOR.MINOR.PATCH");
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()), "{VERSION}");
    }

    #[test]
    fn labels_carry_the_version() {
        assert!(label().starts_with(&format!("v{VERSION}")));
        assert!(long().contains(VERSION));
    }
}
