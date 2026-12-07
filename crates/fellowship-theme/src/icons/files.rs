//! Finds icons by name in the installed icon themes.
//!
//! Scans the themes once at start-up and keeps the best file per name: the
//! icon set chosen in Settings → Icons and what it inherits, then Breeze Dark
//! (the panel is dark), Breeze and hicolor, then /usr/share/pixmaps
//! ([`super::chain`]); moved here from fellowship-desktop's `fellowship-apps`
//! (2026-12-02) so Strider and Westlight can use it outside the desktop. Scalable SVGs win; otherwise the size
//! nearest 48 px. Load again after a theme reload to follow a new choice.
//!
//! Each file keeps its context, from the folder it is in (`apps`,
//! `mimetypes`, `places`…), because a theme may draw one name twice:
//! `x-office-document` is the office app's tile in `apps` and a document's
//! sheet in `mimetypes`. [`IconFiles::path`] prefers the application;
//! [`IconFiles::path_in`] asks for a context.

use std::collections::HashMap;
use std::path::{Path, PathBuf};


/// The kind of icon a theme folder holds (index.theme's `Context=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Context {
    Apps,
    Places,
    Devices,
    MimeTypes,
    Status,
    Categories,
    Actions,
    Emblems,
    Other,
}

impl Context {
    /// The order [`IconFiles::path`] takes them in when none is asked for:
    /// apps first, for the dock, the launcher and window cards.
    const PREFERENCE: [Context; 9] = [
        Context::Apps,
        Context::Places,
        Context::Devices,
        Context::MimeTypes,
        Context::Categories,
        Context::Status,
        Context::Actions,
        Context::Emblems,
        Context::Other,
    ];

    /// The context of a file, from the folders it is in: `48x48/apps/` in
    /// the Fellowship and hicolor layout, `apps/48/` in Breeze's.
    fn of(path: &Path) -> Context {
        for part in path.components().rev().skip(1) {
            match part.as_os_str().to_str().unwrap_or("") {
                "apps" | "applications" => return Context::Apps,
                "places" => return Context::Places,
                "devices" => return Context::Devices,
                "mimetypes" | "mimes" => return Context::MimeTypes,
                "status" | "panel" | "notifications" => return Context::Status,
                "categories" => return Context::Categories,
                "actions" => return Context::Actions,
                "emblems" => return Context::Emblems,
                _ => {}
            }
        }
        Context::Other
    }
}

/// One file for a name: the theme it came from (its place in the chain) and
/// its context.
#[derive(Debug, Clone)]
struct Entry {
    rank: usize,
    context: Context,
    path: PathBuf,
}

/// Every icon file found, by name.
#[derive(Default)]
pub struct IconFiles {
    files: HashMap<String, Vec<Entry>>,
}

impl IconFiles {
    /// The session's icons: the chosen set's chain (Settings → Icons).
    pub fn load() -> Self {
        Self::load_from(&super::chain())
    }

    /// Icons from the given theme folders, first found wins: Settings uses
    /// this to show a set before it is chosen.
    pub fn load_from(chain: &[String]) -> Self {
        let started = std::time::Instant::now();
        let mut roots = Vec::new();
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            roots.push(home.join(".local/share/icons"));
            roots.push(home.join(".icons"));
        }
        let data_dirs = std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        for dir in data_dirs.split(':').filter(|d| !d.is_empty()) {
            roots.push(Path::new(dir).join("icons"));
        }
        let found = Self::load_from_roots(chain, &roots, Path::new("/usr/share/pixmaps"));
        tracing::info!(icons = found.files.len(), ms = started.elapsed().as_millis() as u64, "icon themes read");
        found
    }

    /// The chain read from given icon folders, most personal first.
    fn load_from_roots(chain: &[String], roots: &[PathBuf], pixmaps: &Path) -> Self {
        let mut files: HashMap<String, Vec<Entry>> = HashMap::new();
        for (rank, theme) in chain.iter().enumerate() {
            let mut found: HashMap<(String, Context), (u32, PathBuf)> = HashMap::new();
            for root in roots {
                walk(&root.join(theme), &mut found);
            }
            for ((name, context), (_, path)) in found {
                let entries = files.entry(name).or_default();
                // The first theme in the chain with this name in this context wins.
                if !entries.iter().any(|e| e.context == context) {
                    entries.push(Entry { rank, context, path });
                }
            }
        }
        if let Ok(entries) = std::fs::read_dir(pixmaps) {
            for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
                if let Some(stem) = icon_stem(&path) {
                    let entries = files.entry(stem).or_default();
                    if entries.is_empty() {
                        entries.push(Entry { rank: chain.len(), context: Context::Other, path });
                    }
                }
            }
        }
        Self { files }
    }

    fn entries(&self, name: &str) -> Option<&Vec<Entry>> {
        self.files.get(name).or_else(|| self.files.get(name.trim_end_matches(".png").trim_end_matches(".svg")))
    }

    /// The file for an Icon= value: a name, or an absolute path. From the
    /// first theme in the chain that has the name, preferring its
    /// application icon.
    pub fn path(&self, name: &str) -> Option<PathBuf> {
        if name.starts_with('/') {
            let p = PathBuf::from(name);
            return p.exists().then_some(p);
        }
        let entries = self.entries(name)?;
        let rank = entries.iter().map(|e| e.rank).min()?;
        Context::PREFERENCE
            .iter()
            .find_map(|c| entries.iter().find(|e| e.rank == rank && e.context == *c))
            .map(|e| e.path.clone())
    }

    /// The file for a name in a context: a file type's icon from
    /// `mimetypes`, never the application of the same name. Falls back to
    /// [`path`](Self::path) where no theme has the name in that context.
    pub fn path_in(&self, name: &str, context: Context) -> Option<PathBuf> {
        if name.starts_with('/') {
            return self.path(name);
        }
        self.entries(name)
            .and_then(|entries| entries.iter().filter(|e| e.context == context).min_by_key(|e| e.rank))
            .map(|e| e.path.clone())
            .or_else(|| self.path(name))
    }

    /// Every icon name with a file in `context`, sorted: Settings offers the
    /// set's application icons to choose an app's icon from.
    pub fn names_in(&self, context: Context) -> Vec<String> {
        let mut names: Vec<String> = self
            .files
            .iter()
            .filter(|(_, entries)| entries.iter().any(|e| e.context == context))
            .map(|(name, _)| name.clone())
            .collect();
        names.sort();
        names
    }
}

/// Whether an icon file is a drawing (SVG) rather than a picture.
pub fn is_vector(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("svg")
}

fn icon_stem(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?;
    if !matches!(ext, "png" | "svg") {
        return None;
    }
    Some(path.file_stem()?.to_str()?.to_string())
}

/// How good a file is: scalable best, then the size nearest 48 px.
fn score(path: &Path) -> u32 {
    if path.extension().and_then(|e| e.to_str()) == Some("svg") {
        // Breeze keeps SVGs in size folders too; prefer the larger ones,
        // which are drawn for that size rather than as tiny symbols.
        let size = folder_size(path).unwrap_or(48);
        return 1000 + size.min(64);
    }
    let size = folder_size(path).unwrap_or(16);
    200u32.saturating_sub(size.abs_diff(48))
}

fn folder_size(path: &Path) -> Option<u32> {
    path.components().rev().skip(1).find_map(|c| {
        let s = c.as_os_str().to_str()?;
        if s.contains('@') {
            return None; // Skip @2x copies.
        }
        s.split('x').next()?.parse().ok()
    })
}

fn walk(dir: &Path, found: &mut HashMap<(String, Context), (u32, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            // Symbolic (monochrome) icons look wrong in colour lists.
            if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.contains('@') || n == "symbolic") {
                continue;
            }
            walk(&path, found);
        } else if let Some(stem) = icon_stem(&path) {
            if stem.ends_with("-symbolic") {
                continue;
            }
            let s = score(&path);
            let key = (stem, Context::of(&path));
            match found.get(&key) {
                Some((old, _)) if *old >= s => {}
                _ => {
                    found.insert(key, (s, path));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, rel: &str) -> PathBuf {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "<svg/>").unwrap();
        p
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fellowship-icons-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_name_in_two_contexts_gives_the_app_or_the_file_type_as_asked() {
        let root = scratch("contexts");
        let app = put(&root, "Fellowship/scalable/apps/x-office-document.svg");
        let doc = put(&root, "Fellowship/scalable/mimetypes/x-office-document.svg");
        let icons = IconFiles::load_from_roots(&["Fellowship".into()], std::slice::from_ref(&root), &root.join("none"));
        assert_eq!(icons.path("x-office-document"), Some(app));
        assert_eq!(icons.path_in("x-office-document", Context::MimeTypes), Some(doc));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_chosen_set_wins_and_the_fallback_fills_gaps_in_breeze_layout_too() {
        let root = scratch("chain");
        let ours = put(&root, "Fellowship/48x48/places/folder.svg");
        put(&root, "breeze-dark/places/48/folder.svg");
        let theirs = put(&root, "breeze-dark/apps/48/firefox.svg");
        let breeze_doc = put(&root, "breeze-dark/mimetypes/64/text-plain.svg");
        put(&root, "Fellowship/48x48/apps/text-plain.svg");
        let icons = IconFiles::load_from_roots(&["Fellowship".into(), "breeze-dark".into()], std::slice::from_ref(&root), &root.join("none"));
        assert_eq!(icons.path("folder"), Some(ours));
        assert_eq!(icons.path("firefox"), Some(theirs));
        // A file type comes from the first theme that has it as a file type,
        // even a later one, rather than an app icon of the same name.
        assert_eq!(icons.path_in("text-plain", Context::MimeTypes), Some(breeze_doc));
        assert_eq!(icons.path_in("nothing", Context::MimeTypes), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_absolute_path_is_kept_and_a_users_own_copy_wins() {
        let root = scratch("override");
        let home = root.join("home");
        let system = root.join("system");
        let mine = put(&home, "Fellowship/scalable/apps/org.example.App.svg");
        put(&system, "Fellowship/scalable/apps/org.example.App.svg");
        let icons = IconFiles::load_from_roots(&["Fellowship".into()], &[home, system], &root.join("none"));
        assert_eq!(icons.path("org.example.App"), Some(mine.clone()));
        assert_eq!(icons.path(mine.to_str().unwrap()), Some(mine));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_app_icons_of_a_chain_by_name() {
        let root = scratch("names");
        put(&root, "Fellowship/scalable/apps/firefox.svg");
        put(&root, "Fellowship/scalable/places/folder.svg");
        put(&root, "breeze-dark/apps/48/accessories-calculator.svg");
        put(&root, "breeze-dark/apps/48/firefox.svg");
        let icons = IconFiles::load_from_roots(&["Fellowship".into(), "breeze-dark".into()], std::slice::from_ref(&root), &root.join("none"));
        assert_eq!(icons.names_in(Context::Apps), ["accessories-calculator", "firefox"]);
        assert_eq!(icons.names_in(Context::Places), ["folder"]);
        let _ = std::fs::remove_dir_all(root);
    }
}
