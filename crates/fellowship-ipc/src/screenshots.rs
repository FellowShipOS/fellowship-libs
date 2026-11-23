//! Where screenshots go and what they are called: shared by Print Screen
//! (the compositor) and the Screenshot app.
//!
//! The name follows what people are used to (`Screenshot from 2026-11-12
//! 19-30-00.png`) and sorts by time, and the folder is the one the session
//! already calls Pictures, so screenshots land next to the rest of the
//! pictures rather than in a folder of their own invention.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The folder screenshots go in: `Screenshots` inside Pictures, as the
/// person's session defines Pictures.
pub fn directory() -> PathBuf {
    let pictures = std::env::var_os("XDG_PICTURES_DIR")
        .map(PathBuf::from)
        .filter(|dir| !dir.as_os_str().is_empty())
        .or_else(|| user_dirs_text().and_then(|text| pictures_dir(&text)))
        .unwrap_or_else(|| home().join("Pictures"));
    pictures.join("Screenshots")
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

fn user_dirs_text() -> Option<String> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    std::fs::read_to_string(config.join("user-dirs.dirs")).ok()
}

/// The Pictures line of `~/.config/user-dirs.dirs`.
pub fn pictures_dir(text: &str) -> Option<PathBuf> {
    for line in text.lines() {
        let line = line.trim();
        let Some(value) = line.strip_prefix("XDG_PICTURES_DIR=") else { continue };
        let value = value.trim().trim_matches('"');
        if value.is_empty() {
            return None;
        }
        // `$HOME` is the only variable these files use.
        return Some(match value.strip_prefix("$HOME") {
            Some(rest) => home().join(rest.trim_start_matches('/')),
            None => PathBuf::from(value),
        });
    }
    None
}

/// A name a person can read and still sort, in local time.
pub fn file_name(now: SystemTime) -> String {
    let seconds = now.duration_since(UNIX_EPOCH).map(|since| since.as_secs()).unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // localtime_r reads the time zone once and keeps it; tzset reads it
    // again, so a zone chosen after login is the one the name uses.
    unsafe extern "C" {
        fn tzset();
    }
    // Safety: tzset only re-reads TZ and /etc/localtime.
    unsafe { tzset() };
    // Safety: localtime_r fills in the `tm` it is given and touches nothing
    // else; the pointer is valid for the call and the result is checked.
    if unsafe { libc::localtime_r(&(seconds as libc::time_t), &mut tm) }.is_null() {
        return named(1970, 1, 1, 0, 0, 0);
    }
    named(
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec,
    )
}

fn named(year: i32, month: i32, day: i32, hour: i32, minute: i32, second: i32) -> String {
    format!("Screenshot from {year:04}-{month:02}-{day:02} {hour:02}-{minute:02}-{second:02}.png")
}

/// A path in `dir` that is still free: two screenshots in the same second
/// must not overwrite each other.
pub fn next_path(dir: &Path, now: SystemTime) -> PathBuf {
    let name = file_name(now);
    let first = dir.join(&name);
    if !first.exists() {
        return first;
    }
    let stem = name.trim_end_matches(".png");
    for number in 2..1000 {
        let path = dir.join(format!("{stem} ({number}).png"));
        if !path.exists() {
            return path;
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screenshot_is_named_by_the_time_it_was_taken() {
        assert_eq!(named(2026, 11, 12, 19, 30, 5), "Screenshot from 2026-11-12 19-30-05.png");
        // Single digits keep their leading zeros, so the names sort.
        assert_eq!(named(2026, 1, 2, 3, 4, 5), "Screenshot from 2026-01-02 03-04-05.png");
    }

    #[test]
    fn the_pictures_folder_is_whatever_the_session_says() {
        let text = "# written by xdg-user-dirs-update\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_PICTURES_DIR=\"$HOME/Pictures\"\n";
        assert_eq!(pictures_dir(text), Some(home().join("Pictures")));
        // An empty line sets Pictures to $HOME, which is what the spec says.
        assert_eq!(pictures_dir("XDG_PICTURES_DIR=\"\"\n"), None);
        assert_eq!(pictures_dir("XDG_PICTURES_DIR=\"/srv/photos\"\n"), Some(PathBuf::from("/srv/photos")));
        assert_eq!(pictures_dir("nothing here\n"), None);
    }

    #[test]
    fn a_second_screenshot_in_the_same_second_does_not_overwrite_the_first() {
        let dir = std::env::temp_dir().join(format!("fellowship-shots-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let now = UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let first = next_path(&dir, now);
        assert!(!first.exists());
        std::fs::write(&first, b"png").unwrap();
        let second = next_path(&dir, now);
        assert_ne!(second, first);
        assert!(second.to_string_lossy().ends_with("(2).png"), "{}", second.display());
        assert!(!second.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
