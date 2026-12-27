//! How Talcum sits in the desktop: its folders, opening projects from outside,
//! and running other programs from an AppImage.

use crate::{CmdResult, MANIFEST_FILE};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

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

/// Uses the file dialogs of the desktop (KDE's or GNOME's) through its portal,
/// unless the user decided otherwise. Must run before threads start and GTK does.
pub fn use_native_dialogs() {
    #[cfg(target_os = "linux")]
    if std::env::var_os("GTK_USE_PORTAL").is_none() {
        // SAFETY: called at the start of `run`, before Tauri or GTK start any threads.
        unsafe { std::env::set_var("GTK_USE_PORTAL", "1") };
    }
}

/// Names the app's windows after `identifier`, by which desktops find the menu entry
/// with their icon and name. Must run before any window is created. (Tauri's
/// `enableGTKAppId` is meant for this, but left the Wayland app ID as it was.)
#[cfg(target_os = "linux")]
pub fn name_windows(identifier: &str) {
    gtk::glib::set_prgname(Some(identifier));
    // GTK derives the class from the name, with a capital letter; set it once that's done.
    // A failure is reported by Tauri, which initializes GTK again.
    if gtk::init().is_ok() {
        gtk::gdk::set_program_class(identifier);
    }
}

// ---- Opening projects from outside ---------------------------------------------

/// The project Talcum was asked to open from outside, until the frontend takes it.
#[derive(Default)]
pub struct Requested(pub Mutex<Option<String>>);

#[tauri::command]
pub fn take_requested_project(requested: tauri::State<Requested>) -> Option<String> {
    requested.0.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The project folder named by the first argument: the folder itself or its `talcum.json`.
pub fn project_argument() -> Option<String> {
    let arg = std::env::args_os().nth(1)?;
    // AppRun changes the working folder; the AppImage runtime keeps the original here.
    let dir = std::env::var_os("OWD")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())?;
    named_project(&dir, &arg)
}

fn named_project(dir: &Path, arg: &OsStr) -> Option<String> {
    let project = project_folder(dir, arg);
    if project.is_none() {
        eprintln!("{} is not a Talcum project", Path::new(arg).display());
    }
    project
}

/// Only existing projects: opening any other folder would create one in it.
fn project_folder(dir: &Path, arg: &OsStr) -> Option<String> {
    let path = dunce::canonicalize(dir.join(arg)).ok()?;
    let folder = if path.file_name() == Some(OsStr::new(MANIFEST_FILE)) {
        path.parent()?
    } else {
        &path
    };
    if !folder.join(MANIFEST_FILE).is_file() {
        return None;
    }
    folder.to_str().map(str::to_owned)
}

/// Only one Talcum runs at a time; starting it again brings its window to the front
/// and opens the project it was started with.
#[cfg(windows)]
pub fn single_instance() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    use tauri::{Emitter, Manager};
    tauri_plugin_single_instance::init(|app, args, dir| {
        let project = args
            .get(1)
            .and_then(|arg| named_project(Path::new(&dir), OsStr::new(arg)));
        if project.is_some() {
            let requested = app.state::<Requested>();
            *requested.0.lock().unwrap_or_else(|e| e.into_inner()) = project;
            let _ = app.emit("open-project", ());
        }
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    })
}

#[cfg(target_os = "linux")]
pub use instance::Instance;

/// Only one Talcum runs at a time; starting it again brings its window to the front.
#[cfg(target_os = "linux")]
mod instance {
    use super::Requested;
    use gtk::glib::translate::ToGlibPtr;
    use gtk::prelude::*;
    use std::sync::{Arc, OnceLock};
    use std::time::Duration;
    use tauri::{AppHandle, Emitter, Manager};
    use zbus::blocking::connection::Builder;

    const PATH: &str = "/io/github/arctius1024/Talcum";
    const INTERFACE: &str = "io.github.arctius1024.Talcum";

    /// Holds the name on the session bus that other instances look for.
    #[derive(Default)]
    pub struct Instance {
        app: Arc<OnceLock<AppHandle>>,
        _connection: Option<zbus::blocking::Connection>,
    }

    struct Service(Arc<OnceLock<AppHandle>>);

    #[zbus::interface(name = "io.github.arctius1024.Talcum")]
    impl Service {
        /// `project` may be empty; `token` is the launcher's permission to take the focus.
        fn open(&self, project: String, token: String) {
            let Some(app) = self.0.get() else { return };
            if !project.is_empty() {
                let requested = app.state::<Requested>();
                *requested.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(project);
                let _ = app.emit("open-project", ());
            }
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || raise(&handle, &token));
        }
    }

    impl Instance {
        /// Registers this as the running Talcum. `None` if there already is one, which
        /// then was asked to show itself and open `project`.
        pub fn claim(identifier: &str, project: Option<&str>) -> Option<Instance> {
            let name = format!("{identifier}.Instance");
            let app = Arc::new(OnceLock::new());
            let connection = Builder::session()
                .and_then(|b| b.name(name.as_str()))
                // By default, a second instance would take the name from the first.
                .map(|b| {
                    b.replace_existing_names(false)
                        .allow_name_replacements(false)
                })
                .and_then(|b| b.serve_at(PATH, Service(app.clone())))
                .and_then(|b| b.build());
            match connection {
                Ok(connection) => Some(Instance {
                    app,
                    _connection: Some(connection),
                }),
                Err(zbus::Error::NameTaken) => {
                    if let Err(e) = hand_over(&name, project.unwrap_or_default()) {
                        eprintln!("Talcum is already running, but does not respond: {e}");
                    }
                    None
                }
                // Without a session bus there is nobody to ask.
                Err(e) => {
                    eprintln!("could not look for a running Talcum: {e}");
                    Some(Instance::default())
                }
            }
        }

        /// From now on, requests are passed on to `app`.
        pub fn connect(&self, app: &AppHandle) {
            let _ = self.app.set(app.clone());
        }
    }

    fn hand_over(name: &str, project: &str) -> zbus::Result<()> {
        let token = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
            .iter()
            .find_map(|var| std::env::var(var).ok())
            .unwrap_or_default();
        Builder::session()?
            .method_timeout(Duration::from_secs(5))
            .build()?
            .call_method(Some(name), PATH, Some(INTERFACE), "Open", &(project, token))?;
        Ok(())
    }

    /// Brings the window to the front. Wayland only allows it with a token from the launcher.
    fn raise(app: &AppHandle, token: &str) {
        if let Some(display) = gtk::gdk::Display::default()
            && display.type_().name() == "GdkWaylandDisplay"
            && !token.is_empty()
        {
            // SAFETY: the display is a Wayland one, and the token is copied.
            unsafe {
                gdk_wayland_sys::gdk_wayland_display_set_startup_notification_id(
                    ToGlibPtr::<*mut gtk::gdk::ffi::GdkDisplay>::to_glib_none(&display).0 as *mut _,
                    ToGlibPtr::to_glib_none(token).0,
                );
            }
        }
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }
}

// ---- Menu entry for the AppImage -------------------------------------------------

/// Marks files written by `set_menu_entry`, the only ones it replaces or removes.
#[cfg(target_os = "linux")]
const ENTRY_MARK: &str = "X-Talcum-AppImage=true";

/// Whether the AppImage is in the applications menu; `None` if this isn't an AppImage.
#[tauri::command]
pub fn menu_entry(app: tauri::AppHandle) -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        let entry = entry_text(&appimage()?)?;
        let path = entry_path(&data_home()?, &app.config().identifier);
        Some(std::fs::read_to_string(path).is_ok_and(|text| text == entry))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        None
    }
}

/// Adds the AppImage to the applications menu (with its icon and the project file type),
/// or removes it again.
#[tauri::command]
pub async fn set_menu_entry(app: tauri::AppHandle, add: bool) -> CmdResult<()> {
    #[cfg(target_os = "linux")]
    {
        let appimage = appimage().ok_or("Talcum was not started from an AppImage.")?;
        let entry = entry_text(&appimage).ok_or("The AppImage's path can't be used in a menu.")?;
        let data = data_home().ok_or("Your home folder could not be found.")?;
        write_menu_entry(&data, &app.config().identifier, add.then_some(&entry))?;
        // Desktops notice new files, but look up file types in these caches.
        for (program, dir) in [
            ("update-desktop-database", "applications"),
            ("update-mime-database", "mime"),
        ] {
            let _ = system_program(Command::new(program).arg(data.join(dir))).output();
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app, add);
        Err("Only for AppImages.".into())
    }
}

#[cfg(target_os = "linux")]
fn appimage() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
}

#[cfg(target_os = "linux")]
fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

#[cfg(target_os = "linux")]
fn entry_path(data: &Path, identifier: &str) -> PathBuf {
    data.join("applications")
        .join(format!("{identifier}.desktop"))
}

/// The packages' menu entry, starting `appimage` instead.
#[cfg(target_os = "linux")]
fn entry_text(appimage: &Path) -> Option<String> {
    let path = appimage
        .to_str()
        .filter(|p| !p.contains(char::is_control))?;
    // Quoted for Exec, then escaped again as a string of the file.
    let mut quoted = String::new();
    for c in path.chars() {
        match c {
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                quoted.push_str(r"\\");
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            c => quoted.push(c),
        }
    }
    let entry = include_str!("../linux/io.github.arctius1024.talcum-edit.desktop").replace(
        "Exec=talcum %f",
        // Hides the entry when the AppImage is gone.
        &format!(
            "TryExec={}\nExec=\"{quoted}\" %f",
            path.replace('\\', r"\\")
        ),
    );
    Some(format!("{entry}{ENTRY_MARK}\n"))
}

/// Writes the menu entry and what belongs to it to `data`, or removes them without `entry`.
#[cfg(target_os = "linux")]
fn write_menu_entry(data: &Path, identifier: &str, entry: Option<&String>) -> CmdResult<()> {
    use crate::err;
    let path = entry_path(data, identifier);
    if let Ok(existing) = std::fs::read_to_string(&path)
        && !existing.lines().any(|l| l == ENTRY_MARK)
    {
        return Err(format!(
            "{} was not made by Talcum, so it was left alone.",
            path.display()
        ));
    }
    let icon = data.join(format!("icons/hicolor/scalable/apps/{identifier}.svg"));
    let mime = data.join(format!("mime/packages/{identifier}.xml"));
    let mime_text = include_str!("../linux/io.github.arctius1024.talcum-edit.mime.xml");
    if let Some(entry) = entry {
        for (path, text) in [
            (&icon, include_str!("../icons/icon.svg")),
            (&mime, mime_text),
            (&path, entry.as_str()),
        ] {
            std::fs::create_dir_all(path.parent().ok_or("bad path")?).map_err(err)?;
            crate::write_atomic(path, text.as_bytes())?;
        }
    } else if path.exists() {
        for path in [&path, &icon, &mime] {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(err(e)),
                _ => {}
            }
        }
    }
    Ok(())
}

// ---- Running other programs ------------------------------------------------------

/// Prepares running a program of the system. Undoes the AppImage's changes to the
/// environment, or it would load the libraries bundled with Talcum. On Windows, keeps
/// console programs such as Pandoc from opening a terminal window.
pub fn system_program(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
    }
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

    #[test]
    fn accepts_only_existing_projects() {
        let base = std::env::temp_dir().join(format!("talcum-desktop-{}", crate::new_id()));
        std::fs::create_dir_all(base.join("novel")).unwrap();
        std::fs::create_dir_all(base.join("other")).unwrap();
        std::fs::write(base.join("novel/talcum.json"), "{}").unwrap();
        let base = dunce::canonicalize(base).unwrap();
        let open = |arg: &str| project_folder(&base, OsStr::new(arg));
        let novel = base.join("novel").to_str().map(str::to_owned);
        assert_eq!(open("novel"), novel);
        assert_eq!(open("novel/talcum.json"), novel);
        assert_eq!(open(novel.as_deref().unwrap()), novel);
        assert_eq!(open("other"), None);
        assert_eq!(open("missing"), None);
        std::fs::remove_dir_all(base).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn writes_and_removes_menu_entry() {
        let base = std::env::temp_dir().join(format!("talcum-desktop-{}", crate::new_id()));
        let entry = entry_text(Path::new("/home/me/My $Apps/100%.AppImage")).unwrap();
        assert!(entry.contains("Exec=\"/home/me/My \\\\$Apps/100%%.AppImage\" %f\n"));
        assert!(entry.contains("TryExec=/home/me/My $Apps/100%.AppImage\n"));

        write_menu_entry(&base, "app", Some(&entry)).unwrap();
        let path = base.join("applications/app.desktop");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), entry);
        assert!(base.join("icons/hicolor/scalable/apps/app.svg").exists());
        write_menu_entry(&base, "app", None).unwrap();
        assert!(!path.exists());
        assert!(!base.join("mime/packages/app.xml").exists());

        // One from elsewhere is neither replaced nor removed.
        std::fs::write(&path, "[Desktop Entry]\n").unwrap();
        assert!(write_menu_entry(&base, "app", Some(&entry)).is_err());
        assert!(write_menu_entry(&base, "app", None).is_err());
        assert!(path.exists());
        std::fs::remove_dir_all(base).unwrap();
    }
}
