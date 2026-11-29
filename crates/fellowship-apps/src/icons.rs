//! Finds icons by name in the installed icon themes.
//!
//! Scans the themes once at start-up and keeps the best file per name: the
//! icon set chosen in Settings → Icons and what it inherits, then Breeze Dark
//! (the panel is dark), Breeze and hicolor, then /usr/share/pixmaps
//! (`fellowship_theme::icons::chain`). Scalable SVGs win; otherwise the size
//! nearest 48 px. Load again after a theme reload to follow a new choice.

use std::collections::HashMap;
use std::path::{Path, PathBuf};


/// Every icon file found, by name.
#[derive(Default)]
pub struct IconFiles {
    files: HashMap<String, PathBuf>,
}

impl IconFiles {
    /// The session's icons: the chosen set's chain (Settings → Icons).
    pub fn load() -> Self {
        Self::load_from(&fellowship_theme::icons::chain())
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

        let mut files = HashMap::new();
        for theme in chain {
            let mut found: HashMap<String, (u32, PathBuf)> = HashMap::new();
            for root in &roots {
                walk(&root.join(theme), &mut found);
            }
            for (name, (_, path)) in found {
                files.entry(name).or_insert(path);
            }
        }
        if let Ok(entries) = std::fs::read_dir("/usr/share/pixmaps") {
            for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
                if let Some(stem) = icon_stem(&path) {
                    files.entry(stem).or_insert(path);
                }
            }
        }
        tracing::info!(icons = files.len(), ms = started.elapsed().as_millis() as u64, "icon themes read");
        Self { files }
    }

    /// The file for an Icon= value: a name, or an absolute path.
    pub fn path(&self, name: &str) -> Option<PathBuf> {
        if name.starts_with('/') {
            let p = PathBuf::from(name);
            return p.exists().then_some(p);
        }
        self.files
            .get(name)
            .or_else(|| self.files.get(name.trim_end_matches(".png").trim_end_matches(".svg")))
            .cloned()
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

fn walk(dir: &Path, found: &mut HashMap<String, (u32, PathBuf)>) {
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
            match found.get(&stem) {
                Some((old, _)) if *old >= s => {}
                _ => {
                    found.insert(stem, (s, path));
                }
            }
        }
    }
}
