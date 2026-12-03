//! User-owned theme discovery, validation, serialization, and atomic storage.
//!
//! Shipped themes live in `/usr/share/fellowship/themes` (or `FELLOWSHIP_THEMES_DIR`)
//! and are always read-only; their identifiers are reserved and cannot be shadowed.
//! User-owned themes live in `$XDG_DATA_HOME/fellowship/themes` (or
//! `FELLOWSHIP_USER_THEMES_DIR`), canonically as `<id>/theme.toml` with copied
//! wallpaper assets under `<id>/wallpapers/`. Manually dropped flat `<id>.toml`
//! files in the user folder are discovered too.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{
    Error, FORMAT_VERSION, Mode, ModePalette, Theme, ThemeOrigin, config_home, data_home,
    themes_dir, wallpaper,
};

/// A problem found while discovering themes in a directory. Reported per file
/// so one broken theme never hides the rest of the collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeProblem {
    pub path: PathBuf,
    pub origin: ThemeOrigin,
    pub message: String,
}

/// Every usable theme across shipped and user folders, plus any per-file errors.
#[derive(Debug, Clone)]
pub struct Collection {
    pub themes: Vec<Theme>,
    pub problems: Vec<ThemeProblem>,
}

/// Result of deleting a user-owned theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteOutcome {
    pub id: String,
    pub was_active: bool,
    pub fell_back_to_fellowship: bool,
}

/// Lightweight file metadata snapshot used to detect when an asset at the same
/// path has been replaced (e.g. reapplying an edited theme whose wallpaper kept
/// its filename).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStamp {
    pub len: u64,
    pub modified_nanos: Option<u128>,
    pub inode: Option<u64>,
}

/// Read the size, modification time, and inode of `path`, if it exists as a file.
pub fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos());
    #[cfg(unix)]
    let inode = {
        use std::os::unix::fs::MetadataExt;
        Some(meta.ino())
    };
    #[cfg(not(unix))]
    let inode = None;
    Some(FileStamp { len: meta.len(), modified_nanos, inode })
}

/// Validate a theme identifier: 1..=64 lowercase ASCII letters, digits, and
/// hyphens, never starting or ending with `-`.
pub fn validate_id(id: &str) -> Result<(), Error> {
    crate::greeter::validate_theme_id_syntax(id).map_err(Error)
}

/// Turn a human-readable display name into a valid theme identifier slug.
/// Falls back to `"custom-theme"` when no ASCII letters or digits are present.
pub fn slugify_id(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !out.is_empty() && !last_dash {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= crate::greeter::MAX_THEME_ID_LEN {
            break;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "custom-theme".to_string()
    } else {
        out
    }
}

/// Validate that a wallpaper entry is a single relative filename (no path
/// separators, no `.` or `..`, no NUL).
pub(crate) fn validate_wallpaper_name(name: &str) -> Result<(), Error> {
    if name.is_empty() {
        return Err(Error("wallpaper filename is empty".into()));
    }
    if name.contains('\0') || name.contains('/') || name.contains('\\') {
        return Err(Error(format!("wallpaper {name:?} must be a filename, not a path")));
    }
    let mut comps = Path::new(name).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(Error(format!("wallpaper {name:?} must be a plain filename"))),
    }
}

/// Where user-owned themes live: `FELLOWSHIP_USER_THEMES_DIR`, else
/// `$XDG_DATA_HOME/fellowship/themes` (or `~/.local/share/fellowship/themes`).
pub fn user_themes_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("FELLOWSHIP_USER_THEMES_DIR") {
        let p = PathBuf::from(dir);
        if !p.as_os_str().is_empty() {
            return Some(p);
        }
    }
    data_home().map(|d| d.join("fellowship/themes"))
}

/// Identifiers reserved by shipped themes. `"fellowship"` is always reserved,
/// alongside every shipped theme present in `shipped_dir`.
pub fn reserved_shipped_ids(shipped_dir: &Path) -> BTreeSet<String> {
    let mut reserved = BTreeSet::new();
    reserved.insert("fellowship".to_string());
    let Ok(entries) = fs::read_dir(shipped_dir) else {
        return reserved;
    };
    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        if !is_toml_file(&path) {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            && validate_id(stem).is_ok()
        {
            reserved.insert(stem.to_string());
        }
        if let Ok(theme) = Theme::load_with_origin(&path, ThemeOrigin::Shipped) {
            reserved.insert(theme.id);
        }
    }
    reserved
}

fn is_toml_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    !name.starts_with('.') && path.extension().and_then(|e| e.to_str()) == Some("toml")
}

/// Candidate theme files inside `user_dir`, sorted deterministically:
/// `<user_dir>/<id>/theme.toml` (canonical) and flat `<user_dir>/<id>.toml`.
fn user_theme_candidates(user_dir: &Path) -> Result<Vec<PathBuf>, std::io::Error> {
    let mut entries: Vec<PathBuf> = fs::read_dir(user_dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();

    let mut dirs = Vec::new();
    let mut flats = Vec::new();
    for path in entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            let candidate = path.join("theme.toml");
            if candidate.is_file() {
                dirs.push(candidate);
            }
        } else if is_toml_file(&path) {
            flats.push(path);
        }
    }
    // Canonical per-theme directories take precedence over flat files on tie.
    dirs.extend(flats);
    Ok(dirs)
}

/// Discover shipped and user-owned themes, skipping broken files individually
/// and recording their errors in [`Collection::problems`].
///
/// Guarantees that:
/// - Shipped IDs are reserved and cannot be shadowed by user themes.
/// - The built-in Fellowship theme is included if the shipped folder cannot
///   supply one.
/// - Ordering is stable: Fellowship first, then other shipped themes by
///   `(order, id)`, then user themes by `(order, lowercase name, id)`.
pub fn discover(shipped_dir: &Path, user_dir: Option<&Path>) -> Collection {
    let mut themes = Vec::new();
    let mut problems = Vec::new();
    let mut reserved = BTreeSet::new();
    reserved.insert("fellowship".to_string());
    let mut seen_shipped = BTreeSet::new();

    match fs::read_dir(shipped_dir) {
        Ok(entries) => {
            let mut files: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| is_toml_file(p))
                .collect();
            files.sort();

            for path in files {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                    && validate_id(stem).is_ok()
                {
                    reserved.insert(stem.to_string());
                }
                match Theme::load_with_origin(&path, ThemeOrigin::Shipped) {
                    Ok(theme) => {
                        reserved.insert(theme.id.clone());
                        if seen_shipped.insert(theme.id.clone()) {
                            themes.push(theme);
                        } else {
                            problems.push(ThemeProblem {
                                path,
                                origin: ThemeOrigin::Shipped,
                                message: format!("duplicate shipped theme id {:?}", theme.id),
                            });
                        }
                    }
                    Err(err) => {
                        problems.push(ThemeProblem {
                            path,
                            origin: ThemeOrigin::Shipped,
                            message: err.0,
                        });
                    }
                }
            }
        }
        Err(err) => {
            problems.push(ThemeProblem {
                path: shipped_dir.to_path_buf(),
                origin: ThemeOrigin::Shipped,
                message: format!("{}: {err}", shipped_dir.display()),
            });
        }
    }

    if !seen_shipped.contains("fellowship") {
        themes.push(Theme::builtin());
    }

    if let Some(user_dir) = user_dir {
        match user_theme_candidates(user_dir) {
            Ok(candidates) => {
                let mut seen_user = BTreeSet::new();
                for path in candidates {
                    match Theme::load_with_origin(&path, ThemeOrigin::User) {
                        Ok(theme) => {
                            if reserved.contains(&theme.id) {
                                problems.push(ThemeProblem {
                                    path,
                                    origin: ThemeOrigin::User,
                                    message: format!(
                                        "theme id {:?} is reserved for a shipped theme",
                                        theme.id
                                    ),
                                });
                                continue;
                            }
                            if !seen_user.insert(theme.id.clone()) {
                                problems.push(ThemeProblem {
                                    path,
                                    origin: ThemeOrigin::User,
                                    message: format!("duplicate user theme id {:?}", theme.id),
                                });
                                continue;
                            }
                            themes.push(theme);
                        }
                        Err(err) => {
                            problems.push(ThemeProblem {
                                path,
                                origin: ThemeOrigin::User,
                                message: err.0,
                            });
                        }
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                problems.push(ThemeProblem {
                    path: user_dir.to_path_buf(),
                    origin: ThemeOrigin::User,
                    message: format!("{}: {err}", user_dir.display()),
                });
            }
        }
    }

    themes.sort_by(|a, b| {
        let key = |t: &Theme| {
            (
                t.origin != ThemeOrigin::Shipped,
                t.id != "fellowship",
                t.order,
                t.name.to_ascii_lowercase(),
                t.id.clone(),
            )
        };
        key(a).cmp(&key(b))
    });

    Collection { themes, problems }
}

/// Discover shipped and user themes from the default directories.
pub fn discover_default() -> Collection {
    let shipped = themes_dir();
    let user = user_themes_dir();
    discover(&shipped, user.as_deref())
}

/// Find a single theme by `id` across shipped and user directories. Shipped
/// themes always win for reserved IDs.
pub fn find_by_id(id: &str, shipped_dir: &Path, user_dir: Option<&Path>) -> Result<Theme, Error> {
    validate_id(id)?;

    // Shipped themes are checked first and their IDs are reserved.
    let shipped_path = shipped_dir.join(format!("{id}.toml"));
    if shipped_path.is_file() {
        return Theme::load_with_origin(&shipped_path, ThemeOrigin::Shipped);
    }
    let reserved = reserved_shipped_ids(shipped_dir);
    if reserved.contains(id) {
        if id == "fellowship" {
            return Err(Error(format!(
                "shipped theme {:?} is missing from {}",
                id,
                shipped_dir.display()
            )));
        }
        // Check if another shipped file declared `id = "..."`.
        if let Ok(entries) = fs::read_dir(shipped_dir) {
            for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
                if is_toml_file(&path)
                    && let Ok(theme) = Theme::load_with_origin(&path, ThemeOrigin::Shipped)
                    && theme.id == id
                {
                    return Ok(theme);
                }
            }
        }
        return Err(Error(format!(
            "theme id {id:?} is reserved for a shipped theme"
        )));
    }

    let Some(user_dir) = user_dir else {
        return Err(Error(format!("theme {id:?} not found")));
    };

    // Fast path: canonical `<user_dir>/<id>/theme.toml`, then flat `<user_dir>/<id>.toml`.
    let canonical = user_dir.join(id).join("theme.toml");
    if canonical.is_file() {
        let theme = Theme::load_with_origin(&canonical, ThemeOrigin::User)?;
        if theme.id == id {
            return Ok(theme);
        }
    }
    let flat = user_dir.join(format!("{id}.toml"));
    if flat.is_file() {
        let theme = Theme::load_with_origin(&flat, ThemeOrigin::User)?;
        if theme.id == id {
            return Ok(theme);
        }
    }

    // Fallback scan for manually named user `.toml` files whose `id = "..."` matches.
    if let Ok(candidates) = user_theme_candidates(user_dir) {
        for path in candidates {
            if let Ok(theme) = Theme::load_with_origin(&path, ThemeOrigin::User)
                && theme.id == id
            {
                return Ok(theme);
            }
        }
    }

    Err(Error(format!("theme {id:?} not found")))
}

/// Write `bytes` to `path` atomically via a temporary file in the same
/// directory, `sync_all`, and `rename`.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other(format!("{} has no parent directory", path.display())))?;
    fs::create_dir_all(parent)?;

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = parent.join(format!(".{name}.tmp.{}.{seq}", std::process::id()));

    let res = (|| -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

/// Copy a wallpaper image into `<theme_dir>/wallpapers/` and return the
/// filename to store in the theme's `ModePalette.wallpaper`.
///
/// - Rejects files that aren't PNG, JPEG, or WebP.
/// - If `source` is already inside `<theme_dir>/wallpapers/`, keeps it in place.
/// - Preserves any filename listed in `preserve_names` (e.g. the other mode's
///   wallpaper) by choosing a numbered sibling name when contents differ.
pub fn copy_wallpaper_asset(
    source: &Path,
    theme_dir: &Path,
    preserve_names: &[&str],
) -> Result<String, Error> {
    if !wallpaper::is_picture(source) {
        return Err(Error(format!(
            "{} isn't a supported wallpaper image (PNG, JPEG, or WebP)",
            source.display()
        )));
    }
    let walls_dir = theme_dir.join("wallpapers");
    fs::create_dir_all(&walls_dir)
        .map_err(|e| Error(format!("creating {}: {e}", walls_dir.display())))?;

    if let (Ok(src_canon), Ok(walls_canon)) = (fs::canonicalize(source), fs::canonicalize(&walls_dir))
        && src_canon.parent() == Some(walls_canon.as_path())
        && let Some(name) = src_canon.file_name().and_then(|n| n.to_str())
        && validate_wallpaper_name(name).is_ok()
    {
        return Ok(name.to_string());
    }

    let raw_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| Error(format!("{} has no valid filename", source.display())))?;
    let base_name = sanitize_asset_filename(raw_name);
    let src_bytes = fs::read(source)
        .map_err(|e| Error(format!("reading {}: {e}", source.display())))?;

    let stem = Path::new(&base_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("wallpaper");
    let ext = Path::new(&base_name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("png");

    let mut candidate_name = base_name.clone();
    let mut n = 2u32;
    loop {
        let target = walls_dir.join(&candidate_name);
        if target.exists() {
            if fs::read(&target).ok().as_deref() == Some(src_bytes.as_slice()) {
                return Ok(candidate_name);
            }
            if preserve_names.contains(&candidate_name.as_str()) {
                candidate_name = format!("{stem}-{n}.{ext}");
                n += 1;
                continue;
            }
        }
        atomic_write(&target, &src_bytes)
            .map_err(|e| Error(format!("saving wallpaper {}: {e}", target.display())))?;
        return Ok(candidate_name);
    }
}

fn sanitize_asset_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let cleaned = cleaned.trim_start_matches('.');
    if cleaned.is_empty() || validate_wallpaper_name(cleaned).is_err() {
        "wallpaper.png".to_string()
    } else {
        cleaned.to_string()
    }
}

/// Remove wallpaper files inside `<theme_dir>/wallpapers/` that are no longer
/// referenced by either mode of `theme`.
pub fn prune_unused_wallpapers(theme: &Theme) -> std::io::Result<()> {
    let walls_dir = theme.dir().join("wallpapers");
    if !walls_dir.is_dir() {
        return Ok(());
    }
    let keep: BTreeSet<&str> = [
        theme.dark().wallpaper.as_deref(),
        theme.light().wallpaper.as_deref(),
        theme.login_wallpaper_name(),
    ]
    .into_iter()
    .flatten()
    .collect();

    for entry in fs::read_dir(&walls_dir)? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if !keep.contains(name) {
            let _ = fs::remove_file(&path);
        }
    }
    Ok(())
}

/// Save a user-owned theme atomically to `<user_dir>/<id>/theme.toml`.
///
/// - Refuses reserved shipped IDs so shipped themes stay protected.
/// - Validates metadata, colours, pins, and wallpaper filenames before writing.
/// - Does **not** modify the active theme choice or bump the applied revision,
///   so saving edits to the active theme leaves the running desktop untouched
///   until Apply.
/// - If a legacy flat `<user_dir>/<id>.toml` exists, migrates its referenced
///   wallpapers into `<user_dir>/<id>/wallpapers/` and removes the flat file
///   after the canonical file is safely in place.
pub fn save_user_theme(
    theme: &Theme,
    user_dir: &Path,
    shipped_dir: &Path,
) -> Result<Theme, Error> {
    validate_id(&theme.id)?;
    let reserved = reserved_shipped_ids(shipped_dir);
    if reserved.contains(&theme.id) {
        return Err(Error(format!(
            "theme id {:?} is reserved for a shipped theme; save an edited copy under a new id",
            theme.id
        )));
    }
    let trimmed_name = theme.name.trim();
    if trimmed_name.is_empty() {
        return Err(Error("theme name cannot be empty".into()));
    }
    if theme.format_version == 0 || theme.format_version > FORMAT_VERSION {
        return Err(Error(format!(
            "unsupported format_version {} (supported: 1..={FORMAT_VERSION})",
            theme.format_version
        )));
    }

    let mut normalized = theme.clone();
    normalized.name = trimmed_name.to_string();
    normalized.author = normalized
        .author
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    normalized.origin = ThemeOrigin::User;
    normalized.validate()?;

    let target_dir = user_dir.join(&normalized.id);
    let target_file = target_dir.join("theme.toml");

    // If migrating from a flat `<user_dir>/<id>.toml` or saving from another
    // theme folder, ensure referenced wallpapers exist in `<target_dir>/wallpapers/`.
    if normalized.dir() != target_dir {
        copy_referenced_wallpapers(&mut normalized, &target_dir)?;
    }

    let toml_text = normalized.to_toml()?;
    atomic_write(&target_file, toml_text.as_bytes())
        .map_err(|e| Error(format!("saving {}: {e}", target_file.display())))?;

    // Remove legacy flat file if we just upgraded it into `<id>/theme.toml`.
    let legacy_flat = user_dir.join(format!("{}.toml", normalized.id));
    if legacy_flat.is_file() {
        let _ = fs::remove_file(&legacy_flat);
    }

    let saved = Theme::load_with_origin(&target_file, ThemeOrigin::User)?;
    let _ = prune_unused_wallpapers(&saved);
    Ok(saved)
}

/// Save a user-owned theme into the default user themes directory.
pub fn save_user(theme: &Theme) -> Result<Theme, Error> {
    let user_dir = user_themes_dir()
        .ok_or_else(|| Error("no home or XDG data directory for user themes".into()))?;
    save_user_theme(theme, &user_dir, &themes_dir())
}

fn copy_referenced_wallpapers(theme: &mut Theme, target_dir: &Path) -> Result<(), Error> {
    let dark_src = theme.wallpaper(Mode::Dark);
    let light_src = theme.wallpaper(Mode::Light);
    let login_src = theme.login_wallpaper();

    let mut dark_name = None;
    if let Some(src) = dark_src
        && src.is_file()
    {
        let copied = copy_wallpaper_asset(&src, target_dir, &[])?;
        theme.set_mode_wallpaper(Mode::Dark, Some(copied.clone()))?;
        dark_name = Some(copied);
    }

    let mut light_name = None;
    if let Some(src) = light_src
        && src.is_file()
    {
        let preserve: Vec<&str> = dark_name.as_deref().into_iter().collect();
        let copied = copy_wallpaper_asset(&src, target_dir, &preserve)?;
        theme.set_mode_wallpaper(Mode::Light, Some(copied.clone()))?;
        light_name = Some(copied);
    }

    if let Some(src) = login_src
        && src.is_file()
    {
        let preserve: Vec<&str> = [dark_name.as_deref(), light_name.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        let copied = copy_wallpaper_asset(&src, target_dir, &preserve)?;
        theme.set_login_wallpaper(Some(copied))?;
    }

    Ok(())
}

/// Rename a user-owned theme's display name while preserving its stable `id`
/// and assets. Refuses shipped themes.
pub fn rename_user_theme(
    id: &str,
    new_name: &str,
    user_dir: &Path,
    shipped_dir: &Path,
) -> Result<Theme, Error> {
    validate_id(id)?;
    if reserved_shipped_ids(shipped_dir).contains(id) {
        return Err(Error(format!("shipped theme {id:?} cannot be renamed")));
    }
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err(Error("theme name cannot be empty".into()));
    }
    let mut theme = find_by_id(id, shipped_dir, Some(user_dir))?;
    if !theme.is_user() {
        return Err(Error(format!("shipped theme {id:?} cannot be renamed")));
    }
    theme.name = trimmed.to_string();
    save_user_theme(&theme, user_dir, shipped_dir)
}

/// Rename a user-owned theme in the default directories.
pub fn rename_user(id: &str, new_name: &str) -> Result<Theme, Error> {
    let user_dir = user_themes_dir()
        .ok_or_else(|| Error("no home or XDG data directory for user themes".into()))?;
    rename_user_theme(id, new_name, &user_dir, &themes_dir())
}

/// Pick a unique user theme ID starting from `base_slug`, avoiding all
/// reserved shipped IDs and existing user theme IDs.
pub fn unique_user_id(base_slug: &str, shipped_dir: &Path, user_dir: &Path) -> String {
    let mut used = reserved_shipped_ids(shipped_dir);
    let col = discover(shipped_dir, Some(user_dir));
    for t in col.themes {
        used.insert(t.id);
    }
    let base = slugify_id(base_slug);
    if !used.contains(&base) {
        return base;
    }
    let mut n = 2u32;
    loop {
        let suffix = format!("-{n}");
        let max_base = crate::greeter::MAX_THEME_ID_LEN.saturating_sub(suffix.len());
        let mut prefix = base[..base.len().min(max_base)].trim_end_matches('-').to_string();
        if prefix.is_empty() {
            prefix = "theme".to_string();
        }
        let candidate = format!("{prefix}{suffix}");
        if !used.contains(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Duplicate a shipped or user theme into the user collection, copying its
/// wallpaper assets so the new theme is self-contained.
///
/// When `new_id` is `None`, a unique ID is generated from `new_name`.
pub fn duplicate_theme(
    source_id: &str,
    new_id: Option<&str>,
    new_name: &str,
    shipped_dir: &Path,
    user_dir: &Path,
) -> Result<Theme, Error> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err(Error("theme name cannot be empty".into()));
    }
    let source = find_by_id(source_id, shipped_dir, Some(user_dir))?;

    let target_id = match new_id {
        Some(explicit) => {
            validate_id(explicit)?;
            if reserved_shipped_ids(shipped_dir).contains(explicit) {
                return Err(Error(format!(
                    "theme id {explicit:?} is reserved for a shipped theme"
                )));
            }
            if find_by_id(explicit, shipped_dir, Some(user_dir)).is_ok() {
                return Err(Error(format!("theme id {explicit:?} already exists")));
            }
            explicit.to_string()
        }
        None => unique_user_id(trimmed, shipped_dir, user_dir),
    };

    let mut copy = source.clone();
    copy.id = target_id;
    copy.name = trimmed.to_string();
    copy.order = 99;
    copy.origin = ThemeOrigin::User;
    copy.format_version = FORMAT_VERSION;

    save_user_theme(&copy, user_dir, shipped_dir)
}

/// Duplicate a shipped or user theme into the default user directory.
pub fn duplicate(
    source_id: &str,
    new_id: Option<&str>,
    new_name: &str,
) -> Result<Theme, Error> {
    let user_dir = user_themes_dir()
        .ok_or_else(|| Error("no home or XDG data directory for user themes".into()))?;
    duplicate_theme(source_id, new_id, new_name, &themes_dir(), &user_dir)
}

/// Delete a user-owned theme from `user_dir`. Refuses shipped themes.
///
/// If `choice_file` is provided and currently selects `id`, switches it back
/// to `"fellowship"` and bumps `revision_file` (when provided).
pub fn delete_user_theme_in(
    id: &str,
    shipped_dir: &Path,
    user_dir: &Path,
    choice_file: Option<&Path>,
    revision_file: Option<&Path>,
) -> Result<DeleteOutcome, Error> {
    validate_id(id)?;
    if reserved_shipped_ids(shipped_dir).contains(id) {
        return Err(Error(format!("shipped theme {id:?} cannot be deleted")));
    }

    let theme = find_by_id(id, shipped_dir, Some(user_dir))?;
    if !theme.is_user() {
        return Err(Error(format!("shipped theme {id:?} cannot be deleted")));
    }

    let canonical_dir = user_dir.join(id);
    let canonical_file = canonical_dir.join("theme.toml");
    let flat_file = user_dir.join(format!("{id}.toml"));

    if canonical_file.is_file() {
        fs::remove_dir_all(&canonical_dir)
            .map_err(|e| Error(format!("removing {}: {e}", canonical_dir.display())))?;
    } else if flat_file.is_file() {
        fs::remove_file(&flat_file)
            .map_err(|e| Error(format!("removing {}: {e}", flat_file.display())))?;
    } else if let Some(source) = theme.source_path() {
        if source.file_name().and_then(|n| n.to_str()) == Some("theme.toml")
            && let Some(parent) = source.parent()
            && parent.starts_with(user_dir)
            && parent != user_dir
        {
            fs::remove_dir_all(parent)
                .map_err(|e| Error(format!("removing {}: {e}", parent.display())))?;
        } else {
            fs::remove_file(source)
                .map_err(|e| Error(format!("removing {}: {e}", source.display())))?;
        }
    }

    let was_active = choice_file
        .and_then(|f| fs::read_to_string(f).ok())
        .is_some_and(|s| s.trim() == id);

    let mut fell_back_to_fellowship = false;
    if was_active && let Some(cf) = choice_file {
        atomic_write(cf, b"fellowship\n")
            .map_err(|e| Error(format!("falling back to Fellowship in {}: {e}", cf.display())))?;
        if let Some(rf) = revision_file {
            let _ = bump_revision_at(rf);
        }
        fell_back_to_fellowship = true;
    }

    Ok(DeleteOutcome {
        id: id.to_string(),
        was_active,
        fell_back_to_fellowship,
    })
}

/// Delete a user-owned theme from the default directories. If the deleted theme
/// is active, switches the saved choice back to Fellowship and bumps the
/// applied revision.
pub fn delete_user(id: &str) -> Result<DeleteOutcome, Error> {
    let user_dir = user_themes_dir()
        .ok_or_else(|| Error("no home or XDG data directory for user themes".into()))?;
    let cf = crate::choice_file();
    let rf = revision_file();
    delete_user_theme_in(id, &themes_dir(), &user_dir, cf.as_deref(), rf.as_deref())
}

// ---- Applied revision tracking ---------------------------------------------

/// `~/.config/fellowship/theme-revision`: bumped whenever a theme is applied
/// (including reapplying the same theme ID after editing it). Saving edits to a
/// user theme does *not* touch this file, so running apps stay untouched until
/// Apply.
pub fn revision_file() -> Option<PathBuf> {
    config_home().map(|c| c.join("fellowship/theme-revision"))
}

/// The last applied theme revision token, if any.
pub fn applied_revision() -> Option<String> {
    revision_file()
        .and_then(|f| fs::read_to_string(f).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Atomically write a new unique revision token to `path`.
pub fn bump_revision_at(path: &Path) -> std::io::Result<String> {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let previous = fs::read_to_string(path).ok().map(|s| s.trim().to_string());
    let mut token = loop {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let candidate = format!("{now}-{}-{seq}", std::process::id());
        if previous.as_deref() != Some(candidate.as_str()) {
            break candidate;
        }
    };
    atomic_write(path, format!("{token}\n").as_bytes())?;
    token.shrink_to_fit();
    Ok(token)
}

/// Bump the default applied theme revision file.
pub fn bump_revision() -> std::io::Result<String> {
    let path = revision_file()
        .ok_or_else(|| std::io::Error::other("no home folder for theme revision"))?;
    bump_revision_at(&path)
}

/// Persist `id` as the active desktop theme choice and bump the applied
/// revision so polling apps reload even when `id` did not change.
///
/// Callers then trigger `fellowship-msg reload-theme` so the compositor, shell,
/// and GTK/Qt toolkits apply the change live.
pub fn apply_choice(id: &str) -> Result<String, Error> {
    let user = user_themes_dir();
    let theme = find_by_id(id, &themes_dir(), user.as_deref())?;
    let cf = crate::choice_file()
        .ok_or_else(|| Error("no home folder to save the theme choice in".into()))?;
    atomic_write(&cf, format!("{}\n", theme.id).as_bytes())
        .map_err(|e| Error(format!("saving theme choice in {}: {e}", cf.display())))?;
    bump_revision().map_err(|e| Error(format!("updating theme revision: {e}")))
}

// ---- Serialization helpers -------------------------------------------------

#[derive(serde::Serialize)]
struct SerializedMode<'a> {
    window: String,
    panel: String,
    text: String,
    accent: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    wallpaper: Option<&'a str>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pinned: BTreeMap<&'a str, String>,
}

#[derive(serde::Serialize)]
struct SerializedTheme<'a> {
    format_version: u32,
    id: &'a str,
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    order: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    login_wallpaper: Option<&'a str>,
    dark: SerializedMode<'a>,
    light: SerializedMode<'a>,
}

fn serialize_mode(m: &ModePalette) -> SerializedMode<'_> {
    SerializedMode {
        window: m.window.hex(),
        panel: m.panel.hex(),
        text: m.text.hex(),
        accent: m.accent.hex(),
        wallpaper: m.wallpaper.as_deref(),
        pinned: m
            .pinned
            .iter()
            .map(|(k, v)| (k.as_str(), v.hex()))
            .collect(),
    }
}

pub(crate) fn format_theme_toml(theme: &Theme) -> Result<String, Error> {
    let doc = SerializedTheme {
        format_version: theme.format_version,
        id: &theme.id,
        name: &theme.name,
        author: theme.author.as_deref().filter(|s| !s.trim().is_empty()),
        order: (theme.order != 99).then_some(theme.order),
        login_wallpaper: theme.login_wallpaper_name(),
        dark: serialize_mode(theme.dark()),
        light: serialize_mode(theme.light()),
    };
    toml::to_string_pretty(&doc).map_err(|e| Error(format!("serializing theme {}: {e}", theme.id)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Rgb, BUILTIN_FELLOWSHIP};
    use std::sync::Mutex;

    /// Serialize tests that touch process environment variables.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn temp_root(name: &str) -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!(
            "fellowship-theme-storage-{name}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn sample_palette(window: Rgb, panel: Rgb, text: Rgb, accent: Rgb, wall: Option<&str>) -> ModePalette {
        ModePalette {
            window,
            panel,
            text,
            accent,
            wallpaper: wall.map(str::to_string),
            pinned: BTreeMap::new(),
        }
    }

    fn sample_theme(id: &str, name: &str, author: Option<&str>, wall: Option<&str>) -> Theme {
        let mut dark = sample_palette(
            Rgb(0x10, 0x1A, 0x20),
            Rgb(0x1B, 0x2B, 0x34),
            Rgb(0xEB, 0xF4, 0xFA),
            Rgb(0x7B, 0xC4, 0xE8),
            wall,
        );
        dark.pinned.insert("raised".into(), Rgb(0x25, 0x39, 0x44));
        dark.pinned.insert("bar-accent".into(), Rgb(0x88, 0xD0, 0xF2));

        let mut light = sample_palette(
            Rgb(0xF2, 0xF6, 0xF9),
            Rgb(0xFC, 0xFD, 0xFE),
            Rgb(0x18, 0x28, 0x32),
            Rgb(0x20, 0x67, 0x8E),
            wall,
        );
        light.pinned.insert("muted".into(), Rgb(0x4D, 0x62, 0x70));

        Theme::new(
            id.into(),
            name.into(),
            author.map(str::to_string),
            dark,
            light,
            PathBuf::new(),
            ThemeOrigin::User,
        )
        .unwrap()
    }

    fn write_shipped_dir(root: &Path) -> PathBuf {
        let shipped = root.join("shipped");
        fs::create_dir_all(shipped.join("wallpapers")).unwrap();
        fs::write(shipped.join("fellowship.toml"), BUILTIN_FELLOWSHIP).unwrap();
        fs::write(shipped.join("wallpapers/fellowship-dark.jpg"), b"fake-dark-jpg").unwrap();
        fs::write(shipped.join("wallpapers/fellowship-light.jpg"), b"fake-light-jpg").unwrap();
        fs::write(
            shipped.join("silverwater.toml"),
            "name = \"Silverwater\"\norder = 2\n\
             [dark]\nwindow = \"#192B3B\"\npanel = \"#243C50\"\ntext = \"#E9F3FA\"\naccent = \"#9AC8E7\"\nwallpaper = \"silverwater-night.webp\"\n\
             [light]\nwindow = \"#E6EDF3\"\npanel = \"#F6F9FC\"\ntext = \"#22374B\"\naccent = \"#366B91\"\nwallpaper = \"silverwater.webp\"\n",
        )
        .unwrap();
        fs::write(shipped.join("wallpapers/silverwater-night.webp"), b"sw-night").unwrap();
        fs::write(shipped.join("wallpapers/silverwater.webp"), b"sw-day").unwrap();
        shipped
    }

    #[test]
    fn unversioned_is_v1_and_future_versions_report_clear_error() {
        let builtin = Theme::parse_str(
            BUILTIN_FELLOWSHIP,
            "fellowship".into(),
            PathBuf::from("/tmp"),
            ThemeOrigin::Shipped,
        )
        .unwrap();
        assert_eq!(builtin.format_version, 1);

        let v2_with_future_field = "format_version = 2\nfuture_corners = 12\n\
            [dark]\nwindow = \"#101010\"\npanel = \"#202020\"\ntext = \"#ffffff\"\naccent = \"#55aaee\"\n\
            [light]\nwindow = \"#f5f5f5\"\npanel = \"#ffffff\"\ntext = \"#111111\"\naccent = \"#225588\"\n";
        let err = Theme::parse_str(
            v2_with_future_field,
            "future".into(),
            PathBuf::from("/tmp"),
            ThemeOrigin::User,
        )
        .unwrap_err();
        assert!(err.0.contains("unsupported format_version 2"), "{err}");

        let v0 = "format_version = 0\n\
            [dark]\nwindow = \"#101010\"\npanel = \"#202020\"\ntext = \"#ffffff\"\naccent = \"#55aaee\"\n\
            [light]\nwindow = \"#f5f5f5\"\npanel = \"#ffffff\"\ntext = \"#111111\"\naccent = \"#225588\"\n";
        let err = Theme::parse_str(v0, "zero".into(), PathBuf::from("/tmp"), ThemeOrigin::User)
            .unwrap_err();
        assert!(err.0.contains("unsupported format_version 0"), "{err}");
    }

    #[test]
    fn palette_only_theme_round_trips_and_has_no_wallpaper() {
        let root = temp_root("roundtrip");
        let shipped = write_shipped_dir(&root);
        let user = root.join("user");

        let theme = sample_theme("midnight-ink", "Midnight Ink", Some("Chris"), None);
        assert!(theme.problems().is_empty(), "{:?}", theme.problems());

        let saved = save_user_theme(&theme, &user, &shipped).unwrap();
        assert_eq!(saved.id, "midnight-ink");
        assert_eq!(saved.name, "Midnight Ink");
        assert_eq!(saved.author.as_deref(), Some("Chris"));
        assert_eq!(saved.format_version, FORMAT_VERSION);
        assert!(saved.is_user());
        assert_eq!(saved.wallpaper(Mode::Dark), None);
        assert_eq!(saved.wallpaper(Mode::Light), None);

        let reloaded = find_by_id("midnight-ink", &shipped, Some(&user)).unwrap();
        assert_eq!(reloaded.colours(Mode::Dark), theme.colours(Mode::Dark));
        assert_eq!(reloaded.colours(Mode::Light), theme.colours(Mode::Light));
        assert_eq!(reloaded.dark(), saved.dark());
        assert_eq!(reloaded.light(), saved.light());
        assert_eq!(reloaded.author, saved.author);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn discovery_skips_broken_and_reserved_user_themes_and_preserves_builtin() {
        let root = temp_root("discover");
        let shipped = write_shipped_dir(&root);
        let user = root.join("user");
        fs::create_dir_all(&user).unwrap();

        // 1. Valid user theme saved canonically.
        let valid = sample_theme("ocean-mist", "Ocean Mist", None, None);
        save_user_theme(&valid, &user, &shipped).unwrap();

        // 2. Valid manually created flat user theme.
        fs::write(
            user.join("manual-amber.toml"),
            "name = \"Manual Amber\"\n\
             [dark]\nwindow = \"#1a1410\"\npanel = \"#2a2018\"\ntext = \"#f5ead8\"\naccent = \"#e0a452\"\n\
             [light]\nwindow = \"#f6efe2\"\npanel = \"#fffaf0\"\ntext = \"#241a10\"\naccent = \"#8c5618\"\n",
        )
        .unwrap();

        // 3. Broken user theme (invalid hex).
        fs::write(
            user.join("broken.toml"),
            "[dark]\nwindow = \"not-a-color\"\npanel = \"#111111\"\ntext = \"#ffffff\"\naccent = \"#888888\"\n\
             [light]\nwindow = \"#ffffff\"\npanel = \"#eeeeee\"\ntext = \"#000000\"\naccent = \"#444444\"\n",
        )
        .unwrap();

        // 4. User theme attempting to shadow reserved shipped ID `silverwater`.
        fs::create_dir_all(user.join("silverwater")).unwrap();
        fs::write(
            user.join("silverwater/theme.toml"),
            "id = \"silverwater\"\nname = \"Fake Silverwater\"\n\
             [dark]\nwindow = \"#101010\"\npanel = \"#202020\"\ntext = \"#ffffff\"\naccent = \"#55aaee\"\n\
             [light]\nwindow = \"#f5f5f5\"\npanel = \"#ffffff\"\ntext = \"#111111\"\naccent = \"#225588\"\n",
        )
        .unwrap();

        let col = discover(&shipped, Some(&user));
        let ids: Vec<&str> = col.themes.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["fellowship", "silverwater", "manual-amber", "ocean-mist"]);
        assert!(col.themes[0].is_shipped());
        assert!(col.themes[1].is_shipped());
        assert_eq!(col.themes[1].name, "Silverwater");
        assert!(col.themes[2].is_user());
        assert!(col.themes[3].is_user());

        assert_eq!(col.problems.len(), 2, "{:?}", col.problems);
        assert!(col.problems.iter().any(|p| p.path.ends_with("broken.toml")));
        assert!(col
            .problems
            .iter()
            .any(|p| p.message.contains("reserved for a shipped theme")));

        // Missing shipped folder still preserves the built-in Fellowship fallback.
        let missing_shipped = root.join("does-not-exist");
        let fallback_col = discover(&missing_shipped, Some(&user));
        assert_eq!(fallback_col.themes[0].id, "fellowship");
        assert!(fallback_col.themes.iter().any(|t| t.id == "ocean-mist"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn shipped_ids_are_protected_on_save_rename_and_delete() {
        let root = temp_root("protected");
        let shipped = write_shipped_dir(&root);
        let user = root.join("user");

        let hijack = sample_theme("fellowship", "Hijack", None, None);
        assert!(save_user_theme(&hijack, &user, &shipped).is_err());

        let hijack_sw = sample_theme("silverwater", "Hijack SW", None, None);
        assert!(save_user_theme(&hijack_sw, &user, &shipped).is_err());

        assert!(rename_user_theme("fellowship", "Renamed", &user, &shipped).is_err());
        assert!(rename_user_theme("silverwater", "Renamed", &user, &shipped).is_err());
        assert!(delete_user_theme_in("fellowship", &shipped, &user, None, None).is_err());
        assert!(delete_user_theme_in("silverwater", &shipped, &user, None, None).is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn wallpaper_assets_copy_disambiguate_and_prune() {
        let root = temp_root("assets");
        let shipped = write_shipped_dir(&root);
        let user = root.join("user");
        let src_dir = root.join("pics");
        fs::create_dir_all(&src_dir).unwrap();

        let pic_a = src_dir.join("scene.jpg");
        let pic_b_dir = src_dir.join("alt");
        fs::create_dir_all(&pic_b_dir).unwrap();
        let pic_b = pic_b_dir.join("scene.jpg");
        let bad_file = src_dir.join("notes.txt");
        fs::write(&pic_a, b"dark-image-bytes").unwrap();
        fs::write(&pic_b, b"light-image-bytes").unwrap();
        fs::write(&bad_file, b"not an image").unwrap();

        let theme_dir = user.join("forest-glow");
        assert!(copy_wallpaper_asset(&bad_file, &theme_dir, &[]).is_err());

        let dark_name = copy_wallpaper_asset(&pic_a, &theme_dir, &[]).unwrap();
        assert_eq!(dark_name, "scene.jpg");
        // Copying a different file with the same name while preserving dark_name disambiguates.
        let light_name = copy_wallpaper_asset(&pic_b, &theme_dir, &[&dark_name]).unwrap();
        assert_eq!(light_name, "scene-2.jpg");

        let mut theme = sample_theme("forest-glow", "Forest Glow", None, None);
        theme.set_mode_wallpaper(Mode::Dark, Some(dark_name.clone())).unwrap();
        theme.set_mode_wallpaper(Mode::Light, Some(light_name.clone())).unwrap();
        let mut saved = save_user_theme(&theme, &user, &shipped).unwrap();
        assert!(saved.wallpaper(Mode::Dark).unwrap().is_file());
        assert!(saved.wallpaper(Mode::Light).unwrap().is_file());

        // Switching light mode to palette-only and saving prunes the orphaned wallpaper.
        saved.set_mode_wallpaper(Mode::Light, None).unwrap();
        let saved = save_user_theme(&saved, &user, &shipped).unwrap();
        assert!(saved.wallpaper(Mode::Dark).unwrap().is_file());
        assert_eq!(saved.wallpaper(Mode::Light), None);
        assert!(!theme_dir.join("wallpapers/scene-2.jpg").exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn duplicate_rename_and_delete_with_active_fallback() {
        let root = temp_root("lifecycle");
        let shipped = write_shipped_dir(&root);
        let user = root.join("user");
        let choice = root.join("theme");
        let rev = root.join("theme-revision");

        // Duplicate a shipped theme into a self-contained user copy (copies wallpapers too).
        let copy = duplicate_theme("silverwater", None, "Silverwater", &shipped, &user).unwrap();
        assert_eq!(copy.id, "silverwater-2");
        assert!(copy.is_user());
        assert!(copy.wallpaper(Mode::Dark).unwrap().is_file());
        assert!(copy.wallpaper(Mode::Light).unwrap().is_file());
        assert_eq!(
            fs::read(copy.wallpaper(Mode::Dark).unwrap()).unwrap(),
            b"sw-night"
        );

        // Rename preserves the stable id and assets.
        let renamed = rename_user_theme(&copy.id, "Cold Water", &user, &shipped).unwrap();
        assert_eq!(renamed.id, "silverwater-2");
        assert_eq!(renamed.name, "Cold Water");
        assert!(renamed.wallpaper(Mode::Dark).unwrap().is_file());

        // Delete while active switches choice file back to fellowship and bumps revision.
        fs::write(&choice, "silverwater-2\n").unwrap();
        let outcome = delete_user_theme_in(
            "silverwater-2",
            &shipped,
            &user,
            Some(&choice),
            Some(&rev),
        )
        .unwrap();
        assert!(outcome.was_active);
        assert!(outcome.fell_back_to_fellowship);
        assert_eq!(fs::read_to_string(&choice).unwrap().trim(), "fellowship");
        assert!(rev.is_file());
        assert!(!user.join("silverwater-2").exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn saving_active_theme_does_not_trigger_reload_until_apply() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = temp_root("save-vs-apply");
        let shipped = write_shipped_dir(&root);
        let user = root.join("user");
        let cfg = root.join("config");
        fs::create_dir_all(&cfg).unwrap();

        let prev_themes = std::env::var_os("FELLOWSHIP_THEMES_DIR");
        let prev_user = std::env::var_os("FELLOWSHIP_USER_THEMES_DIR");
        let prev_cfg = std::env::var_os("XDG_CONFIG_HOME");
        let prev_theme_env = std::env::var_os("FELLOWSHIP_THEME");

        // SAFETY: serialized via ENV_LOCK in this test process.
        unsafe {
            std::env::set_var("FELLOWSHIP_THEMES_DIR", &shipped);
            std::env::set_var("FELLOWSHIP_USER_THEMES_DIR", &user);
            std::env::set_var("XDG_CONFIG_HOME", &cfg);
            std::env::remove_var("FELLOWSHIP_THEME");
        }

        let mut custom = sample_theme("amber-dusk", "Amber Dusk", Some("Chris"), None);
        save_user_theme(&custom, &user, &shipped).unwrap();
        apply_choice("amber-dusk").unwrap();

        let loaded = crate::reload();
        assert_eq!(loaded.0.id, "amber-dusk");
        assert_eq!(loaded.0.colours(Mode::Dark).accent, Rgb(0x7B, 0xC4, 0xE8));
        assert!(!crate::choices_changed());

        // Edit and SAVE the active theme without applying: desktop must stay untouched.
        custom.dark_mut().accent = Rgb(0xE8, 0xA8, 0x55);
        save_user_theme(&custom, &user, &shipped).unwrap();
        assert!(
            !crate::choices_changed(),
            "saving edits to active theme must not signal reload before Apply"
        );
        assert_eq!(
            crate::current().0.colours(Mode::Dark).accent,
            Rgb(0x7B, 0xC4, 0xE8)
        );

        // Now APPLY the same theme ID: choices_changed becomes true and reload picks up new colour.
        apply_choice("amber-dusk").unwrap();
        assert!(
            crate::choices_changed(),
            "reapplying the same theme ID must notify polling apps"
        );
        let reloaded = crate::reload();
        assert_eq!(reloaded.0.id, "amber-dusk");
        assert_eq!(reloaded.0.colours(Mode::Dark).accent, Rgb(0xE8, 0xA8, 0x55));
        assert!(!crate::choices_changed());

        // Same-filename atomic wallpaper replacement changes FileStamp even with identical length.
        let wall_a = root.join("bg.jpg");
        let wall_b = root.join("bg2.jpg");
        fs::write(&wall_a, b"12345678").unwrap();
        fs::write(&wall_b, b"87654321").unwrap();
        let theme_dir = user.join("amber-dusk");
        let name1 = copy_wallpaper_asset(&wall_a, &theme_dir, &[]).unwrap();
        let stamp1 = file_stamp(&theme_dir.join("wallpapers").join(&name1)).unwrap();
        let wall_same_name = root.join("replace");
        fs::create_dir_all(&wall_same_name).unwrap();
        fs::write(wall_same_name.join("bg.jpg"), b"87654321").unwrap();
        let name2 = copy_wallpaper_asset(&wall_same_name.join("bg.jpg"), &theme_dir, &[]).unwrap();
        assert_eq!(name1, name2);
        let stamp2 = file_stamp(&theme_dir.join("wallpapers").join(&name2)).unwrap();
        assert_ne!(stamp1, stamp2, "atomic replacement must change FileStamp");

        // Corrupting the active user theme and reapplying falls back cleanly to Fellowship.
        fs::write(theme_dir.join("theme.toml"), "not = [valid toml").unwrap();
        bump_revision().unwrap();
        let fallback = crate::reload();
        assert_eq!(fallback.0.id, "fellowship");
        assert!(fallback.1.is_some());

        unsafe {
            match prev_themes {
                Some(v) => std::env::set_var("FELLOWSHIP_THEMES_DIR", v),
                None => std::env::remove_var("FELLOWSHIP_THEMES_DIR"),
            }
            match prev_user {
                Some(v) => std::env::set_var("FELLOWSHIP_USER_THEMES_DIR", v),
                None => std::env::remove_var("FELLOWSHIP_USER_THEMES_DIR"),
            }
            match prev_cfg {
                Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
                None => std::env::remove_var("XDG_CONFIG_HOME"),
            }
            match prev_theme_env {
                Some(v) => std::env::set_var("FELLOWSHIP_THEME", v),
                None => std::env::remove_var("FELLOWSHIP_THEME"),
            }
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn flat_user_theme_upgrades_cleanly_on_save_without_duplicates() {
        let root = temp_root("flat-upgrade");
        let shipped = write_shipped_dir(&root);
        let user = root.join("user");
        fs::create_dir_all(user.join("wallpapers")).unwrap();
        fs::write(user.join("wallpapers/lake.jpg"), b"lake-bytes").unwrap();
        fs::write(
            user.join("lake-view.toml"),
            "name = \"Lake View\"\n\
             [dark]\nwindow = \"#101A20\"\npanel = \"#1B2B34\"\ntext = \"#EBF4FA\"\naccent = \"#7BC4E8\"\nwallpaper = \"lake.jpg\"\n\
             [light]\nwindow = \"#F2F6F9\"\npanel = \"#FCFDFE\"\ntext = \"#182832\"\naccent = \"#20678E\"\nwallpaper = \"lake.jpg\"\n",
        )
        .unwrap();

        let mut loaded = find_by_id("lake-view", &shipped, Some(&user)).unwrap();
        loaded.name = "Lake View Updated".into();
        let saved = save_user_theme(&loaded, &user, &shipped).unwrap();

        assert!(!user.join("lake-view.toml").exists());
        assert!(user.join("lake-view/theme.toml").is_file());
        assert!(saved.wallpaper(Mode::Dark).unwrap().is_file());

        let col = discover(&shipped, Some(&user));
        assert!(col.problems.is_empty(), "{:?}", col.problems);
        assert_eq!(
            col.themes.iter().filter(|t| t.id == "lake-view").count(),
            1
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn slugify_produces_valid_ids() {
        for (input, expected) in [
            ("Ocean Breeze", "ocean-breeze"),
            ("  My_Custom--Theme!! ", "my-custom-theme"),
            ("123 Sunset", "123-sunset"),
            ("!!!", "custom-theme"),
        ] {
            let slug = slugify_id(input);
            assert_eq!(slug, expected);
            assert!(validate_id(&slug).is_ok());
        }
    }
}
