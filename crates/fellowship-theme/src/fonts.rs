//! The Fellowship typefaces (`assets/fonts`, installed with the desktop), by
//! the family names apps ask for. Where they aren't installed the system's
//! fonts stand in.
//!
//! Also the text choices made in Settings → Personalization → Text and fonts
//! (Chris, 2026-11-29): the interface font, the monospace font and the text
//! size, saved as `key = value` lines in `~/.config/fellowship/fonts`:
//!
//! ```text
//! interface = Noto Sans
//! monospace = DejaVu Sans Mono
//! size = 115
//! ```
//!
//! With nothing saved, interface text is Fellowship Desktop, monospace is the
//! system's, and the size is 100 %. The size scales text only: icons and
//! padding keep theirs, and controls grow because their text does. Headings
//! (Fellowship Title) and the wordmark keep their faces; only their size
//! follows.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, RwLock};

/// Interface text: regular, medium, semibold, bold and italic.
pub const DESKTOP: &str = "Fellowship Desktop";
/// Page titles: regular, semibold and bold.
pub const TITLE: &str = "Fellowship Title";
/// The wordmark. Its one face is italic, so it is asked for as italic.
pub const ILLUMINATED: &str = "Fellowship Illuminated";
/// What fontconfig calls the system's monospace, when none is chosen.
pub const SYSTEM_MONOSPACE: &str = "Monospace";

/// The text sizes offered, in percent. 150 is the largest supported: Settings
/// and the shell were checked for clipping there.
pub const SIZES: [u32; 5] = [90, 100, 115, 130, 150];
pub const DEFAULT_SIZE: u32 = 100;

/// What a size is called on the page.
pub fn size_words(percent: u32) -> &'static str {
    match percent {
        ..=94 => "Smaller",
        95..=107 => "Default",
        108..=122 => "Large",
        123..=139 => "Larger",
        _ => "Largest",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// `None`: Fellowship Desktop.
    pub interface: Option<String>,
    /// `None`: the system's monospace.
    pub monospace: Option<String>,
    /// Percent of the normal size, one of [`SIZES`].
    pub size: u32,
}

impl Default for Choice {
    fn default() -> Choice {
        Choice { interface: None, monospace: None, size: DEFAULT_SIZE }
    }
}

impl Choice {
    pub fn parse(text: &str) -> Choice {
        let mut choice = Choice::default();
        for line in text.lines() {
            let Some((k, v)) = line.split('#').next().unwrap_or("").split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "interface" => choice.interface = Some(v.to_string()).filter(|s| !s.is_empty() && s != DESKTOP),
                "monospace" => choice.monospace = Some(v.to_string()).filter(|s| !s.is_empty() && s != SYSTEM_MONOSPACE),
                "size" => choice.size = v.trim_end_matches('%').trim().parse().map(nearest_size).unwrap_or(DEFAULT_SIZE),
                _ => {}
            }
        }
        choice
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from("# Chosen in Settings → Personalization → Text and fonts.\n");
        if let Some(f) = &self.interface {
            out.push_str(&format!("interface = {f}\n"));
        }
        if let Some(f) = &self.monospace {
            out.push_str(&format!("monospace = {f}\n"));
        }
        out.push_str(&format!("size = {}\n", self.size));
        out
    }

    /// The interface family to ask for.
    pub fn interface_family(&self) -> &str {
        self.interface.as_deref().unwrap_or(DESKTOP)
    }

    /// The monospace family to ask for.
    pub fn monospace_family(&self) -> &str {
        self.monospace.as_deref().unwrap_or(SYSTEM_MONOSPACE)
    }

    /// The size as a factor: 1.15 for 115 %.
    pub fn scale(&self) -> f32 {
        self.size as f32 / 100.0
    }
}

/// The offered size closest to a saved number, so a hand-edited file can't
/// ask for 400 %.
pub fn nearest_size(percent: u32) -> u32 {
    *SIZES.iter().min_by_key(|s| s.abs_diff(percent)).unwrap_or(&DEFAULT_SIZE)
}

/// `~/.config/fellowship/fonts`.
pub fn file() -> Option<PathBuf> {
    crate::config_home().map(|c| c.join("fellowship/fonts"))
}

/// What the file says now, read fresh.
pub fn saved() -> Choice {
    file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| Choice::parse(&t)).unwrap_or_default()
}

/// Save a choice. The caller then asks for `reload-theme`, which is how the
/// compositor, the shell and open apps hear of it.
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

/// The session's text choice: read on first use and again by [`reload`], so
/// everything drawn between two reloads agrees.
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

/// The text scale in use, 1.0 at the default size.
pub fn scale() -> f32 {
    current().scale()
}

/// A text size in pixels at the chosen scale: every Fellowship app sizes its
/// text through this, so the one setting reaches all of them. Rounded to a
/// half pixel so text stays crisp.
pub fn px(base: f32) -> f32 {
    (base * scale() * 2.0).round() / 2.0
}

/// The interface family in use, for toolkits that want a `'static` name
/// (iced's `Font::with_name`). Names are kept for the life of the program;
/// there are only ever as many as the person picks.
pub fn interface() -> &'static str {
    family(current().interface_family())
}

/// The monospace family in use, as [`interface`].
pub fn monospace() -> &'static str {
    family(current().monospace_family())
}

/// A family name kept for the life of the program, for toolkits that want a
/// `'static` name.
pub fn family(name: &str) -> &'static str {
    match name {
        DESKTOP => return DESKTOP,
        SYSTEM_MONOSPACE => return SYSTEM_MONOSPACE,
        _ => {}
    }
    static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    let names = names.get_or_insert_with(HashSet::new);
    if let Some(known) = names.get(name) {
        return known;
    }
    let leaked: &'static str = Box::leak(name.to_string().into_boxed_str());
    names.insert(leaked);
    leaked
}

/// The font families fontconfig knows, sorted, each once. `monospace` lists
/// only fixed-width ones. Empty when `fc-list` isn't there.
pub fn installed_families(monospace: bool) -> Vec<String> {
    let mut cmd = std::process::Command::new("fc-list");
    if monospace {
        cmd.arg(":spacing=mono");
    } else {
        cmd.arg(":");
    }
    cmd.arg("family");
    let Ok(out) = cmd.output() else { return Vec::new() };
    families_from_fc_list(&String::from_utf8_lossy(&out.stdout))
}

/// `fc-list … family` prints one font per line, its family names comma
/// separated (a localised name may follow the first). The first name is the
/// one apps ask for.
pub fn families_from_fc_list(listing: &str) -> Vec<String> {
    let mut families: Vec<String> = listing
        .lines()
        .filter_map(|l| l.split(',').next())
        .map(|f| f.replace("\\-", "-").trim().to_string())
        .filter(|f| !f.is_empty() && !f.starts_with('.'))
        .collect();
    families.sort_by_key(|f| f.to_lowercase());
    families.dedup();
    families
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_reads_and_writes_back_the_same() {
        let c = Choice { interface: Some("Noto Sans".into()), monospace: Some("DejaVu Sans Mono".into()), size: 130 };
        assert_eq!(Choice::parse(&c.to_text()), c);
        assert_eq!(Choice::parse(&Choice::default().to_text()), Choice::default());
    }

    #[test]
    fn nothing_saved_is_fellowship_desktop_at_the_normal_size() {
        let c = Choice::parse("");
        assert_eq!(c, Choice::default());
        assert_eq!(c.interface_family(), DESKTOP);
        assert_eq!(c.monospace_family(), SYSTEM_MONOSPACE);
        assert_eq!(c.scale(), 1.0);
    }

    #[test]
    fn naming_the_defaults_is_the_same_as_saying_nothing() {
        let c = Choice::parse("interface = Fellowship Desktop\nmonospace = Monospace\n");
        assert_eq!(c, Choice::default());
    }

    #[test]
    fn a_hand_edited_size_snaps_to_one_offered() {
        assert_eq!(Choice::parse("size = 400").size, 150);
        assert_eq!(Choice::parse("size = 112%").size, 115);
        assert_eq!(Choice::parse("size = 10").size, 90);
        assert_eq!(Choice::parse("size = big").size, DEFAULT_SIZE);
    }

    #[test]
    fn every_offered_size_has_its_own_name() {
        let words: HashSet<_> = SIZES.iter().map(|s| size_words(*s)).collect();
        assert_eq!(words.len(), SIZES.len());
        assert_eq!(size_words(DEFAULT_SIZE), "Default");
    }

    #[test]
    fn fc_list_families_come_back_once_each_by_their_first_name() {
        let listing = "DejaVu Sans\nNoto Sans,Noto Sans Regular\nDejaVu Sans\nFellowship Desktop\n.LastResort\nNoto Sans Mono\n";
        assert_eq!(
            families_from_fc_list(listing),
            vec!["DejaVu Sans", "Fellowship Desktop", "Noto Sans", "Noto Sans Mono"]
        );
    }

    #[test]
    fn interned_names_are_the_same_each_time() {
        let a = family("Noto Sans");
        let b = family("Noto Sans");
        assert!(std::ptr::eq(a, b));
        assert_eq!(family(DESKTOP), DESKTOP);
    }
}
