//! The wallpaper chosen in Settings, apart from the theme (Chris, 2026-11-23):
//! a picture of the person's own, or another theme's, kept when the theme
//! changes; and how it fits the screen. With no choice, or a picture that is
//! gone, the theme's own picture for the mode is used, as before.
//!
//! Saved as `key = value` lines in `~/.config/fellowship/wallpaper`:
//!
//! ```text
//! picture = /home/chris/.local/share/fellowship/wallpapers/lake.jpg
//! fit = fill
//! ```
//!
//! Pictures of a person's own are copied under
//! `~/.local/share/fellowship/wallpapers/`, so moving or deleting the
//! original doesn't take the wallpaper with it.

use std::path::{Path, PathBuf};

/// How the picture meets the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fit {
    /// Cover the whole screen, cropping what overflows (the default).
    #[default]
    Fill,
    /// Show the whole picture, with bands of the theme's colour beside it.
    Fit,
    /// At its own size in the middle, on the theme's colour.
    Center,
}

impl Fit {
    pub const ALL: [Fit; 3] = [Fit::Fill, Fit::Fit, Fit::Center];

    pub fn value(self) -> &'static str {
        match self {
            Fit::Fill => "fill",
            Fit::Fit => "fit",
            Fit::Center => "center",
        }
    }

    pub fn parse(v: &str) -> Fit {
        match v.trim() {
            "fit" => Fit::Fit,
            "center" | "centre" => Fit::Center,
            _ => Fit::Fill,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Fit::Fill => "Fill the screen",
            Fit::Fit => "Show all of it",
            Fit::Center => "Actual size, centred",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    /// `None`: the theme's own picture, which changes with light and dark.
    pub picture: Option<PathBuf>,
    pub fit: Fit,
}

impl Choice {
    pub fn parse(text: &str) -> Choice {
        let mut choice = Choice::default();
        for line in text.lines() {
            let Some((k, v)) = line.split('#').next().unwrap_or("").split_once('=') else { continue };
            match k.trim() {
                "picture" => choice.picture = Some(PathBuf::from(v.trim())).filter(|p| !p.as_os_str().is_empty()),
                "fit" => choice.fit = Fit::parse(v),
                _ => {}
            }
        }
        choice
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from("# The wallpaper chosen in Settings → Personalization → Wallpaper.\n");
        if let Some(p) = &self.picture {
            out.push_str(&format!("picture = {}\n", p.display()));
        }
        out.push_str(&format!("fit = {}\n", self.fit.value()));
        out
    }

    /// The picture to show: the chosen one while it is there, else none.
    pub fn usable_picture(&self) -> Option<&Path> {
        self.picture.as_deref().filter(|p| p.is_file())
    }
}

/// `~/.config/fellowship/wallpaper`.
pub fn file() -> Option<PathBuf> {
    crate::config_home().map(|c| c.join("fellowship/wallpaper"))
}

/// The saved choice, or the default (the theme's own, filling the screen).
pub fn saved() -> Choice {
    file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| Choice::parse(&t)).unwrap_or_default()
}

/// Where pictures of a person's own are kept: `~/.local/share/fellowship/wallpapers`.
pub fn own_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|d| !d.as_os_str().is_empty())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .map(|d| d.join("fellowship/wallpapers"))
}

/// The pictures already copied in, by name.
pub fn own_pictures() -> Vec<PathBuf> {
    let Some(dir) = own_dir() else { return Vec::new() };
    let mut list: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| is_picture(p)).collect())
        .unwrap_or_default();
    list.sort();
    list
}

/// A file the desktop can draw as a wallpaper, by its name.
pub fn is_picture(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    path.is_file() && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp")
}

/// Copy a picture of the person's own in, and return where it now is. A
/// picture already inside is used where it is.
pub fn bring_in(source: &Path) -> std::io::Result<PathBuf> {
    let dir = own_dir().ok_or_else(|| std::io::Error::other("there's no home folder to keep the picture in"))?;
    if source.starts_with(&dir) {
        return Ok(source.to_path_buf());
    }
    std::fs::create_dir_all(&dir)?;
    let name = source.file_name().ok_or_else(|| std::io::Error::other("that isn't a file"))?;
    let mut target = dir.join(name);
    // Two different pictures with one name: number the newcomer.
    let mut n = 2;
    while target.exists() && std::fs::read(&target).ok() != std::fs::read(source).ok() {
        let stem = Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or("picture");
        let ext = Path::new(name).extension().and_then(|s| s.to_str()).unwrap_or("png");
        target = dir.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }
    if !target.exists() {
        std::fs::copy(source, &target)?;
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_reads_and_writes_back_the_same() {
        let c = Choice { picture: Some("/home/c/.local/share/fellowship/wallpapers/lake.jpg".into()), fit: Fit::Fit };
        assert_eq!(Choice::parse(&c.to_text()), c);
        let theme_own = Choice { picture: None, fit: Fit::Center };
        assert_eq!(Choice::parse(&theme_own.to_text()), theme_own);
    }

    #[test]
    fn nothing_saved_or_nonsense_is_the_themes_own_filling_the_screen() {
        assert_eq!(Choice::parse(""), Choice::default());
        assert_eq!(Choice::parse("fit = sideways\npicture =\n"), Choice::default());
        assert_eq!(Fit::parse("centre"), Fit::Center);
    }

    #[test]
    fn a_picture_that_is_gone_is_not_used() {
        let c = Choice { picture: Some("/no/such/lake.jpg".into()), fit: Fit::Fill };
        assert_eq!(c.usable_picture(), None);
    }
}
