//! FellowshipOS themes, read from the shared theme files.
//!
//! Shipped files live in `/usr/share/fellowship/themes` (or
//! `FELLOWSHIP_THEMES_DIR`, or `FELLOWSHIP_DEV_THEMES_DIR` for development
//! builds). User-owned themes live in `$XDG_DATA_HOME/fellowship/themes` (or
//! `FELLOWSHIP_USER_THEMES_DIR`). Each theme gives four base colours per mode
//! plus an optional wallpaper (omitted for palette-only solid desktop
//! themes); everything else is derived from those, and any derived colour can
//! be pinned to an exact value.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::Deserialize;

pub mod fonts;
pub mod greeter;
pub mod icons;
pub mod mode;
pub mod storage;
pub mod wallpaper;

pub use storage::{
    Collection, DeleteOutcome, FileStamp, ThemeProblem, applied_revision, apply_choice,
    bump_revision, copy_wallpaper_asset, delete_user, delete_user_theme_in, discover,
    discover_default, duplicate, duplicate_theme, file_stamp, find_by_id, prune_unused_wallpapers,
    rename_user, rename_user_theme, reserved_shipped_ids, revision_file, save_user,
    save_user_theme, slugify_id, unique_user_id, user_themes_dir, validate_id,
};

/// Current theme file format version. Files without `format_version` are
/// treated as version 1.
pub const FORMAT_VERSION: u32 = 1;

/// Where a theme came from. Shipped themes are read-only and their IDs are
/// reserved; user themes can be edited, renamed, duplicated, and deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeOrigin {
    Shipped,
    User,
}

/// A colour as 8-bit sRGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// The colour as 0.0–1.0 floats, in the order red, green, blue.
    pub fn to_f32(self) -> [f32; 3] {
        [self.0 as f32 / 255.0, self.1 as f32 / 255.0, self.2 as f32 / 255.0]
    }

    /// `#rrggbb`.
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// Parse `#RRGGBB` (case-insensitive hex).
    pub fn parse(s: &str) -> Option<Rgb> {
        let s = s.strip_prefix('#')?;
        if s.len() != 6 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let v = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        Some(Rgb(v(0)?, v(2)?, v(4)?))
    }

    /// This colour with `share` of `other` mixed in, rounded as the NAS
    /// build rounds (half up).
    pub fn mix(self, other: Rgb, share: f64) -> Rgb {
        let m = |a: u8, b: u8| {
            let v = a as f64 + (b as f64 - a as f64) * share;
            (v + 0.5).floor().clamp(0.0, 255.0) as u8
        };
        Rgb(m(self.0, other.0), m(self.1, other.1), m(self.2, other.2))
    }

    fn luminance(self) -> f64 {
        let ch = |v: u8| {
            let c = v as f64 / 255.0;
            if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(self.0) + 0.7152 * ch(self.1) + 0.0722 * ch(self.2)
    }

    /// WCAG contrast ratio between two colours.
    pub fn contrast(self, other: Rgb) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        let (hi, lo) = if a > b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Dark,
    Light,
}

impl Mode {
    /// The portal's `org.freedesktop.appearance color-scheme`: 1 prefers
    /// dark, 2 prefers light.
    pub fn color_scheme(self) -> u32 {
        match self {
            Mode::Dark => 1,
            Mode::Light => 2,
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Mode::Dark => "dark",
            Mode::Light => "light",
        })
    }
}

/// Validated base colours, optional wallpaper filename, and pin overrides for
/// one mode (`[dark]` or `[light]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModePalette {
    pub window: Rgb,
    pub panel: Rgb,
    pub text: Rgb,
    pub accent: Rgb,
    /// Relative filename inside `<theme_dir>/wallpapers/`, or `None` for a
    /// palette-only solid desktop colour.
    pub wallpaper: Option<String>,
    /// Optional exact overrides for derived slots (`[dark.pinned]` / `[light.pinned]`).
    pub pinned: BTreeMap<String, Rgb>,
}

/// Header probe read before strict v1 deserialization so future
/// `format_version` files report a clear version mismatch rather than an
/// unknown-field error.
#[derive(Debug, Deserialize)]
struct FormatHeader {
    format_version: Option<u32>,
}

/// One mode of a theme file, as written.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ModeFile {
    window: String,
    panel: String,
    text: String,
    accent: String,
    #[serde(default)]
    wallpaper: Option<String>,
    #[serde(default)]
    pinned: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeFile {
    format_version: Option<u32>,
    id: Option<String>,
    name: Option<String>,
    author: Option<String>,
    order: Option<i64>,
    #[serde(default)]
    login_wallpaper: Option<String>,
    dark: ModeFile,
    light: ModeFile,
}

/// A validated FellowshipOS theme, loaded from disk or constructed in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    /// Stable identifier, e.g. `silverwater` or `ocean-breeze`.
    pub id: String,
    pub name: String,
    pub author: Option<String>,
    pub format_version: u32,
    pub order: i64,
    pub origin: ThemeOrigin,
    /// Optional dedicated login and lock screen background filename inside
    /// `<theme_dir>/wallpapers/`. When `None`, the login and lock screens fall
    /// back to the default Fellowship archway artwork.
    login_wallpaper: Option<String>,
    dark: ModePalette,
    light: ModePalette,
    dir: PathBuf,
    source_path: Option<PathBuf>,
}

/// Every colour of one mode of a theme, pins applied. Names match the theme
/// files' pin names and the NAS desktop's CSS variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colours {
    pub desktop: Rgb,
    pub bg: Rgb,
    pub surface: Rgb,
    pub surface_sunk: Rgb,
    pub raised: Rgb,
    pub border: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub accent_text: Rgb,
    pub gold: Rgb,
    pub icon_label: Rgb,
    /// The taskbar, dark in either mode.
    pub bar: Rgb,
    pub bar_text: Rgb,
    pub bar_muted: Rgb,
    pub bar_border: Rgb,
    pub bar_hover: Rgb,
    pub bar_pressed: Rgb,
    pub bar_accent: Rgb,
    /// App icon tiles, dark in either mode.
    pub tile_top: Rgb,
    pub tile_bottom: Rgb,
    /// Verdicts (a check passed, a warning, a failure), pulled toward the
    /// accent and made readable on panel and window.
    pub good: Rgb,
    pub warning: Rgb,
    pub bad: Rgb,
}

impl Colours {
    /// All valid `[*.pinned]` slot names.
    pub const PIN_NAMES: [&'static str; 24] = [
        "desktop",
        "bg",
        "surface",
        "surface-sunk",
        "raised",
        "border",
        "text",
        "muted",
        "accent",
        "accent-text",
        "gold",
        "icon-label",
        "bar",
        "bar-text",
        "bar-muted",
        "bar-border",
        "bar-hover",
        "bar-pressed",
        "bar-accent",
        "tile-top",
        "tile-bottom",
        "good",
        "warning",
        "bad",
    ];

    /// Whether a pin slot belongs only in `[dark.pinned]` (bars and tiles are
    /// dark in either mode).
    pub fn is_dark_only(name: &str) -> bool {
        name.starts_with("bar") || name.starts_with("tile")
    }

    /// Whether `name` is a recognized pin slot name.
    pub fn is_valid_pin(name: &str) -> bool {
        Self::PIN_NAMES.contains(&name)
    }

    fn slot(&mut self, name: &str) -> Option<&mut Rgb> {
        Some(match name {
            "desktop" => &mut self.desktop,
            "bg" => &mut self.bg,
            "surface" => &mut self.surface,
            "surface-sunk" => &mut self.surface_sunk,
            "raised" => &mut self.raised,
            "border" => &mut self.border,
            "text" => &mut self.text,
            "muted" => &mut self.muted,
            "accent" => &mut self.accent,
            "accent-text" => &mut self.accent_text,
            "gold" => &mut self.gold,
            "icon-label" => &mut self.icon_label,
            "bar" => &mut self.bar,
            "bar-text" => &mut self.bar_text,
            "bar-muted" => &mut self.bar_muted,
            "bar-border" => &mut self.bar_border,
            "bar-hover" => &mut self.bar_hover,
            "bar-pressed" => &mut self.bar_pressed,
            "bar-accent" => &mut self.bar_accent,
            "tile-top" => &mut self.tile_top,
            "tile-bottom" => &mut self.tile_bottom,
            "good" => &mut self.good,
            "warning" => &mut self.warning,
            "bad" => &mut self.bad,
            _ => return None,
        })
    }

    /// Every colour by its theme-file name, for comparing with the NAS build.
    pub fn named(&self) -> Vec<(&'static str, Rgb)> {
        let mut copy = *self;
        Self::PIN_NAMES
            .into_iter()
            .map(|n| (n, *copy.slot(n).unwrap()))
            .collect()
    }
}

/// Fellowship's own status colours, as Chris chose them. Other themes work
/// theirs out from these and their accent (`Colours::good` and the rest).
#[derive(Debug, Clone, Copy)]
pub struct Status {
    pub good: Rgb,
    pub warning: Rgb,
    pub bad: Rgb,
}

pub const STATUS_DARK: Status = Status {
    good: Rgb(0x86, 0xB8, 0x8A),
    warning: Rgb(0xE0, 0xA4, 0x52),
    bad: Rgb(0xD8, 0x76, 0x67),
};

pub const STATUS_LIGHT: Status = Status {
    good: Rgb(0x3F, 0x7A, 0x46),
    warning: Rgb(0x9A, 0x63, 0x16),
    bad: Rgb(0xA8, 0x46, 0x3A),
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn err(msg: impl Into<String>) -> Error {
    Error(msg.into())
}

/// A copy of fellowship-desktop's themes/fellowship.toml, for
/// `Theme::builtin`. The desktop's tests check that the two still match.
pub const BUILTIN_FELLOWSHIP: &str = include_str!("../data/fellowship.toml");

fn parse_mode_file(id: &str, mode: Mode, file: ModeFile) -> Result<ModePalette, Error> {
    let colour = |key: &str, v: &str| {
        Rgb::parse(v).ok_or_else(|| err(format!("{id}: [{mode}] {key} = \"{v}\" isn't a #RRGGBB colour")))
    };
    let window = colour("window", &file.window)?;
    let panel = colour("panel", &file.panel)?;
    let text = colour("text", &file.text)?;
    let accent = colour("accent", &file.accent)?;

    let wallpaper = file
        .wallpaper
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(ref w) = wallpaper {
        storage::validate_wallpaper_name(w).map_err(|e| err(format!("{id}: [{mode}] {e}")))?;
    }

    let mut pinned = BTreeMap::new();
    for (name, value) in file.pinned {
        if !Colours::is_valid_pin(&name) {
            return Err(err(format!("{id}: [{mode}.pinned] {name} isn't a theme colour")));
        }
        if mode == Mode::Light && Colours::is_dark_only(&name) {
            return Err(err(format!("{id}: [light.pinned] {name} belongs in [dark.pinned]")));
        }
        let rgb = Rgb::parse(&value).ok_or_else(|| {
            err(format!("{id}: [{mode}.pinned] {name} = \"{value}\" isn't a #RRGGBB colour"))
        })?;
        pinned.insert(name, rgb);
    }

    Ok(ModePalette { window, panel, text, accent, wallpaper, pinned })
}

fn default_id_from_path(path: &Path) -> Result<String, Error> {
    if path.file_name().and_then(|n| n.to_str()) == Some("theme.toml") {
        path.parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .map(str::to_string)
            .ok_or_else(|| err(format!("{}: cannot determine theme id from folder", path.display())))
    } else {
        path.file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_string)
            .ok_or_else(|| err(format!("{}: not a theme file name", path.display())))
    }
}

impl Theme {
    /// Construct a validated in-memory theme (e.g. inside Theme Studio before saving).
    pub fn new(
        id: String,
        name: String,
        author: Option<String>,
        dark: ModePalette,
        light: ModePalette,
        dir: PathBuf,
        origin: ThemeOrigin,
    ) -> Result<Theme, Error> {
        let theme = Theme {
            id,
            name,
            author,
            format_version: FORMAT_VERSION,
            order: 99,
            origin,
            login_wallpaper: None,
            dark,
            light,
            dir,
            source_path: None,
        };
        theme.validate()?;
        Ok(theme)
    }

    /// Load a theme file, defaulting its origin to [`ThemeOrigin::Shipped`].
    pub fn load(path: &Path) -> Result<Theme, Error> {
        Self::load_with_origin(path, ThemeOrigin::Shipped)
    }

    /// Load a theme file with an explicit [`ThemeOrigin`].
    pub fn load_with_origin(path: &Path, origin: ThemeOrigin) -> Result<Theme, Error> {
        let default_id = default_id_from_path(path)?;
        let text =
            std::fs::read_to_string(path).map_err(|e| err(format!("{}: {e}", path.display())))?;
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut theme = Self::parse_str(&text, default_id, dir, origin)
            .map_err(|e| err(format!("{}: {e}", path.display())))?;
        theme.source_path = Some(path.to_path_buf());
        Ok(theme)
    }

    /// Parse a theme definition from TOML text. Unversioned files are treated
    /// as `format_version = 1`.
    pub fn parse_str(
        text: &str,
        default_id: String,
        dir: PathBuf,
        origin: ThemeOrigin,
    ) -> Result<Theme, Error> {
        let header: FormatHeader = toml::from_str(text).map_err(|e| err(e.to_string()))?;
        if let Some(v) = header.format_version
            && (v == 0 || v > FORMAT_VERSION)
        {
            return Err(err(format!(
                "unsupported format_version {v} (supported: 1..={FORMAT_VERSION})"
            )));
        }

        let file: ThemeFile = toml::from_str(text).map_err(|e| err(e.to_string()))?;
        let format_version = file.format_version.unwrap_or(1);
        let id = file
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or(default_id);
        validate_id(&id)?;

        let name = file
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| id.clone());
        let author = file
            .author
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let login_wallpaper = file
            .login_wallpaper
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref w) = login_wallpaper {
            storage::validate_wallpaper_name(w)
                .map_err(|e| err(format!("{id}: login_wallpaper {e}")))?;
        }

        let dark = parse_mode_file(&id, Mode::Dark, file.dark)?;
        let light = parse_mode_file(&id, Mode::Light, file.light)?;

        let theme = Theme {
            id,
            name,
            author,
            format_version,
            order: file.order.unwrap_or(99),
            origin,
            login_wallpaper,
            dark,
            light,
            dir,
            source_path: None,
        };
        theme.validate()?;
        Ok(theme)
    }

    /// Fellowship as built into the program: what is drawn when no theme file
    /// can be read at all, so a missing or broken theme folder costs the
    /// wallpaper, not the session. A test keeps it the same as the shared file.
    pub fn builtin() -> Theme {
        Self::parse_str(BUILTIN_FELLOWSHIP, "fellowship".into(), themes_dir(), ThemeOrigin::Shipped)
            .expect("the built-in Fellowship theme is checked by the tests")
    }

    /// Whether this theme comes from the read-only shipped directory.
    pub fn is_shipped(&self) -> bool {
        self.origin == ThemeOrigin::Shipped
    }

    /// Whether this theme belongs to the user's editable collection.
    pub fn is_user(&self) -> bool {
        self.origin == ThemeOrigin::User
    }

    pub fn dark(&self) -> &ModePalette {
        &self.dark
    }

    pub fn light(&self) -> &ModePalette {
        &self.light
    }

    pub fn dark_mut(&mut self) -> &mut ModePalette {
        &mut self.dark
    }

    pub fn light_mut(&mut self) -> &mut ModePalette {
        &mut self.light
    }

    pub fn mode_palette(&self, mode: Mode) -> &ModePalette {
        match mode {
            Mode::Dark => &self.dark,
            Mode::Light => &self.light,
        }
    }

    pub fn mode_palette_mut(&mut self, mode: Mode) -> &mut ModePalette {
        match mode {
            Mode::Dark => &mut self.dark,
            Mode::Light => &mut self.light,
        }
    }

    /// Set or clear a mode's wallpaper filename (validating filename safety).
    pub fn set_mode_wallpaper(&mut self, mode: Mode, filename: Option<String>) -> Result<(), Error> {
        let cleaned = filename.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        if let Some(ref name) = cleaned {
            storage::validate_wallpaper_name(name)?;
        }
        self.mode_palette_mut(mode).wallpaper = cleaned;
        Ok(())
    }

    /// Relative filename of this theme's dedicated login/lock screen background
    /// inside `<theme_dir>/wallpapers/`, if set.
    pub fn login_wallpaper_name(&self) -> Option<&str> {
        self.login_wallpaper.as_deref()
    }

    /// Full path to this theme's dedicated login/lock screen background, if set.
    /// When `None`, the login and lock screens fall back to the default
    /// Fellowship archway artwork.
    pub fn login_wallpaper(&self) -> Option<PathBuf> {
        self.login_wallpaper
            .as_deref()
            .map(|name| self.dir.join("wallpapers").join(name))
    }

    /// Set or clear this theme's dedicated login/lock screen background filename
    /// (validating filename safety).
    pub fn set_login_wallpaper(&mut self, filename: Option<String>) -> Result<(), Error> {
        let cleaned = filename.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        if let Some(ref name) = cleaned {
            storage::validate_wallpaper_name(name)?;
        }
        self.login_wallpaper = cleaned;
        Ok(())
    }

    /// Base directory containing this theme's `wallpapers/` folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Path to the `.toml` file this theme was loaded from, if loaded from disk.
    pub fn source_path(&self) -> Option<&Path> {
        self.source_path.as_deref()
    }

    /// Validate metadata, pin slot names, dark-only pin placement, and
    /// wallpaper filenames. Does not enforce WCAG readability (see [`problems`]).
    pub fn validate(&self) -> Result<(), Error> {
        validate_id(&self.id)?;
        if self.name.trim().is_empty() {
            return Err(err(format!("{}: theme name cannot be empty", self.id)));
        }
        if self.format_version == 0 || self.format_version > FORMAT_VERSION {
            return Err(err(format!(
                "{}: unsupported format_version {} (supported: 1..={FORMAT_VERSION})",
                self.id, self.format_version
            )));
        }
        if let Some(ref w) = self.login_wallpaper {
            storage::validate_wallpaper_name(w)
                .map_err(|e| err(format!("{}: login_wallpaper {e}", self.id)))?;
        }
        for (mode, palette) in [(Mode::Dark, &self.dark), (Mode::Light, &self.light)] {
            if let Some(ref w) = palette.wallpaper {
                storage::validate_wallpaper_name(w)
                    .map_err(|e| err(format!("{}: [{mode}] {e}", self.id)))?;
            }
            for name in palette.pinned.keys() {
                if !Colours::is_valid_pin(name) {
                    return Err(err(format!(
                        "{}: [{mode}.pinned] {name} isn't a theme colour",
                        self.id
                    )));
                }
                if mode == Mode::Light && Colours::is_dark_only(name) {
                    return Err(err(format!(
                        "{}: [light.pinned] {name} belongs in [dark.pinned]",
                        self.id
                    )));
                }
            }
        }
        Ok(())
    }

    /// Serialize this theme to canonical v1 TOML text.
    pub fn to_toml(&self) -> Result<String, Error> {
        self.validate()?;
        storage::format_theme_toml(self)
    }

    /// Every colour for one mode, with derived slots and pins applied.
    pub fn colours(&self, mode: Mode) -> Colours {
        let m = self.mode_palette(mode);
        let d = &self.dark;
        let (window, panel, text, accent) = (m.window, m.panel, m.text, m.accent);
        let (dwindow, dpanel, dtext, daccent) = (d.window, d.panel, d.text, d.accent);
        let light = mode == Mode::Light;

        let mut c = Colours {
            desktop: window,
            bg: window,
            surface: panel,
            surface_sunk: if light { window.mix(text, 0.04) } else { window.mix(panel, 0.5) },
            raised: if light { window.mix(text, 0.09) } else { panel.mix(text, 0.09) },
            border: if light { window.mix(text, 0.22) } else { panel.mix(text, 0.22) },
            text,
            muted: text.mix(panel, if light { 0.22 } else { 0.3 }),
            accent,
            accent_text: if light { panel } else { window },
            gold: accent,
            icon_label: text,
            bar: dwindow,
            bar_text: dtext,
            bar_muted: dtext.mix(dwindow, 0.3),
            bar_border: dpanel.mix(dtext, 0.22),
            bar_hover: dpanel,
            bar_pressed: dpanel.mix(dtext, 0.09),
            bar_accent: daccent,
            tile_top: dpanel.mix(dtext, 0.12),
            tile_bottom: dpanel,
            good: Rgb(0, 0, 0),
            warning: Rgb(0, 0, 0),
            bad: Rgb(0, 0, 0),
        };

        // Status follows the theme (Chris, 2026-11-17): the anchors pulled
        // toward the accent, good most and bad least, then made readable.
        let (good, warning, bad) = if light {
            (STATUS_LIGHT.good, STATUS_LIGHT.warning, STATUS_LIGHT.bad)
        } else {
            (STATUS_DARK.good, STATUS_DARK.warning, STATUS_DARK.bad)
        };
        let readable = |colour: Rgb| {
            let mut out = colour;
            for _ in 0..24 {
                if out.contrast(panel) >= 4.5 && out.contrast(window) >= 4.5 {
                    break;
                }
                out = out.mix(text, 0.08);
            }
            out
        };
        c.good = readable(good.mix(accent, 0.4));
        c.warning = readable(warning.mix(accent, 0.3));
        c.bad = readable(bad.mix(accent, 0.2));

        // The taskbar and tiles are dark in either mode, so their pins come
        // from [dark.pinned].
        for (name, rgb) in &self.dark.pinned {
            if (Colours::is_dark_only(name) || mode == Mode::Dark)
                && let Some(slot) = c.slot(name)
            {
                *slot = *rgb;
            }
        }
        if light {
            for (name, rgb) in &self.light.pinned {
                if !Colours::is_dark_only(name)
                    && let Some(slot) = c.slot(name)
                {
                    *slot = *rgb;
                }
            }
        }
        c
    }

    /// The wallpaper for one mode, or `None` for a palette-only theme that
    /// draws a solid desktop colour.
    pub fn wallpaper(&self, mode: Mode) -> Option<PathBuf> {
        self.mode_palette(mode)
            .wallpaper
            .as_deref()
            .map(|name| self.dir.join("wallpapers").join(name))
    }

    /// Resolve this theme's login/lock screen background, falling back to the
    /// default Fellowship archway artwork (`default_login_wallpaper()`) when
    /// this theme does not declare one or its file is missing.
    pub fn resolved_login_wallpaper(&self) -> PathBuf {
        if let Some(path) = self.login_wallpaper()
            && path.is_file()
        {
            return path;
        }
        default_login_wallpaper()
    }

    /// Text that would be hard to read (below 4.5:1), as the NAS build checks.
    pub fn problems(&self) -> Vec<String> {
        let mut found = Vec::new();
        for mode in [Mode::Light, Mode::Dark] {
            let c = self.colours(mode);
            for (what, fg, bg) in [
                ("text on panel", c.text, c.surface),
                ("text on window", c.text, c.bg),
                ("muted on panel", c.muted, c.surface),
                ("muted on window", c.muted, c.bg),
                ("accent text on accent", c.accent_text, c.accent),
                ("taskbar text", c.bar_text, c.bar),
                ("taskbar muted", c.bar_muted, c.bar),
                ("good on panel", c.good, c.surface),
                ("warning on panel", c.warning, c.surface),
                ("bad on panel", c.bad, c.surface),
            ] {
                let ratio = fg.contrast(bg);
                if ratio < 4.5 {
                    found.push(format!("{} {mode}: {what} is {ratio:.2}:1", self.id));
                }
            }
        }
        found
    }
}

/// Where the shipped theme files are: `FELLOWSHIP_THEMES_DIR`, the installed
/// `/usr/share/fellowship/themes`, or, for a development build, the folder
/// `FELLOWSHIP_DEV_THEMES_DIR` named when this was compiled
/// (fellowship-desktop's `.cargo/config.toml` names its `themes/`).
pub fn themes_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("FELLOWSHIP_THEMES_DIR") {
        return PathBuf::from(dir);
    }
    let installed = PathBuf::from("/usr/share/fellowship/themes");
    if installed.is_dir() {
        return installed;
    }
    option_env!("FELLOWSHIP_DEV_THEMES_DIR").map_or(installed, PathBuf::from)
}

/// Every theme in a single folder, Fellowship first, then by `order` and id.
/// Fails on the first broken file; use [`discover`] when loading user themes
/// alongside shipped ones so one broken file does not hide the collection.
pub fn all(dir: &Path) -> Result<Vec<Theme>, Error> {
    let entries = std::fs::read_dir(dir).map_err(|e| err(format!("{}: {e}", dir.display())))?;
    let mut themes = Vec::new();
    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        if path.extension().and_then(|e| e.to_str()) == Some("toml") {
            themes.push(Theme::load(&path)?);
        }
    }
    themes.sort_by(|a, b| {
        (a.id != "fellowship", a.order, &a.id).cmp(&(b.id != "fellowship", b.order, &b.id))
    });
    Ok(themes)
}

/// The theme chosen for this session: `FELLOWSHIP_THEME`, else the name in
/// `~/.config/fellowship/theme`, else Fellowship.
pub fn chosen_id() -> String {
    if let Some(id) = env_override() {
        return id;
    }
    choice_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "fellowship".to_string())
}

/// The session's theme and, when the chosen one could not be used, why.
pub type Current = std::sync::Arc<(Theme, Option<String>)>;

#[derive(Debug, Clone)]
struct LoadedState {
    current: Current,
    chosen_id: String,
    revision: Option<String>,
}

fn state_cell() -> &'static RwLock<Option<LoadedState>> {
    static STATE: RwLock<Option<LoadedState>> = RwLock::new(None);
    &STATE
}

fn load_state() -> LoadedState {
    let chosen = chosen_id();
    let revision = applied_revision();
    let current = std::sync::Arc::new(load_chosen(&chosen));
    LoadedState { current, chosen_id: chosen, revision }
}

/// The session's theme, loaded on first use and again after [`reload`].
/// Searches shipped themes first (their IDs are reserved), then user themes,
/// falling back to Fellowship if the chosen one is missing or broken, and to
/// the built-in copy of Fellowship if the shipped folder has none either.
pub fn current() -> Current {
    if let Some(state) = state_cell().read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return state.current.clone();
    }
    let mut cell = state_cell().write().unwrap_or_else(|e| e.into_inner());
    cell.get_or_insert_with(load_state).current.clone()
}

fn mode_cell() -> &'static RwLock<Option<Mode>> {
    static MODE: RwLock<Option<Mode>> = RwLock::new(None);
    &MODE
}

/// The session's mode, dark or light: worked out on first use and again by
/// [`reload`], so everything drawn between two reloads agrees. [`mode::now`]
/// says what it should be this minute; a program that sees the two differ
/// reloads.
pub fn mode() -> Mode {
    if let Some(mode) = *mode_cell().read().unwrap_or_else(|e| e.into_inner()) {
        return mode;
    }
    *mode_cell().write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(mode::now)
}

/// The session theme's colours in the session's mode.
pub fn colours() -> Colours {
    current().0.colours(mode())
}

/// The wallpaper to show: the one chosen in Settings while its picture is
/// there, else the session theme's own for the session's mode, or `None` when
/// the active theme is palette-only (solid desktop colour).
pub fn wallpaper() -> Option<PathBuf> {
    match wallpaper::saved().usable_picture() {
        Some(p) => Some(p.to_path_buf()),
        None => current().0.wallpaper(mode()),
    }
}

/// How the wallpaper meets the screen, as chosen in Settings.
pub fn wallpaper_fit() -> wallpaper::Fit {
    wallpaper::saved().fit
}

/// Whether Settings or Theme Studio applied a new theme, revision, mode, text
/// choice, or icon set since they were last read.
///
/// Saving edits to a user theme without applying does *not* bump the revision,
/// so polling apps stay untouched until Apply.
pub fn choices_changed() -> bool {
    let theme_or_rev_changed = {
        let guard = state_cell().read().unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            Some(state) => {
                state.chosen_id != chosen_id() || state.revision != applied_revision()
            }
            None => false,
        }
    };
    theme_or_rev_changed
        || mode::now() != mode()
        || fonts::saved() != fonts::current()
        || icons::saved() != icons::current()
}

/// Read the chosen theme, applied revision, mode, text choice and icon set
/// again, after Settings/Studio changed them or the day turned. Returns the
/// theme now in use.
pub fn reload() -> Current {
    *mode_cell().write().unwrap_or_else(|e| e.into_inner()) = Some(mode::now());
    fonts::reload();
    icons::reload();
    let fresh = load_state();
    let current = fresh.current.clone();
    *state_cell().write().unwrap_or_else(|e| e.into_inner()) = Some(fresh);
    current
}

fn load_chosen(id: &str) -> (Theme, Option<String>) {
    let shipped = themes_dir();
    let user = user_themes_dir();
    match find_by_id(id, &shipped, user.as_deref()) {
        Ok(theme) => (theme, None),
        Err(why) => match Theme::load_with_origin(&shipped.join("fellowship.toml"), ThemeOrigin::Shipped) {
            Ok(fallback) => (fallback, Some(format!("theme {id} unusable, using Fellowship: {why}"))),
            Err(also) => (
                Theme::builtin(),
                Some(format!(
                    "theme {id} unusable ({why}), and so is the Fellowship file ({also}); \
                     using the built-in Fellowship colours"
                )),
            ),
        },
    }
}

/// The file that names the chosen theme: `~/.config/fellowship/theme`.
pub fn choice_file() -> Option<PathBuf> {
    config_home().map(|c| c.join("fellowship/theme"))
}

/// Whether `FELLOWSHIP_THEME` overrides the file for this session.
pub fn env_override() -> Option<String> {
    std::env::var("FELLOWSHIP_THEME").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|d| !d.as_os_str().is_empty())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

pub fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|d| !d.as_os_str().is_empty())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

/// Default FellowshipOS login and lock screen archway artwork path inside
/// `themes_dir()`.
pub fn default_login_wallpaper() -> PathBuf {
    themes_dir().join("wallpapers").join("fellowship-login.jpg")
}

/// The FellowshipOS tree, used on the panel's Apps button. It belongs to the
/// desktop, not a theme, so it lives in fellowship-desktop's assets: installed,
/// from `FELLOWSHIP_DATA_DIR`, or for a development build from the folder
/// `FELLOWSHIP_DEV_DATA_DIR` named when this was compiled.
pub fn logo() -> PathBuf {
    let installed = PathBuf::from("/usr/share/fellowship/icons/fellowship-tree.png");
    if let Some(dir) = std::env::var_os("FELLOWSHIP_DATA_DIR") {
        return PathBuf::from(dir).join("icons/fellowship-tree.png");
    }
    if installed.exists() {
        return installed;
    }
    option_env!("FELLOWSHIP_DEV_DATA_DIR")
        .map_or(installed, |dir| PathBuf::from(dir).join("icons/fellowship-tree.png"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_fellowship_reads() {
        let builtin = Theme::builtin();
        assert_eq!(builtin.id, "fellowship");
        assert_eq!(builtin.format_version, 1);
        assert!(builtin.is_shipped());
        assert!(builtin.wallpaper(Mode::Dark).is_some());
        assert!(builtin.wallpaper(Mode::Light).is_some());
        assert_eq!(builtin.login_wallpaper_name(), Some("fellowship-login.jpg"));
    }

    #[test]
    fn login_wallpaper_validates_and_round_trips() {
        let mut t = Theme::builtin();
        assert!(t.set_login_wallpaper(Some("../evil.jpg".into())).is_err());
        t.set_login_wallpaper(Some("gate.png".into())).unwrap();
        assert_eq!(t.login_wallpaper_name(), Some("gate.png"));
        let toml_text = t.to_toml().unwrap();
        assert!(toml_text.contains("login_wallpaper = \"gate.png\""));
        let reparsed = Theme::parse_str(&toml_text, "fellowship".into(), t.dir().to_path_buf(), ThemeOrigin::User).unwrap();
        assert_eq!(reparsed.login_wallpaper_name(), Some("gate.png"));

        t.set_login_wallpaper(None).unwrap();
        let toml_text = t.to_toml().unwrap();
        assert!(!toml_text.contains("login_wallpaper"));
        assert_eq!(t.resolved_login_wallpaper(), default_login_wallpaper());
    }

    #[test]
    fn bad_pins_are_refused() {
        let dir = std::env::temp_dir().join(format!("fellowship-theme-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("broken.toml");
        std::fs::write(
            &path,
            "[dark]\nwindow=\"#000000\"\npanel=\"#111111\"\ntext=\"#ffffff\"\naccent=\"#888888\"\nwallpaper=\"x.jpg\"\n\
             [dark.pinned]\nnot-a-colour=\"#123456\"\n\
             [light]\nwindow=\"#ffffff\"\npanel=\"#eeeeee\"\ntext=\"#000000\"\naccent=\"#444444\"\nwallpaper=\"x.jpg\"\n",
        )
        .unwrap();
        let e = Theme::load(&path).unwrap_err();
        assert!(e.0.contains("not-a-colour isn't a theme colour"), "{e}");
        std::fs::remove_dir_all(dir).ok();
    }
}
