//! Persistent greeter appearance record shared by `fellowship-greeter` and the
//! restricted appearance service.
//!
//! Stored in a root-owned directory (`/var/lib/fellowship/greeter/appearance.toml`)
//! as a versioned TOML document naming either an installed shipped Fellowship
//! theme identifier or a validated custom theme snapshot (`custom-theme.toml`
//! plus an optional validated `wallpapers/login-wallpaper.<ext>` image copied
//! into `/var/lib/fellowship/greeter/`) and a resolved `dark` or `light` mode.
//! Arbitrary filesystem paths, private home references, non-image payloads, and
//! unknown fields are rejected; any missing, removed, or corrupt state falls
//! back cleanly to the built-in Fellowship dark theme.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{FORMAT_VERSION, Mode, Theme, ThemeOrigin, storage};

/// Default system path where the latest accepted greeter appearance is saved.
pub const DEFAULT_APPEARANCE_PATH: &str = "/var/lib/fellowship/greeter/appearance.toml";

/// Current on-disk schema version.
pub const SCHEMA_VERSION: u32 = 1;

/// Maximum accepted length of a theme identifier.
pub const MAX_THEME_ID_LEN: usize = 64;

/// Maximum size of a custom theme TOML payload persisted for the greeter.
pub const MAX_CUSTOM_THEME_TOML_BYTES: usize = 64 * 1024;

/// Maximum size of a custom login wallpaper image persisted for the greeter.
pub const MAX_LOGIN_WALLPAPER_BYTES: usize = 16 * 1024 * 1024;

/// Filename of the validated custom theme snapshot alongside `appearance.toml`.
pub const CUSTOM_THEME_FILENAME: &str = "custom-theme.toml";

const LOGIN_WALLPAPER_EXTS: [&str; 3] = ["png", "jpg", "webp"];

fn is_false(v: &bool) -> bool {
    !*v
}

/// A validated, versioned greeter appearance snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appearance {
    pub schema_version: u32,
    pub theme_id: String,
    pub mode: Mode,
    /// `true` when the greeter should load `custom-theme.toml` persisted beside
    /// `appearance.toml` rather than a shipped theme from `themes_dir`.
    pub custom: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            theme_id: "fellowship".to_string(),
            mode: Mode::Dark,
            custom: false,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    schema_version: u32,
    theme_id: String,
    mode: String,
    #[serde(default, skip_serializing_if = "is_false")]
    custom: bool,
}

/// Validate the syntax of a theme identifier: bounded lowercase ASCII letters,
/// digits, and hyphens only — never slashes, dots, whitespace, or paths.
pub fn validate_theme_id_syntax(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > MAX_THEME_ID_LEN {
        return Err(format!("theme_id length must be 1..={MAX_THEME_ID_LEN}"));
    }
    if id.starts_with('-') || id.ends_with('-') {
        return Err("theme_id must not start or end with '-'".into());
    }
    if !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
        return Err("theme_id may contain only lowercase ASCII letters, digits, and '-'".into());
    }
    Ok(())
}

/// Parse a resolved mode string (`dark` or `light` only — never `auto`).
pub fn parse_mode(raw: &str) -> Result<Mode, String> {
    match raw {
        "dark" => Ok(Mode::Dark),
        "light" => Ok(Mode::Light),
        _ => Err(format!("unsupported mode {raw:?}; expected \"dark\" or \"light\"")),
    }
}

/// Validate a theme identifier against installed system-owned theme definitions
/// inside `themes_dir` and return the loaded [`Theme`].
pub fn resolve_installed_theme(theme_id: &str, themes_dir: &Path) -> Result<Theme, String> {
    validate_theme_id_syntax(theme_id)?;
    let path = themes_dir.join(format!("{theme_id}.toml"));
    if !path.is_file() {
        return Err(format!("theme {theme_id:?} is not installed in {}", themes_dir.display()));
    }
    Theme::load(&path).map_err(|e| format!("theme {theme_id:?} is invalid: {e}"))
}

/// Parse and validate an `appearance.toml` payload.
pub fn parse(text: &str) -> Result<Appearance, String> {
    let rec: Record = toml::from_str(text).map_err(|e| format!("invalid appearance TOML: {e}"))?;
    if rec.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "unsupported schema_version {} (expected {SCHEMA_VERSION})",
            rec.schema_version
        ));
    }
    validate_theme_id_syntax(&rec.theme_id)?;
    let mode = parse_mode(&rec.mode)?;
    Ok(Appearance {
        schema_version: rec.schema_version,
        theme_id: rec.theme_id,
        mode,
        custom: rec.custom,
    })
}

/// Format a shipped-theme appearance snapshot as canonical TOML.
pub fn format_toml(theme_id: &str, mode: Mode) -> Result<String, String> {
    format_record_toml(theme_id, mode, false)
}

fn format_record_toml(theme_id: &str, mode: Mode, custom: bool) -> Result<String, String> {
    validate_theme_id_syntax(theme_id)?;
    let rec = Record {
        schema_version: SCHEMA_VERSION,
        theme_id: theme_id.to_string(),
        mode: mode.to_string(),
        custom,
    };
    toml::to_string(&rec).map_err(|e| format!("could not serialize appearance: {e}"))
}

/// Detect and strictly validate a supported raster image header (PNG, JPEG, or
/// WebP) and enforce [`MAX_LOGIN_WALLPAPER_BYTES`]. Rejects empty, oversized,
/// SVG, script, or unrecognized payloads.
pub fn detect_image_extension(bytes: &[u8]) -> Result<&'static str, String> {
    if bytes.is_empty() {
        return Err("login wallpaper image is empty".into());
    }
    if bytes.len() > MAX_LOGIN_WALLPAPER_BYTES {
        return Err(format!(
            "login wallpaper exceeds maximum size of {} MiB",
            MAX_LOGIN_WALLPAPER_BYTES / (1024 * 1024)
        ));
    }
    if bytes.len() >= 24
        && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        && &bytes[12..16] == b"IHDR"
    {
        return Ok("png");
    }
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Ok("jpg");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok("webp");
    }
    Err("login wallpaper must be a valid PNG, JPEG, or WebP image".into())
}

/// Default appearance file path, overridable via `FELLOWSHIP_GREETER_APPEARANCE`
/// for development and automated tests.
pub fn appearance_path() -> PathBuf {
    std::env::var_os("FELLOWSHIP_GREETER_APPEARANCE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_APPEARANCE_PATH))
}

/// Load the persisted greeter appearance from `path`, resolving its theme from
/// `themes_dir`. Missing, removed, incompatible, or corrupt files always fall
/// back to Fellowship dark (and to the built-in copy if `themes_dir` has none),
/// returning a non-sensitive diagnostic when fallback occurred.
pub fn load_or_default(path: &Path, themes_dir: &Path) -> (Theme, Mode, Option<String>) {
    let fallback = |why: String| -> (Theme, Mode, Option<String>) {
        match Theme::load(&themes_dir.join("fellowship.toml")) {
            Ok(theme) => (theme, Mode::Dark, Some(why)),
            Err(also) => (
                Theme::builtin(),
                Mode::Dark,
                Some(format!("{why}; fallback fellowship.toml also unusable ({also})")),
            ),
        }
    };

    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            // Fresh install before any desktop has published yet: quiet default.
            let theme = Theme::load(&themes_dir.join("fellowship.toml")).unwrap_or_else(|_| Theme::builtin());
            return (theme, Mode::Dark, None);
        }
        Err(err) => return fallback(format!("could not read {}: {err}", path.display())),
    };

    let appearance = match parse(&text) {
        Ok(a) => a,
        Err(why) => return fallback(format!("{}: {why}", path.display())),
    };

    if appearance.custom {
        let Some(parent) = path.parent() else {
            return fallback(format!("{}: no parent directory for custom theme", path.display()));
        };
        let custom_path = parent.join(CUSTOM_THEME_FILENAME);
        match Theme::load_with_origin(&custom_path, ThemeOrigin::User) {
            Ok(theme) if theme.id == appearance.theme_id => return (theme, appearance.mode, None),
            Ok(theme) => {
                return fallback(format!(
                    "{}: custom theme id {:?} does not match appearance theme_id {:?}",
                    custom_path.display(),
                    theme.id,
                    appearance.theme_id
                ));
            }
            Err(why) => {
                return fallback(format!("{}: {why}", custom_path.display()));
            }
        }
    }

    match resolve_installed_theme(&appearance.theme_id, themes_dir) {
        Ok(theme) => (theme, appearance.mode, None),
        Err(why) => fallback(format!("{}: {why}", path.display())),
    }
}

fn write_world_readable_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    std::fs::create_dir_all(parent).map_err(|e| format!("creating {}: {e}", parent.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o755));
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let tmp = parent.join(format!(".{file_name}.tmp.{}", std::process::id()));
    let write_res = (|| -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            f.set_permissions(std::fs::Permissions::from_mode(0o644))?;
        }
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("writing temporary {}: {err}", path.display()));
    }
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("replacing {}: {err}", path.display()));
    }
    Ok(())
}

fn remove_custom_login_wallpapers(parent: &Path, keep_filename: Option<&str>) {
    let walls_dir = parent.join("wallpapers");
    for ext in LOGIN_WALLPAPER_EXTS {
        let name = format!("login-wallpaper.{ext}");
        if keep_filename == Some(name.as_str()) {
            continue;
        }
        let candidate = walls_dir.join(name);
        if candidate.is_file() {
            let _ = std::fs::remove_file(candidate);
        }
    }
}

/// Validate `(theme_id, mode)` against installed themes in `themes_dir` and
/// atomically replace `path`. Preserves any previous valid file if validation
/// or writing fails, and clears any previously persisted custom theme snapshot
/// once the shipped theme record is safely committed.
pub fn save_atomic(path: &Path, theme_id: &str, mode: Mode, themes_dir: &Path) -> Result<(), String> {
    let _ = resolve_installed_theme(theme_id, themes_dir)?;
    let body = format_toml(theme_id, mode)?;

    // Avoid churning the file when the persisted state already matches.
    if let Ok(existing) = std::fs::read_to_string(path)
        && let Ok(current) = parse(&existing)
        && !current.custom
        && current.theme_id == theme_id
        && current.mode == mode
    {
        return Ok(());
    }

    write_world_readable_atomic(path, body.as_bytes())?;

    if let Some(parent) = path.parent() {
        let custom_path = parent.join(CUSTOM_THEME_FILENAME);
        if custom_path.is_file() {
            let _ = std::fs::remove_file(custom_path);
        }
        remove_custom_login_wallpapers(parent, None);
    }
    Ok(())
}

/// Validate a user-created custom theme TOML snapshot and optional login
/// wallpaper image bytes, then atomically persist them beside `path` so
/// `fellowship-greeter` (running as `_greetd`) renders the user's custom theme
/// and login wallpaper across logout and reboot without reading `/home`.
///
/// Preserves any previous valid record on rejection. Returns the persisted
/// theme identifier on success.
pub fn save_custom_atomic(
    path: &Path,
    theme_toml: &str,
    mode: Mode,
    login_wallpaper: Option<&[u8]>,
    themes_dir: &Path,
) -> Result<String, String> {
    if theme_toml.len() > MAX_CUSTOM_THEME_TOML_BYTES {
        return Err(format!(
            "custom theme exceeds maximum size of {} KiB",
            MAX_CUSTOM_THEME_TOML_BYTES / 1024
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;

    let mut theme = Theme::parse_str(
        theme_toml,
        "custom-theme".to_string(),
        parent.to_path_buf(),
        ThemeOrigin::User,
    )
    .map_err(|e| format!("invalid custom theme: {e}"))?;

    validate_theme_id_syntax(&theme.id)?;
    let reserved = storage::reserved_shipped_ids(themes_dir);
    if reserved.contains(&theme.id) {
        return Err(format!(
            "custom theme id {:?} is reserved for a shipped theme",
            theme.id
        ));
    }

    // Never point the greeter at unbundled private desktop wallpapers.
    theme
        .set_mode_wallpaper(Mode::Dark, None)
        .map_err(|e| e.0)?;
    theme
        .set_mode_wallpaper(Mode::Light, None)
        .map_err(|e| e.0)?;
    theme.format_version = FORMAT_VERSION;
    theme.origin = ThemeOrigin::User;

    let saved_wall_name = match login_wallpaper {
        Some(bytes) if !bytes.is_empty() => {
            let ext = detect_image_extension(bytes)?;
            let name = format!("login-wallpaper.{ext}");
            let wall_path = parent.join("wallpapers").join(&name);
            write_world_readable_atomic(&wall_path, bytes)?;
            theme
                .set_login_wallpaper(Some(name.clone()))
                .map_err(|e| e.0)?;
            Some(name)
        }
        _ => {
            theme.set_login_wallpaper(None).map_err(|e| e.0)?;
            None
        }
    };

    let canonical_toml = theme.to_toml().map_err(|e| e.0)?;
    let custom_path = parent.join(CUSTOM_THEME_FILENAME);
    write_world_readable_atomic(&custom_path, canonical_toml.as_bytes())?;

    let body = format_record_toml(&theme.id, mode, true)?;
    write_world_readable_atomic(path, body.as_bytes())?;

    // Clean up any stale login wallpaper with a different extension.
    remove_custom_login_wallpapers(parent, saved_wall_name.as_deref());

    Ok(theme.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("fellowship-greeter-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn valid_round_trip_and_strict_validation() {
        let body = format_toml("silverwater", Mode::Light).unwrap();
        let parsed = parse(&body).unwrap();
        assert_eq!(parsed, Appearance {
            schema_version: 1,
            theme_id: "silverwater".into(),
            mode: Mode::Light,
            custom: false,
        });

        for bad in ["", "../etc/passwd", "a/b", "Fellowship", "has space", "-lead", "trail-", "bad.toml"] {
            assert!(validate_theme_id_syntax(bad).is_err(), "{bad:?} should be rejected");
        }
        assert!(parse_mode("auto").is_err());
        assert!(parse("schema_version = 99\ntheme_id = \"fellowship\"\nmode = \"dark\"\n").is_err());
        assert!(parse("schema_version = 1\ntheme_id = \"fellowship\"\nmode = \"dark\"\nextra = 1\n").is_err());
    }

    #[test]
    fn corrupt_and_missing_theme_fall_back_safely() {
        let dir = temp_dir("fallback");
        let themes = crate::themes_dir();
        if !themes.join("fellowship.toml").is_file() {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }

        // Missing file -> quiet default Fellowship dark.
        let path = dir.join("appearance.toml");
        let (t, m, diag) = load_or_default(&path, &themes);
        assert_eq!(t.id, "fellowship");
        assert_eq!(m, Mode::Dark);
        assert!(diag.is_none());

        // Corrupt file -> Fellowship dark + diagnostic.
        std::fs::write(&path, "not valid = [toml").unwrap();
        let (t, m, diag) = load_or_default(&path, &themes);
        assert_eq!(t.id, "fellowship");
        assert_eq!(m, Mode::Dark);
        assert!(diag.is_some());

        // Removed/missing theme -> Fellowship dark + diagnostic.
        std::fs::write(&path, "schema_version = 1\ntheme_id = \"deleted-theme\"\nmode = \"light\"\n").unwrap();
        let (t, m, diag) = load_or_default(&path, &themes);
        assert_eq!(t.id, "fellowship");
        assert_eq!(m, Mode::Dark);
        assert!(diag.is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_save_preserves_previous_valid_record_on_rejection() {
        let dir = temp_dir("atomic");
        let themes = crate::themes_dir();
        if !themes.join("hearthfield.toml").is_file() {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let path = dir.join("appearance.toml");
        save_atomic(&path, "hearthfield", Mode::Light, &themes).unwrap();
        let (t, m, diag) = load_or_default(&path, &themes);
        assert_eq!(t.id, "hearthfield");
        assert_eq!(m, Mode::Light);
        assert!(diag.is_none());

        // Invalid save must fail and leave the previous valid record intact.
        assert!(save_atomic(&path, "../secret", Mode::Dark, &themes).is_err());
        assert!(save_atomic(&path, "nonexistent-theme", Mode::Dark, &themes).is_err());
        let (t, m, _) = load_or_default(&path, &themes);
        assert_eq!(t.id, "hearthfield");
        assert_eq!(m, Mode::Light);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn custom_theme_and_login_wallpaper_persist_and_clean_up() {
        let dir = temp_dir("custom-login");
        let themes = temp_dir("custom-login-shipped");
        std::fs::write(themes.join("fellowship.toml"), crate::BUILTIN_FELLOWSHIP).unwrap();

        let path = dir.join("appearance.toml");
        let custom_toml = r##"
format_version = 1
id = "rivendell-dusk"
name = "Rivendell Dusk"

[dark]
window = "#121D18"
panel = "#1D2C24"
text = "#F0E8D6"
accent = "#D4AF63"
wallpaper = "desktop-dark.png"

[light]
window = "#F4EFE3"
panel = "#FBF8F0"
text = "#1B2923"
accent = "#8A6A2C"
wallpaper = "desktop-light.png"
"##;

        // Minimal valid PNG header (8-byte sig + length + IHDR + 8 bytes).
        let mut fake_png = Vec::new();
        fake_png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        fake_png.extend_from_slice(&13u32.to_be_bytes());
        fake_png.extend_from_slice(b"IHDR");
        fake_png.extend_from_slice(&[0u8; 16]);

        let saved_id = save_custom_atomic(
            &path,
            custom_toml,
            Mode::Dark,
            Some(&fake_png),
            &themes,
        )
        .unwrap();
        assert_eq!(saved_id, "rivendell-dusk");

        // Fresh load (simulating greeter start after logout or reboot).
        let (loaded, mode, diag) = load_or_default(&path, &themes);
        assert!(diag.is_none(), "unexpected fallback diagnostic: {diag:?}");
        assert_eq!(loaded.id, "rivendell-dusk");
        assert_eq!(mode, Mode::Dark);
        assert!(loaded.wallpaper(Mode::Dark).is_none());
        assert!(loaded.wallpaper(Mode::Light).is_none());
        let login_wall = loaded.login_wallpaper().expect("login_wallpaper must persist");
        assert!(login_wall.is_file());
        assert_eq!(std::fs::read(&login_wall).unwrap(), fake_png);

        // Hostile inputs (non-image payload, reserved shipped ID) are rejected
        // and leave the previously persisted valid custom theme intact.
        assert!(save_custom_atomic(&path, custom_toml, Mode::Dark, Some(b"<svg></svg>"), &themes).is_err());
        let spoof = custom_toml.replace("rivendell-dusk", "fellowship");
        assert!(save_custom_atomic(&path, &spoof, Mode::Dark, None, &themes).is_err());
        let (still, _, diag) = load_or_default(&path, &themes);
        assert!(diag.is_none());
        assert_eq!(still.id, "rivendell-dusk");
        assert!(still.login_wallpaper().unwrap().is_file());

        // Switching back to a shipped theme cleans up custom files.
        save_atomic(&path, "fellowship", Mode::Dark, &themes).unwrap();
        assert!(!dir.join(CUSTOM_THEME_FILENAME).exists());
        assert!(!login_wall.exists());

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&themes);
    }
}
