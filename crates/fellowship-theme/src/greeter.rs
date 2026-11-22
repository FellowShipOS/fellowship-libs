//! Persistent greeter appearance record shared by `fellowship-greeter` and the
//! restricted appearance service.
//!
//! Stored in a root-owned directory (`/var/lib/fellowship/greeter/appearance.toml`)
//! as a versioned TOML document naming an installed Fellowship theme identifier
//! and a resolved `dark` or `light` mode. Arbitrary filesystem paths, private
//! home assets, and unknown fields are rejected; any missing, removed, or
//! corrupt state falls back cleanly to the built-in Fellowship dark theme.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Mode, Theme};

/// Default system path where the latest accepted greeter appearance is saved.
pub const DEFAULT_APPEARANCE_PATH: &str = "/var/lib/fellowship/greeter/appearance.toml";

/// Current on-disk schema version.
pub const SCHEMA_VERSION: u32 = 1;

/// Maximum accepted length of a theme identifier.
pub const MAX_THEME_ID_LEN: usize = 64;

/// A validated, versioned greeter appearance snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appearance {
    pub schema_version: u32,
    pub theme_id: String,
    pub mode: Mode,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            theme_id: "fellowship".to_string(),
            mode: Mode::Dark,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    schema_version: u32,
    theme_id: String,
    mode: String,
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
    })
}

/// Format an appearance snapshot as canonical TOML.
pub fn format_toml(theme_id: &str, mode: Mode) -> Result<String, String> {
    validate_theme_id_syntax(theme_id)?;
    let rec = Record {
        schema_version: SCHEMA_VERSION,
        theme_id: theme_id.to_string(),
        mode: mode.to_string(),
    };
    toml::to_string(&rec).map_err(|e| format!("could not serialize appearance: {e}"))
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

    match resolve_installed_theme(&appearance.theme_id, themes_dir) {
        Ok(theme) => (theme, appearance.mode, None),
        Err(why) => fallback(format!("{}: {why}", path.display())),
    }
}

/// Validate `(theme_id, mode)` against installed themes in `themes_dir` and
/// atomically replace `path`. Preserves any previous valid file if validation
/// or writing fails.
pub fn save_atomic(path: &Path, theme_id: &str, mode: Mode, themes_dir: &Path) -> Result<(), String> {
    let _ = resolve_installed_theme(theme_id, themes_dir)?;
    let body = format_toml(theme_id, mode)?;

    // Avoid churning the file when the persisted state already matches.
    if let Ok(existing) = std::fs::read_to_string(path)
        && let Ok(current) = parse(&existing)
        && current.theme_id == theme_id
        && current.mode == mode
    {
        return Ok(());
    }

    let parent = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    std::fs::create_dir_all(parent).map_err(|e| format!("creating {}: {e}", parent.display()))?;

    let tmp_name = format!(
        ".appearance.toml.tmp.{}",
        std::process::id()
    );
    let tmp = parent.join(tmp_name);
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
        f.write_all(body.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("writing temporary appearance file: {err}"));
    }
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("replacing {}: {err}", path.display()));
    }
    Ok(())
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
}
