//! Where the save files live: a per-user data folder, so the game works however it is launched (a
//! Mac app bundle or a Linux shortcut starts in a folder it cannot or should not write to).
//!
//! | System | Folder |
//! | --- | --- |
//! | Windows | `%APPDATA%\MicroToys` |
//! | macOS | `~/Library/Application Support/MicroToys` |
//! | Linux and others | `$XDG_DATA_HOME/microtoys`, else `~/.local/share/microtoys` |
//!
//! `MICROTOYS_DATA=<folder>` uses another folder (debug runs that must not touch real saves). Unit
//! tests always use a temporary folder.

use std::path::{Path, PathBuf};

/// The folder the saves are read from and written to. Falls back to the working directory when the
/// system does not say where the user's files belong.
pub fn data_dir() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("microtoys-test-{}", std::process::id()));
    }
    override_dir()
        .or_else(user_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// An environment variable as a path, if set and not empty.
fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The folder chosen with `MICROTOYS_DATA`.
fn override_dir() -> Option<PathBuf> {
    env_dir("MICROTOYS_DATA")
}

/// The system's per-user folder for this game.
fn user_dir() -> Option<PathBuf> {
    if cfg!(target_os = "windows") {
        env_dir("APPDATA").map(|d| d.join("MicroToys"))
    } else if cfg!(target_os = "macos") {
        env_dir("HOME").map(|d| d.join("Library/Application Support/MicroToys"))
    } else {
        // The XDG rules say to ignore a relative `XDG_DATA_HOME`.
        env_dir("XDG_DATA_HOME")
            .filter(|d| d.is_absolute())
            .or_else(|| env_dir("HOME").map(|d| d.join(".local/share")))
            .map(|d| d.join("microtoys"))
    }
}

/// The text of the file `name` in the data folder.
pub fn read(name: &str) -> Option<String> {
    std::fs::read_to_string(data_dir().join(name)).ok()
}

/// Writes the file `name` in the data folder, creating the folder if needed. The text goes to a
/// temporary file first and is then renamed over the old one, so a crash mid-write never leaves a
/// half-written file.
pub fn write(name: &str, text: &str) -> std::io::Result<()> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!("{name}.tmp"));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, dir.join(name))
}

/// Brings over saves from before they moved to the data folder: versions up to 1.0.0 kept them in
/// the folder the game was started from. Looks there first, then next to the executable. The files
/// are copied, so the originals stay. Does nothing with `MICROTOYS_DATA` set. Call once at
/// start-up, before the saves are first read.
pub fn adopt_old_saves(names: &[&str]) {
    if override_dir().is_some() {
        return;
    }
    let mut old = vec![PathBuf::from(".")];
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        old.push(dir);
    }
    if let Err(e) = adopt(names, &old, &data_dir()) {
        eprintln!("could not copy the old saves: {e}");
    }
}

/// Copies the files `names` into `to` from the first folder of `from` that has any of them. All
/// come from that one folder so they belong together. Does nothing once `to` has any of them.
fn adopt(names: &[&str], from: &[PathBuf], to: &Path) -> std::io::Result<()> {
    let has_any = |dir: &Path| names.iter().any(|n| dir.join(n).is_file());
    if has_any(to) {
        return Ok(());
    }
    let Some(old) = from.iter().find(|d| has_any(d)) else {
        return Ok(());
    };
    std::fs::create_dir_all(to)?;
    for name in names {
        if old.join(name).is_file() {
            std::fs::copy(old.join(name), to.join(name))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_saves_are_copied_once_from_one_folder() {
        let root = data_dir().join("adopt");
        let (empty, first, second, to) = (
            root.join("empty"),
            root.join("first"),
            root.join("second"),
            root.join("to"),
        );
        for d in [&empty, &first, &second] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(first.join("a.sav"), "first a").unwrap();
        std::fs::write(second.join("a.sav"), "second a").unwrap();
        std::fs::write(second.join("b.sav"), "second b").unwrap();
        let from = [empty, first.clone(), second];
        let names = ["a.sav", "b.sav"];

        adopt(&names, &from, &to).unwrap();
        assert_eq!(std::fs::read_to_string(to.join("a.sav")).unwrap(), "first a");
        assert!(!to.join("b.sav").exists(), "saves must not be mixed between folders");
        assert!(first.join("a.sav").exists(), "the originals stay");

        std::fs::write(to.join("a.sav"), "newer").unwrap();
        adopt(&names, &from, &to).unwrap();
        assert_eq!(std::fs::read_to_string(to.join("a.sav")).unwrap(), "newer");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
