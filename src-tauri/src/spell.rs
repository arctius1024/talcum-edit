//! Spellcheck language and per-project dictionaries.
//!
//! WebKitGTK checks spelling through Enchant, whose personal word list is one
//! global file per language. To give each project its own dictionary, `init`
//! points `ENCHANT_CONFIG_DIR` at a Talcum-owned folder before the webview
//! starts. Activating a project writes that folder's word list from the
//! project's `.talcum/dictionary.txt` plus the user's global list, then makes
//! the webview request its dictionaries again (Enchant reads the word list on
//! each request; an open dictionary only ever picks up additions). Words added
//! with WebKit's "Learn Spelling" land in that list and are copied back into
//! the project by `sync`.

use crate::{CmdResult, META_DIR, err, write_atomic};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const DICTIONARY_FILE: &str = "dictionary.txt";

#[derive(Default)]
pub struct SpellState(Mutex<Spell>);

#[derive(Default)]
struct Spell {
    /// The folder `ENCHANT_CONFIG_DIR` points at; `None` where we don't redirect.
    dir: Option<PathBuf>,
    /// The user's real Enchant config folder, holding their global word lists.
    user_dir: Option<PathBuf>,
    active: Option<Active>,
}

struct Active {
    root: PathBuf,
    language: String,
    /// Words Talcum wrote to the redirected list; anything else there was learned in the webview.
    written: BTreeSet<String>,
}

/// Trims, drops blanks, comments and anything containing whitespace, dedupes,
/// and sorts case-insensitively.
fn normalize_words<'a>(words: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let set: BTreeSet<&str> = words
        .into_iter()
        .map(str::trim)
        .filter(|w| !w.is_empty() && !w.starts_with('#') && !w.contains(char::is_whitespace))
        .collect();
    let mut words: Vec<String> = set.into_iter().map(str::to_owned).collect();
    words.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    words
}

fn read_words(path: &Path) -> BTreeSet<String> {
    fs::read_to_string(path)
        .map(|text| normalize_words(text.lines()).into_iter().collect())
        .unwrap_or_default()
}

/// Reads a project's dictionary; a missing file is an empty dictionary.
fn load_dictionary(root: &Path) -> CmdResult<Vec<String>> {
    match fs::read_to_string(root.join(META_DIR).join(DICTIONARY_FILE)) {
        Ok(text) => Ok(normalize_words(text.lines())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(err(e)),
    }
}

fn save_dictionary(root: &Path, words: &[String]) -> CmdResult<Vec<String>> {
    let words = normalize_words(words.iter().map(String::as_str));
    let dir = root.join(META_DIR);
    fs::create_dir_all(&dir).map_err(err)?;
    let mut text = words.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    write_atomic(&dir.join(DICTIONARY_FILE), text.as_bytes())?;
    Ok(words)
}

/// Dictionary names such as `en_US`, `de_DE_frami` or `sr-Latn`. They become
/// file names, so nothing else is accepted.
fn valid_language(language: &str) -> bool {
    !language.is_empty()
        && language.len() <= 32
        && language
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The user's locale in the `language_COUNTRY` form dictionaries use
/// (e.g. `en_US.UTF-8` -> `en_US`), falling back to `en_US`.
fn system_language() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|var| std::env::var(var).ok())
        .find(|v| !v.is_empty() && v != "C" && v != "POSIX" && !v.starts_with("C."))
        .and_then(|v| v.split(['.', '@']).next().map(str::to_owned))
        .filter(|v| valid_language(v))
        .unwrap_or_else(|| "en_US".into())
}

impl Spell {
    /// Copies words learned in the webview since the last write into the
    /// active project's dictionary, returning them.
    fn sync(&mut self) -> CmdResult<Vec<String>> {
        let (Some(dir), Some(active)) = (&self.dir, &mut self.active) else {
            return Ok(Vec::new());
        };
        let learned: Vec<String> = read_words(&dir.join(format!("{}.dic", active.language)))
            .into_iter()
            .filter(|w| !active.written.contains(w))
            .collect();
        if !learned.is_empty() {
            let mut words = load_dictionary(&active.root)?;
            words.extend(learned.iter().cloned());
            save_dictionary(&active.root, &words)?;
            active.written.extend(learned.iter().cloned());
        }
        Ok(learned)
    }

    /// Makes `root` the active project, writing the redirected word list and
    /// exclusions for `language` from its dictionary and the user's global lists.
    fn activate(&mut self, root: &Path, language: &str) -> CmdResult<()> {
        let mut written: BTreeSet<String> = load_dictionary(root)?.into_iter().collect();
        if let Some(dir) = &self.dir {
            let mut exclusions = String::new();
            if let Some(user) = &self.user_dir {
                written.extend(read_words(&user.join(format!("{language}.dic"))));
                exclusions =
                    fs::read_to_string(user.join(format!("{language}.exc"))).unwrap_or_default();
            }
            let mut text = written.iter().cloned().collect::<Vec<_>>().join("\n");
            text.push('\n');
            write_atomic(&dir.join(format!("{language}.dic")), text.as_bytes())?;
            write_atomic(&dir.join(format!("{language}.exc")), exclusions.as_bytes())?;
        }
        self.active = Some(Active {
            root: root.to_path_buf(),
            language: language.to_owned(),
            written,
        });
        Ok(())
    }

    fn is_active(&self, root: &Path) -> bool {
        self.active.as_ref().is_some_and(|a| a.root == root)
    }
}

impl SpellState {
    fn lock(&self) -> std::sync::MutexGuard<'_, Spell> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Removes the redirected Enchant folder. Only Talcum's own temp folder is touched.
    pub fn cleanup(&self) {
        if let Some(run_dir) = self.lock().dir.as_ref().and_then(|d| d.parent()) {
            let _ = fs::remove_dir_all(run_dir);
        }
    }
}

/// Redirects Enchant's config folder to a per-process temp folder. Sets an
/// environment variable, so it must run before any threads are started.
#[cfg(target_os = "linux")]
pub fn init() -> SpellState {
    let non_empty = |var: &str| {
        std::env::var_os(var)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let user_dir = non_empty("ENCHANT_CONFIG_DIR")
        .or_else(|| non_empty("XDG_CONFIG_HOME").map(|d| d.join("enchant")))
        .or_else(|| non_empty("HOME").map(|h| h.join(".config/enchant")));
    let base = non_empty("XDG_RUNTIME_DIR").unwrap_or_else(std::env::temp_dir);
    let dir = base
        .join(format!("talcum-{}", std::process::id()))
        .join("enchant");
    if let Err(e) = fs::create_dir_all(&dir) {
        eprintln!("spellcheck: per-project dictionaries unavailable: {e}");
        return SpellState::default();
    }
    // Keep dictionaries the user installed under their Enchant config visible.
    if let Some(hunspell) = user_dir
        .as_ref()
        .map(|u| u.join("hunspell"))
        .filter(|h| h.is_dir())
    {
        let _ = std::os::unix::fs::symlink(hunspell, dir.join("hunspell"));
    }
    // SAFETY: called at the start of `run`, before Tauri or GTK start any threads.
    unsafe { std::env::set_var("ENCHANT_CONFIG_DIR", &dir) };
    SpellState(Mutex::new(Spell {
        dir: Some(dir),
        user_dir,
        active: None,
    }))
}

#[cfg(not(target_os = "linux"))]
pub fn init() -> SpellState {
    #[cfg(target_os = "macos")]
    check_while_typing();
    SpellState::default()
}

/// Enables spellchecking with `language`, making WebKitGTK request fresh
/// dictionaries (and so re-read the word list) even if the language is unchanged.
#[cfg(target_os = "linux")]
fn reload_webview(window: &tauri::WebviewWindow, language: &str) {
    use webkit2gtk::{WebContextExt, WebViewExt};
    let language = language.to_owned();
    let result = window.with_webview(move |webview| {
        if let Some(ctx) = webview.inner().context() {
            ctx.set_spell_checking_languages(&[]);
            ctx.set_spell_checking_languages(&[&language]);
            ctx.set_spell_checking_enabled(true);
        }
    });
    if let Err(e) = result {
        eprintln!("could not configure spellcheck: {e}");
    }
}

/// macOS checks spelling itself, but not until the user turns it on in each app.
#[cfg(target_os = "macos")]
fn check_while_typing() {
    use objc2_foundation::{NSDictionary, NSNumber, NSString, NSUserDefaults, ns_string};
    let on = NSNumber::new_bool(true);
    let defaults = NSDictionary::<NSString, objc2::runtime::AnyObject>::from_slices(
        &[ns_string!("WebContinuousSpellCheckingEnabled")],
        &[on.as_ref()],
    );
    // SAFETY: the value is of a type user defaults can hold. The user's own choice wins.
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };
}

#[cfg(not(target_os = "linux"))]
fn reload_webview(_window: &tauri::WebviewWindow, _language: &str) {}

/// WebKitGTK ships with spellchecking disabled and wry never enables it.
/// Uses the system language until a project activates its own.
pub fn enable_on_startup(app: &tauri::App) {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window("main") {
        reload_webview(&window, &system_language());
    }
}

/// Installed Hunspell dictionaries, from the folders Enchant's Hunspell
/// provider searches.
#[cfg(target_os = "linux")]
fn installed_languages() -> Vec<String> {
    let env_path = |var: &str| {
        std::env::var_os(var)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let data_home =
        env_path("XDG_DATA_HOME").or_else(|| env_path("HOME").map(|h| h.join(".local/share")));
    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut dirs: Vec<PathBuf> = env_path("ENCHANT_CONFIG_DIR")
        .map(|d| d.join("hunspell"))
        .into_iter()
        .collect();
    for base in data_home
        .into_iter()
        .chain(data_dirs.split(':').map(PathBuf::from))
    {
        for sub in ["hunspell", "myspell", "myspell/dicts"] {
            dirs.push(base.join(sub));
        }
    }
    let mut languages = BTreeSet::new();
    for entry in dirs
        .iter()
        .filter_map(|d| fs::read_dir(d).ok())
        .flatten()
        .flatten()
    {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "dic")
            && path.with_extension("aff").exists()
            && let Some(stem) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| valid_language(s))
        {
            languages.insert(stem.to_owned());
        }
    }
    languages.into_iter().collect()
}

#[cfg(not(target_os = "linux"))]
fn installed_languages() -> Vec<String> {
    Vec::new()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpellLanguages {
    /// What an empty `language` setting resolves to.
    system: String,
    available: Vec<String>,
    /// Whether projects can have their own language and dictionary.
    per_project: bool,
}

#[tauri::command]
pub fn spell_languages() -> SpellLanguages {
    SpellLanguages {
        system: system_language(),
        available: installed_languages(),
        per_project: cfg!(target_os = "linux"),
    }
}

/// Points spellchecking at `root`'s dictionary and `language` (empty for the
/// system language). Words learned in the previously active project are kept.
#[tauri::command]
pub fn activate_spellcheck(
    window: tauri::WebviewWindow,
    state: tauri::State<SpellState>,
    root: String,
    language: String,
) -> CmdResult<()> {
    let language = if language.is_empty() {
        system_language()
    } else {
        language
    };
    if !valid_language(&language) {
        return Err(format!("invalid language: {language:?}"));
    }
    let mut spell = state.lock();
    if let Err(e) = spell.sync() {
        eprintln!("spellcheck: could not save learned words: {e}");
    }
    spell.activate(Path::new(&root), &language)?;
    reload_webview(&window, &language);
    Ok(())
}

#[tauri::command]
pub fn read_dictionary(root: String) -> CmdResult<Vec<String>> {
    load_dictionary(Path::new(&root))
}

/// Replaces a project's dictionary (keeping any words just learned in the
/// webview) and returns it normalised. Applies immediately if the project is active.
#[tauri::command]
pub fn write_dictionary(
    window: tauri::WebviewWindow,
    state: tauri::State<SpellState>,
    root: String,
    mut words: Vec<String>,
) -> CmdResult<Vec<String>> {
    let root = Path::new(&root);
    let mut spell = state.lock();
    let active = spell.is_active(root);
    if active {
        words.extend(spell.sync()?);
    }
    let saved = save_dictionary(root, &words)?;
    if let Some(language) = spell
        .active
        .as_ref()
        .filter(|_| active)
        .map(|a| a.language.clone())
    {
        spell.activate(root, &language)?;
        reload_webview(&window, &language);
    }
    Ok(saved)
}

/// Copies words learned in the webview into the active project's dictionary.
/// Returns the updated dictionary, or `None` if nothing was learned.
#[tauri::command]
pub fn sync_learned_words(state: tauri::State<SpellState>) -> CmdResult<Option<Vec<String>>> {
    let mut spell = state.lock();
    if spell.sync()?.is_empty() {
        return Ok(None);
    }
    match &spell.active {
        Some(active) => load_dictionary(&active.root).map(Some),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("talcum-spell-test-{}", crate::new_id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn normalizes_word_lists() {
        let words = normalize_words([
            "  zeta",
            "Alpha",
            "",
            "# comment",
            "two words",
            "alpha",
            "Alpha",
        ]);
        assert_eq!(words, ["Alpha", "alpha", "zeta"]);
    }

    #[test]
    fn validates_language_names() {
        for ok in ["en_US", "de_DE_frami", "sr-Latn"] {
            assert!(valid_language(ok), "{ok}");
        }
        for bad in ["", "../x", "en/US", "en US", "en.US"] {
            assert!(!valid_language(bad), "{bad}");
        }
    }

    #[test]
    fn round_trips_dictionary() {
        let root = temp_dir();
        assert!(load_dictionary(&root).unwrap().is_empty());
        let saved = save_dictionary(
            &root,
            &["Zorblax".into(), " Quux ".into(), "Zorblax".into()],
        )
        .unwrap();
        assert_eq!(saved, ["Quux", "Zorblax"]);
        assert_eq!(load_dictionary(&root).unwrap(), saved);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn activates_project_words_and_syncs_learned_ones() {
        let base = temp_dir();
        let (dir, user, root) = (
            base.join("enchant"),
            base.join("user"),
            base.join("project"),
        );
        for d in [&dir, &user, &root] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(user.join("en_US.dic"), "Globalword\n").unwrap();
        fs::write(user.join("en_US.exc"), "teh\n").unwrap();
        save_dictionary(&root, &["Zorblax".into()]).unwrap();
        let mut spell = Spell {
            dir: Some(dir.clone()),
            user_dir: Some(user),
            active: None,
        };

        spell.activate(&root, "en_US").unwrap();
        let list = dir.join("en_US.dic");
        assert_eq!(
            read_words(&list),
            BTreeSet::from(["Globalword".into(), "Zorblax".into()])
        );
        assert_eq!(fs::read_to_string(dir.join("en_US.exc")).unwrap(), "teh\n");

        // Simulate WebKit's "Learn Spelling" appending to the redirected list.
        fs::write(&list, fs::read_to_string(&list).unwrap() + "Learned\n").unwrap();
        assert_eq!(spell.sync().unwrap(), ["Learned"]);
        assert_eq!(load_dictionary(&root).unwrap(), ["Learned", "Zorblax"]);
        assert!(spell.sync().unwrap().is_empty(), "already synced");
        // Global words are never copied into the project.
        assert!(
            !load_dictionary(&root)
                .unwrap()
                .contains(&"Globalword".to_string())
        );
        fs::remove_dir_all(base).unwrap();
    }
}
