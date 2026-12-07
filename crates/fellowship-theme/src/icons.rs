//! The icon set chosen in Settings → Personalization → Icons (Chris,
//! 2026-11-29): one set for the dock, the launcher, Strider, Software, the
//! window cards, and GTK and Qt apps. Saved in `~/.config/fellowship/icons`:
//!
//! ```text
//! set = Papirus
//! dock = large
//! launcher = small
//! files = medium
//! ```
//!
//! The three sizes (Chris, 2026-12-07, FellowshipOS Desktop RC1 G1) say how
//! big icons are on the dock, in the launcher and in Strider's folders; each
//! is small, medium or large, and a missing or unknown one is medium, today's
//! size. What each size means in pixels is the app's own business: the dock
//! scales as a whole, Strider maps it to a zoom step.
//!
//! A set is chosen by its family; where the family has light and dark
//! variants (Papirus-Dark, breeze-dark, elementary-xfce-dark) the one for the
//! session's mode is used. With nothing chosen, the Fellowship family is used
//! (Chris, 2026-11-29): Fellowship in dark mode, Fellowship-Light in light,
//! for the desktop and for GTK and Qt. Where it isn't installed (a build host),
//! the desktop falls back to what it used before: Breeze Dark, Breeze and
//! hicolor, with GTK and Qt left alone.

/// Finding an icon's file in the chosen icon set, by name and context.
pub mod files;
/// A different icon for one app, kept apart from the app's `.desktop` file.
pub mod app_icons;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use crate::Mode;

/// What every chain ends with, so an icon a set lacks still comes from
/// somewhere; and all of it where the Fellowship family isn't installed.
pub const DEFAULT_CHAIN: [&str; 3] = ["breeze-dark", "breeze", "hicolor"];

/// The family used when none is chosen (`assets/icon-theme`).
pub const DEFAULT_FAMILY: &str = "Fellowship";

/// How big icons are drawn in one place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

impl Size {
    pub const ALL: [Size; 3] = [Size::Small, Size::Medium, Size::Large];

    /// The word in the file.
    pub fn key(self) -> &'static str {
        match self {
            Size::Small => "small",
            Size::Medium => "medium",
            Size::Large => "large",
        }
    }

    pub fn from_key(key: &str) -> Option<Size> {
        Size::ALL.into_iter().find(|s| s.key().eq_ignore_ascii_case(key.trim()))
    }

    /// The word on screen.
    pub fn label(self) -> &'static str {
        match self {
            Size::Small => "Small",
            Size::Medium => "Medium",
            Size::Large => "Large",
        }
    }

    /// One of three values, by size.
    pub fn pick<T>(self, small: T, medium: T, large: T) -> T {
        match self {
            Size::Small => small,
            Size::Medium => medium,
            Size::Large => large,
        }
    }
}

/// The icon size for each place that has one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sizes {
    /// The dock, which grows and shrinks with its icons.
    pub dock: Size,
    /// The launcher's app grid and search results.
    pub launcher: Size,
    /// The zoom Strider opens a folder at when the folder has none of its own.
    pub files: Size,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    /// The family's folder name (`Papirus`, `breeze`); `None`: the default,
    /// [`DEFAULT_FAMILY`].
    pub set: Option<String>,
    pub sizes: Sizes,
}

impl Choice {
    pub fn parse(text: &str) -> Choice {
        let mut choice = Choice::default();
        for line in text.lines() {
            let Some((k, v)) = line.split('#').next().unwrap_or("").split_once('=') else { continue };
            let size = Size::from_key(v).unwrap_or_default();
            match k.trim() {
                "set" => choice.set = Some(v.trim().to_string()).filter(|s| !s.is_empty()),
                "dock" => choice.sizes.dock = size,
                "launcher" => choice.sizes.launcher = size,
                "files" => choice.sizes.files = size,
                _ => {}
            }
        }
        choice
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from("# Chosen in Settings → Personalization → Icons.\n");
        if let Some(s) = &self.set {
            out.push_str(&format!("set = {s}\n"));
        }
        // Medium is what a missing line means, so only the others are written.
        for (key, size) in [("dock", self.sizes.dock), ("launcher", self.sizes.launcher), ("files", self.sizes.files)] {
            if size != Size::Medium {
                out.push_str(&format!("{key} = {}\n", size.key()));
            }
        }
        out
    }
}

/// `~/.config/fellowship/icons`.
pub fn file() -> Option<PathBuf> {
    crate::config_home().map(|c| c.join("fellowship/icons"))
}

pub fn saved() -> Choice {
    file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| Choice::parse(&t)).unwrap_or_default()
}

/// Save a choice; the caller then asks for `reload-theme`.
pub fn save(choice: &Choice) -> std::io::Result<()> {
    let path = file().ok_or_else(|| std::io::Error::other("there's no home folder to save the choice in"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("new");
    std::fs::write(&temp, choice.to_text())?;
    std::fs::rename(&temp, &path)
}

fn cell() -> &'static RwLock<Option<Choice>> {
    static CHOICE: RwLock<Option<Choice>> = RwLock::new(None);
    &CHOICE
}

/// The session's choice, read on first use and again by [`reload`].
pub fn current() -> Choice {
    if let Some(c) = cell().read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return c.clone();
    }
    cell().write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(saved).clone()
}

/// Read the choice again. `crate::reload` calls this.
pub fn reload() -> Choice {
    let fresh = saved();
    *cell().write().unwrap_or_else(|e| e.into_inner()) = Some(fresh.clone());
    fresh
}

/// One installed icon theme folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// The folder's name, which is what toolkits are told.
    pub dir: String,
    /// `Name=` from its index.theme.
    pub name: String,
    /// `Inherits=`, in order.
    pub inherits: Vec<String>,
    pub path: PathBuf,
}

/// A family as the page shows it: its main folder and its variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Family {
    pub dir: String,
    pub name: String,
    pub dark: Option<String>,
    pub light: Option<String>,
}

impl Family {
    /// The folder to use in a mode.
    pub fn for_mode(&self, mode: Mode) -> &str {
        match mode {
            Mode::Dark => self.dark.as_deref().unwrap_or(&self.dir),
            Mode::Light => self.light.as_deref().unwrap_or(&self.dir),
        }
    }
}

/// The folders icon themes live in, most personal first.
pub fn roots() -> Vec<PathBuf> {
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
    roots
}

/// Read an index.theme: `None` for cursor-only or hidden themes, which have
/// no icon folders to offer.
pub fn read_index(dir: &str, text: &str, path: PathBuf) -> Option<Installed> {
    let mut in_theme = false;
    let mut name = None;
    let mut inherits = Vec::new();
    let mut has_dirs = false;
    let mut hidden = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_theme = line == "[Icon Theme]";
            continue;
        }
        if !in_theme {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "Name" => name = Some(v.trim().to_string()),
            "Inherits" => inherits = v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            "Directories" | "ScaledDirectories" => has_dirs |= !v.trim().is_empty(),
            "Hidden" => hidden = v.trim().eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    (has_dirs && !hidden).then(|| Installed { dir: dir.to_string(), name: name.unwrap_or_else(|| dir.to_string()), inherits, path })
}

/// Every icon theme installed, by folder name; the most personal copy wins.
pub fn installed() -> HashMap<String, Installed> {
    let mut found = HashMap::new();
    for root in roots() {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        for entry in entries.filter_map(|e| e.ok()) {
            let dir = entry.file_name().to_string_lossy().to_string();
            if found.contains_key(&dir) {
                continue;
            }
            let path = entry.path();
            let Ok(text) = std::fs::read_to_string(path.join("index.theme")) else { continue };
            if let Some(theme) = read_index(&dir, &text, path) {
                found.insert(dir, theme);
            }
        }
    }
    found
}

/// Suffixes that mark a variant of another folder, and which way it goes.
const VARIANTS: [(&str, bool); 6] =
    [("-dark", true), ("-Dark", true), ("_dark", true), ("-light", false), ("-Light", false), ("_light", false)];

/// The families the page offers: one per set, variants folded in. hicolor
/// and the like are fallbacks, not sets, and are left out.
pub fn families(installed: &HashMap<String, Installed>) -> Vec<Family> {
    let mut families: Vec<Family> = Vec::new();
    let mut names: Vec<&String> = installed.keys().collect();
    names.sort();
    for dir in names {
        if matches!(dir.as_str(), "hicolor" | "locolor" | "default" | "gnome") {
            continue;
        }
        if VARIANTS.iter().any(|(s, _)| dir.strip_suffix(s).is_some_and(|base| installed.contains_key(base))) {
            continue;
        }
        let variant = |dark: bool| {
            VARIANTS
                .iter()
                .filter(|(_, d)| *d == dark)
                .map(|(s, _)| format!("{dir}{s}"))
                .find(|v| installed.contains_key(v))
        };
        families.push(Family { dir: dir.clone(), name: installed[dir].name.clone(), dark: variant(true), light: variant(false) });
    }
    families.sort_by_key(|f| f.name.to_lowercase());
    families
}

/// The folder the chosen set uses in a mode, if one is chosen and installed.
pub fn chosen_dir(choice: &Choice, mode: Mode, installed: &HashMap<String, Installed>) -> Option<String> {
    let set = effective_set(choice, installed)?;
    family_dir(&set, mode, installed)
}

/// The family in use: the chosen one, or [`DEFAULT_FAMILY`] where it is
/// installed. `None`: the old default chain, with GTK and Qt left alone.
pub fn effective_set(choice: &Choice, installed: &HashMap<String, Installed>) -> Option<String> {
    match &choice.set {
        Some(set) => Some(set.clone()),
        None => installed.contains_key(DEFAULT_FAMILY).then(|| DEFAULT_FAMILY.to_string()),
    }
}

/// A family's folder for a mode: `breeze` gives `breeze-dark` in dark mode.
fn family_dir(dir: &str, mode: Mode, installed: &HashMap<String, Installed>) -> Option<String> {
    families(installed).into_iter().find(|f| f.dir == dir).map(|f| f.for_mode(mode).to_string())
}

/// The folders to look in, in order: the set in use and what it inherits,
/// then the default chain, so an icon a set lacks still comes from somewhere.
/// What a set inherits is taken in the session's mode too, so a dark set
/// that inherits `breeze` falls back to Breeze Dark, not light Breeze.
pub fn chain_for(choice: &Choice, mode: Mode, installed: &HashMap<String, Installed>) -> Vec<String> {
    let mut chain: Vec<String> = Vec::new();
    if let Some(start) = chosen_dir(choice, mode, installed) {
        let mut queue = vec![start];
        while let Some(dir) = queue.first().cloned() {
            queue.remove(0);
            if chain.contains(&dir) || dir == "hicolor" {
                continue;
            }
            if let Some(theme) = installed.get(&dir) {
                for parent in &theme.inherits {
                    let in_mode = family_dir(parent, mode, installed).filter(|d| d != &dir);
                    if let Some(d) = in_mode {
                        queue.push(d);
                    }
                    queue.push(parent.clone());
                }
            }
            chain.push(dir);
        }
    }
    for dir in DEFAULT_CHAIN {
        if !chain.iter().any(|d| d == dir) {
            chain.push(dir.to_string());
        }
    }
    chain
}

/// The session's chain, for whoever loads icons.
pub fn chain() -> Vec<String> {
    chain_for(&current(), crate::mode(), &installed())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(dir: &str, inherits: &[&str]) -> (String, Installed) {
        (
            dir.to_string(),
            Installed {
                dir: dir.into(),
                name: dir.replace('-', " "),
                inherits: inherits.iter().map(|s| s.to_string()).collect(),
                path: PathBuf::from(dir),
            },
        )
    }

    fn sample() -> HashMap<String, Installed> {
        [
            theme("breeze", &["hicolor"]),
            theme("breeze-dark", &["breeze"]),
            theme("Papirus", &["breeze", "hicolor"]),
            theme("Papirus-Dark", &["breeze-dark", "hicolor"]),
            theme("Papirus-Light", &["breeze", "hicolor"]),
            theme("Tango", &["hicolor"]),
            theme("hicolor", &[]),
        ]
        .into_iter()
        .collect()
    }

    #[test]
    fn a_choice_reads_and_writes_back_the_same() {
        let c = Choice { set: Some("Papirus".into()), ..Default::default() };
        assert_eq!(Choice::parse(&c.to_text()), c);
        assert_eq!(Choice::parse(&Choice::default().to_text()), Choice::default());
    }

    #[test]
    fn sizes_read_and_write_back_the_same() {
        let c = Choice {
            set: Some("Papirus".into()),
            sizes: Sizes { dock: Size::Large, launcher: Size::Small, files: Size::Medium },
        };
        let text = c.to_text();
        assert_eq!(Choice::parse(&text), c);
        // Medium is left out: it's what a missing line means.
        assert!(text.contains("dock = large") && text.contains("launcher = small") && !text.contains("files"));
    }

    #[test]
    fn a_file_from_before_sizes_reads_as_medium() {
        let c = Choice::parse("# Chosen in Settings → Personalization → Icons.\nset = Papirus\n");
        assert_eq!(c.set.as_deref(), Some("Papirus"));
        assert_eq!(c.sizes, Sizes::default());
        assert_eq!(c.sizes.dock, Size::Medium);
    }

    #[test]
    fn an_unknown_size_is_medium() {
        let c = Choice::parse("dock = huge\nlauncher = LARGE\nfiles =\n");
        assert_eq!(c.sizes, Sizes { dock: Size::Medium, launcher: Size::Large, files: Size::Medium });
    }

    #[test]
    fn pick_follows_the_size() {
        assert_eq!(Size::Small.pick(32, 40, 52), 32);
        assert_eq!(Size::Medium.pick(32, 40, 52), 40);
        assert_eq!(Size::Large.pick(32, 40, 52), 52);
    }

    #[test]
    fn variants_fold_into_their_family() {
        let f = families(&sample());
        let dirs: Vec<_> = f.iter().map(|f| f.dir.as_str()).collect();
        assert_eq!(dirs, vec!["breeze", "Papirus", "Tango"]);
        let papirus = f.iter().find(|f| f.dir == "Papirus").unwrap();
        assert_eq!(papirus.for_mode(Mode::Dark), "Papirus-Dark");
        assert_eq!(papirus.for_mode(Mode::Light), "Papirus-Light");
        let tango = f.iter().find(|f| f.dir == "Tango").unwrap();
        assert_eq!(tango.for_mode(Mode::Dark), "Tango");
    }

    #[test]
    fn nothing_chosen_is_the_old_chain() {
        assert_eq!(chain_for(&Choice::default(), Mode::Light, &sample()), DEFAULT_CHAIN.map(String::from).to_vec());
    }

    #[test]
    fn a_chosen_set_leads_and_the_default_still_backs_it() {
        let c = Choice { set: Some("Papirus".into()), ..Default::default() };
        assert_eq!(chain_for(&c, Mode::Dark, &sample()), vec!["Papirus-Dark", "breeze-dark", "breeze", "hicolor"]);
    }

    #[test]
    fn a_set_that_is_gone_falls_back_to_the_default() {
        let c = Choice { set: Some("Faenza".into()), ..Default::default() };
        assert_eq!(chain_for(&c, Mode::Dark, &sample()), DEFAULT_CHAIN.map(String::from).to_vec());
    }

    fn with_fellowship() -> HashMap<String, Installed> {
        let mut themes = sample();
        themes.extend([theme("Fellowship", &["breeze", "hicolor"]), theme("Fellowship-Light", &["breeze", "hicolor"])]);
        themes
    }

    #[test]
    fn nothing_chosen_is_fellowship_where_it_is_installed() {
        let themes = with_fellowship();
        assert_eq!(effective_set(&Choice::default(), &themes).as_deref(), Some(DEFAULT_FAMILY));
        assert_eq!(chain_for(&Choice::default(), Mode::Dark, &themes), vec!["Fellowship", "breeze-dark", "breeze", "hicolor"]);
        assert_eq!(chain_for(&Choice::default(), Mode::Light, &themes)[..2], ["Fellowship-Light", "breeze"]);
    }

    #[test]
    fn breeze_chosen_stays_breeze_with_fellowship_installed() {
        let c = Choice { set: Some("breeze".into()), ..Default::default() };
        assert_eq!(chain_for(&c, Mode::Dark, &with_fellowship())[0], "breeze-dark");
        assert_eq!(chain_for(&c, Mode::Light, &with_fellowship())[0], "breeze");
    }

    #[test]
    fn cursor_and_hidden_themes_are_not_icon_sets() {
        let cursor = "[Icon Theme]\nName=Breeze cursors\nInherits=breeze_cursors\n";
        assert_eq!(read_index("Breeze_Light", cursor, PathBuf::new()), None);
        let hidden = "[Icon Theme]\nName=X\nDirectories=48x48/apps\nHidden=true\n";
        assert_eq!(read_index("x", hidden, PathBuf::new()), None);
        let real = "[Icon Theme]\nName=Papirus\nInherits=breeze,hicolor\nDirectories=48x48/apps\n";
        let t = read_index("Papirus", real, PathBuf::new()).unwrap();
        assert_eq!((t.name.as_str(), t.inherits.len()), ("Papirus", 2));
    }
}
