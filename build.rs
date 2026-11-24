//! Embeds the game icon (and, through `winresource`, the `Cargo.toml` version) into the Windows
//! executable, and passes the short git commit to the game as `MICROTOYS_COMMIT` (see
//! `src/version.rs`).

use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=icon/icon.ico");
    commit();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icon/icon.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed icon: {e}");
        }
    }
}

/// Sets `MICROTOYS_COMMIT` to the short commit hash (`-dirty` with uncommitted changes), or to an
/// empty string when git or the repository is missing (e.g. building from a source archive).
fn commit() {
    // Rebuild when HEAD moves or the working tree changes. Only existing paths are watched: Cargo
    // treats a missing one as always changed.
    for p in [".git/HEAD", ".git/index", ".git/packed-refs"] {
        if Path::new(p).exists() {
            println!("cargo:rerun-if-changed={p}");
        }
    }
    if let Ok(head) = std::fs::read_to_string(".git/HEAD") {
        if let Some(r) = head.trim().strip_prefix("ref: ") {
            let p = format!(".git/{r}");
            if Path::new(&p).exists() {
                println!("cargo:rerun-if-changed={p}");
            }
        }
    }
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let mut hash = git(&["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    if !hash.is_empty() && git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty()) {
        hash.push_str("-dirty");
    }
    println!("cargo:rustc-env=MICROTOYS_COMMIT={hash}");
}
