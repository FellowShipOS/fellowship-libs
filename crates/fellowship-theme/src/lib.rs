//! FellowshipOS themes, read from the shared theme files.
//!
//! The files live in this repository under `themes/` and are installed to
//! `/usr/share/fellowship/themes`. The installer page reads the same files
//! with the same rules (`image/installer/web/themes.mjs`); `themes/README.md`
//! is the rulebook both follow. FellowshipOS and FellowshipNAS keep their own
//! copies. Each theme gives four colours per mode
//! plus a wallpaper, everything else is worked out from those, and a theme
//! can pin any worked-out colour to an exact value.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::Deserialize;

pub mod fonts;
pub mod icons;
pub mod greeter;
pub mod mode;
pub mod wallpaper;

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

    fn parse(s: &str) -> Option<Rgb> {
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

/// One mode of a theme file, as written.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ModeFile {
    window: String,
    panel: String,
    text: String,
    accent: String,
    wallpaper: String,
    #[serde(default)]
    pinned: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeFile {
    name: Option<String>,
    order: Option<i64>,
    dark: ModeFile,
    light: ModeFile,
}

/// A theme read from its file.
#[derive(Debug, Clone)]
pub struct Theme {
    /// The file name without `.toml`, e.g. `silverwater`.
    pub id: String,
    pub name: String,
    pub order: i64,
    dark: ModeFile,
    light: ModeFile,
    dir: PathBuf,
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
        [
            "desktop", "bg", "surface", "surface-sunk", "raised", "border", "text", "muted", "accent",
            "accent-text", "gold", "icon-label", "bar", "bar-text", "bar-muted", "bar-border", "bar-hover",
            "bar-pressed", "bar-accent", "tile-top", "tile-bottom", "good", "warning", "bad",
        ]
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

#[derive(Debug)]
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

/// A copy of themes/fellowship.toml, for `Theme::builtin`.
const BUILTIN_FELLOWSHIP: &str = include_str!("../../../assets/themes/fellowship.toml");

fn is_dark_only(name: &str) -> bool {
    name.starts_with("bar") || name.starts_with("tile")
}

impl Theme {
    pub fn load(path: &Path) -> Result<Theme, Error> {
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| err(format!("{}: not a theme file name", path.display())))?
            .to_string();
        let text = std::fs::read_to_string(path).map_err(|e| err(format!("{}: {e}", path.display())))?;
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        Self::parse(&text, id, dir).map_err(|e| err(format!("{}: {e}", path.display())))
    }

    /// Fellowship as built into the program: what is drawn when no theme file
    /// can be read at all, so a missing or broken theme folder costs the
    /// wallpaper, not the session. A test keeps it the same as the shared file.
    pub fn builtin() -> Theme {
        Self::parse(BUILTIN_FELLOWSHIP, "fellowship".into(), themes_dir())
            .expect("the built-in Fellowship theme is checked by the tests")
    }

    fn parse(text: &str, id: String, dir: PathBuf) -> Result<Theme, Error> {
        let file: ThemeFile = toml::from_str(text).map_err(|e| err(e.to_string()))?;
        let theme = Theme {
            name: file.name.clone().unwrap_or_else(|| id.clone()),
            order: file.order.unwrap_or(99),
            id,
            dark: file.dark,
            light: file.light,
            dir,
        };
        // Check everything once, so a broken file fails here, not mid-draw.
        theme.try_colours(Mode::Dark)?;
        theme.try_colours(Mode::Light)?;
        Ok(theme)
    }

    fn mode(&self, mode: Mode) -> &ModeFile {
        match mode {
            Mode::Dark => &self.dark,
            Mode::Light => &self.light,
        }
    }

    fn four(&self, mode: Mode) -> Result<[Rgb; 4], Error> {
        let m = self.mode(mode);
        let p = |key: &str, v: &str| {
            Rgb::parse(v).ok_or_else(|| err(format!("{}: [{mode}] {key} = \"{v}\" isn't a #RRGGBB colour", self.id)))
        };
        Ok([p("window", &m.window)?, p("panel", &m.panel)?, p("text", &m.text)?, p("accent", &m.accent)?])
    }

    fn try_colours(&self, mode: Mode) -> Result<Colours, Error> {
        let [window, panel, text, accent] = self.four(mode)?;
        let [dwindow, dpanel, dtext, daccent] = self.four(Mode::Dark)?;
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
            (Rgb(0x3f, 0x7a, 0x46), Rgb(0x9a, 0x63, 0x16), Rgb(0xa8, 0x46, 0x3a))
        } else {
            (Rgb(0x86, 0xb8, 0x8a), Rgb(0xe0, 0xa4, 0x52), Rgb(0xd8, 0x76, 0x67))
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

        let mut pin = |table: Mode, name: &str, value: &str| -> Result<(), Error> {
            let rgb = Rgb::parse(value)
                .ok_or_else(|| err(format!("{}: [{table}.pinned] {name} = \"{value}\" isn't a #RRGGBB colour", self.id)))?;
            let slot = c
                .slot(name)
                .ok_or_else(|| err(format!("{}: [{table}.pinned] {name} isn't a theme colour", self.id)))?;
            *slot = rgb;
            Ok(())
        };
        // The taskbar and tiles are dark in either mode, so their pins come
        // from [dark.pinned].
        for (name, value) in &self.dark.pinned {
            if is_dark_only(name) || mode == Mode::Dark {
                pin(Mode::Dark, name, value)?;
            }
        }
        if light {
            for (name, value) in &self.light.pinned {
                if is_dark_only(name) {
                    return Err(err(format!("{}: [light.pinned] {name} belongs in [dark.pinned]", self.id)));
                }
                pin(Mode::Light, name, value)?;
            }
        }
        Ok(c)
    }

    /// Every colour for one mode.
    pub fn colours(&self, mode: Mode) -> Colours {
        // Checked when the theme was loaded.
        self.try_colours(mode).expect("theme checked at load")
    }

    /// The wallpaper for one mode.
    pub fn wallpaper(&self, mode: Mode) -> PathBuf {
        self.dir.join("wallpapers").join(&self.mode(mode).wallpaper)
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

/// Where the theme files are: `FELLOWSHIP_THEMES_DIR`, the installed
/// `/usr/share/fellowship/themes`, or, for a development build, this
/// repository's `themes/`.
pub fn themes_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("FELLOWSHIP_THEMES_DIR") {
        return PathBuf::from(dir);
    }
    let installed = PathBuf::from("/usr/share/fellowship/themes");
    if installed.is_dir() {
        return installed;
    }
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../themes"))
}

/// Every theme in a folder, Fellowship first, then by `order` and name.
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

fn current_cell() -> &'static RwLock<Option<Current>> {
    static CURRENT: RwLock<Option<Current>> = RwLock::new(None);
    &CURRENT
}

/// The session's theme, loaded on first use and again after [`reload`].
/// Falls back to Fellowship if the chosen one is missing or broken, and to
/// the built-in copy of Fellowship if the theme folder has none either; the
/// message says why, for the log.
pub fn current() -> Current {
    if let Some(theme) = current_cell().read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return theme.clone();
    }
    let mut cell = current_cell().write().unwrap_or_else(|e| e.into_inner());
    cell.get_or_insert_with(|| std::sync::Arc::new(load_chosen())).clone()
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
/// there, else the session theme's own for the session's mode.
pub fn wallpaper() -> PathBuf {
    match wallpaper::saved().usable_picture() {
        Some(p) => p.to_path_buf(),
        None => current().0.wallpaper(mode()),
    }
}

/// How the wallpaper meets the screen, as chosen in Settings.
pub fn wallpaper_fit() -> wallpaper::Fit {
    wallpaper::saved().fit
}

/// Whether Settings saved a new text choice or icon set since they were last
/// read: apps that poll call this on their tick and [`reload`] when it says so.
pub fn choices_changed() -> bool {
    fonts::saved() != fonts::current() || icons::saved() != icons::current()
}

/// Read the chosen theme, mode, text choice and icon set again, after Settings changed
/// them or the day turned. Returns the theme now in use.
pub fn reload() -> Current {
    *mode_cell().write().unwrap_or_else(|e| e.into_inner()) = Some(mode::now());
    fonts::reload();
    icons::reload();
    let fresh: Current = std::sync::Arc::new(load_chosen());
    *current_cell().write().unwrap_or_else(|e| e.into_inner()) = Some(fresh.clone());
    fresh
}

fn load_chosen() -> (Theme, Option<String>) {
    let dir = themes_dir();
    let id = chosen_id();
    match Theme::load(&dir.join(format!("{id}.toml"))) {
        Ok(theme) => (theme, None),
        Err(why) => match Theme::load(&dir.join("fellowship.toml")) {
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

/// The FellowshipOS tree, used on the panel's Apps button. It belongs to the
/// desktop, not a theme, so it lives in this repository's assets.
pub fn logo() -> PathBuf {
    let installed = PathBuf::from("/usr/share/fellowship/icons/fellowship-tree.png");
    if let Some(dir) = std::env::var_os("FELLOWSHIP_DATA_DIR") {
        return PathBuf::from(dir).join("icons/fellowship-tree.png");
    }
    if installed.exists() {
        return installed;
    }
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons/fellowship-tree.png"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The theme files, from this repository's `themes/` or from
    /// `/usr/share/fellowship/themes`. The tests that read them step aside
    /// when neither is there.
    fn dev_themes() -> Option<Vec<Theme>> {
        let dir = themes_dir();
        if !dir.is_dir() {
            eprintln!("no theme files at {}, skipping", dir.display());
            return None;
        }
        Some(all(&dir).expect("the theme files in this repository"))
    }

    #[test]
    fn every_theme_reads_and_is_readable() {
        let Some(themes) = dev_themes() else { return };
        assert_eq!(themes[0].id, "fellowship", "Fellowship comes first");
        assert!(themes.len() >= 4);
        for theme in &themes {
            assert!(theme.problems().is_empty(), "{:?}", theme.problems());
            for mode in [Mode::Dark, Mode::Light] {
                assert!(theme.wallpaper(mode).exists(), "{} {mode} wallpaper missing", theme.id);
            }
        }
    }

    #[test]
    fn fellowship_keeps_chris_colours() {
        let Some(themes) = dev_themes() else { return };
        let f = themes.into_iter().find(|t| t.id == "fellowship").unwrap();
        let d = f.colours(Mode::Dark);
        assert_eq!(d.bg, Rgb(0x10, 0x1A, 0x17)); // midnight forest
        assert_eq!(d.surface, Rgb(0x1B, 0x29, 0x23)); // dark pine
        assert_eq!(d.raised, Rgb(0x29, 0x39, 0x2F)); // moss charcoal
        assert_eq!(d.border, Rgb(0x40, 0x52, 0x47)); // weathered green
        assert_eq!(d.text, Rgb(0xEF, 0xE7, 0xD5)); // pale parchment
        assert_eq!(d.muted, Rgb(0xB7, 0xB2, 0x9E)); // muted linen
        assert_eq!(d.accent, Rgb(0xC5, 0xA4, 0x65)); // aged gold
    }

    #[test]
    fn mixing_matches_the_nas_build() {
        // Worked out by the NAS's themes.mjs for Silverwater dark.
        let Some(themes) = dev_themes() else { return };
        let s = themes.into_iter().find(|t| t.id == "silverwater").unwrap();
        let d = s.colours(Mode::Dark);
        assert_eq!(d.raised.hex(), Rgb(0x24, 0x3c, 0x50).mix(Rgb(0xe9, 0xf3, 0xfa), 0.09).hex());
        // Status follows the theme, as themes.mjs works it out (2026-11-17).
        assert_eq!((d.good.hex(), d.warning.hex(), d.bad.hex()), ("#8ebeaf".into(), "#cbaf7f".into(), "#d09794".into()));
    }

    #[test]
    fn the_built_in_fellowship_reads_and_matches_the_shared_file() {
        let builtin = Theme::builtin();
        assert_eq!(builtin.id, "fellowship");
        let shared = themes_dir().join("fellowship.toml");
        let Ok(text) = std::fs::read_to_string(&shared) else {
            eprintln!("no theme files at {}, skipping the comparison", shared.display());
            return;
        };
        assert_eq!(
            text, BUILTIN_FELLOWSHIP,
            "assets/themes/fellowship.toml has drifted from {}; copy it over",
            shared.display()
        );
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
