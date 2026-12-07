//! A different icon for one app (Settings → Icons → App icons; FellowshipOS
//! Desktop RC1 G2, Chris 2026-12-07). Kept in `~/.config/fellowship/app-icons`,
//! one app per line, by its desktop file id:
//!
//! ```text
//! firefox-esr.desktop = web-browser
//! org.kde.kate.desktop = /home/sam/.local/share/icons/fellowship-app-icons/org.kde.kate-1765150000.png
//! ```
//!
//! The value is an icon name from the icon set or the path of a picture.
//! Whoever reads apps applies the list over each app's own `Icon=`
//! (`fellowship-apps` on the desktop, `open-with` for Strider and Westlight);
//! the app's `.desktop` file is never copied or changed, so a package update
//! can't leave a stale copy behind. A picture chosen from a file is copied
//! into `~/.local/share/icons/fellowship-app-icons/` first, so moving or
//! deleting the original doesn't break it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The list: desktop file id → icon name or picture path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppIcons(BTreeMap<String, String>);

/// `firefox-esr` and `firefox-esr.desktop` are the same app.
fn key(id: &str) -> String {
    let id = id.trim();
    if id.ends_with(".desktop") { id.to_string() } else { format!("{id}.desktop") }
}

impl AppIcons {
    pub fn parse(text: &str) -> AppIcons {
        let mut list = BTreeMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((id, icon)) = line.split_once('=') else { continue };
            let (id, icon) = (id.trim(), icon.trim());
            if id.is_empty() || icon.is_empty() {
                continue;
            }
            list.insert(key(id), icon.to_string());
        }
        AppIcons(list)
    }

    pub fn to_text(&self) -> String {
        self.0.iter().map(|(id, icon)| format!("{id} = {icon}\n")).collect()
    }

    /// The icon chosen for an app, if one was.
    pub fn get(&self, id: &str) -> Option<&str> {
        self.0.get(&key(id)).map(String::as_str)
    }

    /// Choose an icon for an app; the one it had before, if any.
    pub fn set(&mut self, id: &str, icon: &str) -> Option<String> {
        self.0.insert(key(id), icon.trim().to_string())
    }

    /// Give an app its own icon back; the one it had, if any.
    pub fn reset(&mut self, id: &str) -> Option<String> {
        self.0.remove(&key(id))
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(id, icon)| (id.as_str(), icon.as_str()))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
}

/// `~/.config/fellowship/app-icons`.
pub fn file() -> Option<PathBuf> {
    crate::config_home().map(|c| c.join("fellowship/app-icons"))
}

/// The saved list; empty when there is none.
pub fn load() -> AppIcons {
    file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| AppIcons::parse(&t)).unwrap_or_default()
}

/// Save the list. Apps that read apps on a change (the dock, the launcher)
/// notice it through [`stamp`]; the caller also asks for `reload-theme`.
pub fn save(list: &AppIcons) -> std::io::Result<()> {
    let path = file().ok_or_else(|| std::io::Error::other("there's no home folder to save the list in"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("new");
    std::fs::write(&temp, list.to_text())?;
    std::fs::rename(&temp, &path)
}

/// When the list last changed and how long it is, for whoever watches for
/// changes; `None` while there is no list.
pub fn stamp() -> Option<(std::time::SystemTime, u64)> {
    let meta = std::fs::metadata(file()?).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// Where pictures chosen from a file are kept:
/// `~/.local/share/icons/fellowship-app-icons/`.
pub fn pictures_dir() -> Option<PathBuf> {
    crate::data_home().map(|d| d.join("icons/fellowship-app-icons"))
}

/// Whether a file can be an app's icon: a PNG or SVG picture.
pub fn is_picture(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(),
        Some("png" | "svg")
    )
}

/// Copy a picture into [`pictures_dir`] for an app and return where it is
/// now. Each copy gets a new name, so whoever drew the old one by its path
/// sees a different path and draws the new one.
pub fn keep_picture(source: &Path, id: &str) -> std::io::Result<PathBuf> {
    keep_picture_in(source, id, &pictures_dir().ok_or_else(|| std::io::Error::other("there's no home folder to keep the picture in"))?)
}

fn keep_picture_in(source: &Path, id: &str, dir: &Path) -> std::io::Result<PathBuf> {
    if !is_picture(source) {
        return Err(std::io::Error::other("an app's icon has to be a PNG or SVG picture"));
    }
    if !std::fs::metadata(source)?.is_file() {
        return Err(std::io::Error::other("that isn't a file"));
    }
    let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
    let stem: String = key(id)
        .trim_end_matches(".desktop")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    std::fs::create_dir_all(dir)?;
    let target = dir.join(format!("{stem}-{when}.{ext}"));
    let temp = dir.join(format!(".{stem}-{when}.{ext}.new"));
    std::fs::copy(source, &temp)?;
    std::fs::rename(&temp, &target)?;
    Ok(target)
}

/// Delete a picture this list kept, once no app uses it; an icon name, or a
/// picture somewhere else, is left alone.
pub fn forget_picture(icon: &str) {
    if let Some(dir) = pictures_dir() {
        forget_picture_in(icon, &dir);
    }
}

fn forget_picture_in(icon: &str, dir: &Path) {
    let path = Path::new(icon);
    if path.parent() == Some(dir) && is_picture(path) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_and_written_back() {
        let list = AppIcons::parse(
            "# mine\nfirefox-esr.desktop = web-browser\n\norg.kde.kate = /p/kate.png\nbroken line\n = nothing\nempty.desktop =\n",
        );
        assert_eq!(list.len(), 2);
        assert_eq!(list.get("firefox-esr.desktop"), Some("web-browser"));
        assert_eq!(list.get("firefox-esr"), Some("web-browser"));
        assert_eq!(list.get("org.kde.kate.desktop"), Some("/p/kate.png"));
        assert_eq!(list.to_text(), "firefox-esr.desktop = web-browser\norg.kde.kate.desktop = /p/kate.png\n");
        assert_eq!(AppIcons::parse(&list.to_text()), list);
    }

    #[test]
    fn set_and_reset() {
        let mut list = AppIcons::default();
        assert_eq!(list.set("vlc", "multimedia-player"), None);
        assert_eq!(list.set("vlc.desktop", "video"), Some("multimedia-player".into()));
        assert_eq!(list.reset("vlc"), Some("video".into()));
        assert!(list.is_empty());
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fellowship-app-icons-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_picture_is_copied_and_forgotten() {
        let dir = scratch("keep");
        let source = dir.join("Mine.PNG");
        std::fs::write(&source, b"picture").unwrap();
        let kept_dir = dir.join("kept");
        let kept = keep_picture_in(&source, "org.kde/kate.desktop", &kept_dir).unwrap();
        assert_eq!(kept.parent(), Some(kept_dir.as_path()));
        let name = kept.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("org.kde_kate-") && name.ends_with(".png"), "{name}");
        std::fs::remove_file(&source).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), b"picture", "the copy outlives the original");
        // Only pictures in the kept folder are deleted.
        forget_picture_in("web-browser", &kept_dir);
        forget_picture_in(kept.to_str().unwrap(), &kept_dir);
        assert!(!kept.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_pictures() {
        let dir = scratch("only");
        let text = dir.join("notes.txt");
        std::fs::write(&text, b"x").unwrap();
        assert!(keep_picture_in(&text, "a", &dir).is_err());
        assert!(keep_picture_in(&dir.join("missing.svg"), "a", &dir).is_err());
        assert!(is_picture(Path::new("/x/y.svg")) && !is_picture(Path::new("/x/y.xpm")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
