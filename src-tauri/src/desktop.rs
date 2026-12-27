//! How Talcum sits in the desktop: its folders, and running other programs from an AppImage.

use std::path::Path;
use std::process::Command;

/// The app identifier before 0.9.0, which named its config and data folders.
#[cfg(target_os = "linux")]
const OLD_IDENTIFIER: &str = "dev.talcum.app";

/// Moves the settings, open tabs and folds kept under the old identifier to
/// `identifier`. Must run before the webview opens its data folder.
#[cfg(target_os = "linux")]
pub fn adopt_old_folders(identifier: &str) {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    for (var, fallback) in [
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_DATA_HOME", ".local/share"),
    ] {
        let base = std::env::var_os(var)
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| home.as_ref().map(|h| h.join(fallback)));
        if let Some(base) = base
            && let Err(e) = adopt_folder(&base, OLD_IDENTIFIER, identifier)
        {
            eprintln!("could not move {OLD_IDENTIFIER} in {}: {e}", base.display());
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub fn adopt_old_folders(_identifier: &str) {}

/// Renames `old` to `new` in `base`, unless there is nothing to move or `new` is in use.
#[cfg(target_os = "linux")]
fn adopt_folder(base: &Path, old: &str, new: &str) -> std::io::Result<()> {
    let (old, new) = (base.join(old), base.join(new));
    if !old.is_dir() || new.exists() {
        return Ok(());
    }
    std::fs::rename(old, new)
}

/// Undoes the AppImage's changes to the environment for a program of the
/// system, which would otherwise load the libraries bundled with Talcum.
pub fn outside_appimage(command: &mut Command) -> &mut Command {
    let Some(appdir) = std::env::var_os("APPDIR").filter(|d| Path::new(d).is_absolute()) else {
        return command;
    };
    for (name, value) in std::env::vars_os() {
        let (Some(value), Some(appdir)) = (value.to_str(), appdir.to_str()) else {
            continue;
        };
        match without_folder(value, Path::new(appdir)) {
            Some(rest) if rest.is_empty() => command.env_remove(name),
            Some(rest) => command.env(name, rest),
            None => continue,
        };
    }
    command
}

/// `value`, a list of paths separated by colons, without those in `folder`.
/// `None` if there are none.
fn without_folder(value: &str, folder: &Path) -> Option<String> {
    let inside = |p: &&str| Path::new(p).starts_with(folder);
    if !value.split(':').any(|p| inside(&p)) {
        return None;
    }
    let rest: Vec<&str> = value
        .split(':')
        // An empty entry would mean the current folder.
        .filter(|p| !p.is_empty() && !inside(p))
        .collect();
    Some(rest.join(":"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_appimage_paths_only() {
        let dir = Path::new("/tmp/.mount_Talc");
        let clean = |v| without_folder(v, dir);
        assert_eq!(
            clean("/tmp/.mount_Talc/usr/bin/:/usr/bin:/bin").as_deref(),
            Some("/usr/bin:/bin")
        );
        assert_eq!(clean("/tmp/.mount_Talc//usr/lib:").as_deref(), Some(""));
        assert_eq!(clean("/usr/bin:/bin"), None);
        assert_eq!(clean("/tmp/.mount_Talcum2/usr"), None);
        assert_eq!(clean("Adwaita:dark"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn adopts_old_folder_once() {
        let base = std::env::temp_dir().join(format!("talcum-desktop-{}", crate::new_id()));
        std::fs::create_dir_all(base.join("old")).unwrap();
        std::fs::write(base.join("old/ai.json"), "1").unwrap();
        adopt_folder(&base, "old", "new").unwrap();
        assert!(!base.join("old").exists());
        assert_eq!(std::fs::read(base.join("new/ai.json")).unwrap(), b"1");

        // Never replaces what is already there.
        std::fs::create_dir_all(base.join("old")).unwrap();
        std::fs::write(base.join("old/ai.json"), "2").unwrap();
        adopt_folder(&base, "old", "new").unwrap();
        assert!(base.join("old/ai.json").exists());
        assert_eq!(std::fs::read(base.join("new/ai.json")).unwrap(), b"1");
        std::fs::remove_dir_all(base).unwrap();
    }
}
