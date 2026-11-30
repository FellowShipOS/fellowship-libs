//! The handoff from Strider to Westlight (docs/westlight-spec.md, "Launched
//! from Strider"): when Strider opens a file, it first writes down the files
//! it is showing, in its order, and which one was opened. Westlight, started
//! for that file a moment later, reads it and goes through the pictures in
//! the same order, search filter and all.
//!
//! The note is `$XDG_RUNTIME_DIR/fellowship/strider-view.json`, private to the
//! person, replaced each time:
//!
//! ```json
//! {"version": 1, "time": 1764540000, "opened": "/home/c/Pictures/b.jpg",
//!  "paths": ["/home/c/Pictures/a.jpg", "/home/c/Pictures/b.jpg"]}
//! ```
//!
//! It goes through no app's launcher, so it works whichever app opens the
//! file; anything other than Westlight ignores it. A note is only used when
//! it is fresh and names the file Westlight was started for.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const VERSION: u64 = 1;
/// How long a note stays good: long enough for a slow start.
pub const FRESH: Duration = Duration::from_secs(30);

fn file() -> Option<PathBuf> {
    if let Some(f) = std::env::var_os("FELLOWSHIP_STRIDER_VIEW") {
        return Some(f.into());
    }
    std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("fellowship/strider-view.json"))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Strider: note what is shown before opening `opened`. Paths that aren't
/// UTF-8 are left out (Westlight then falls back to its own listing).
pub fn write(opened: &Path, shown: &[PathBuf]) -> std::io::Result<()> {
    let Some(file) = file() else { return Ok(()) };
    let Some(opened) = opened.to_str() else { return Ok(()) };
    let paths: Vec<&str> = shown.iter().filter_map(|p| p.to_str()).collect();
    let body = serde_json::json!({ "version": VERSION, "time": now(), "opened": opened, "paths": paths });
    write_private(&file, &body.to_string())
}

fn write_private(file: &Path, body: &str) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let dir = file.parent().unwrap_or(Path::new("."));
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let tmp = file.with_extension(format!("new-{}", std::process::id()));
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(body.as_bytes())?;
    }
    std::fs::rename(&tmp, file)
}

/// Westlight: the files Strider was showing when it opened `opened`, in its
/// order, if the note is fresh and about that file.
pub fn read(opened: &Path) -> Option<Vec<PathBuf>> {
    read_from(&std::fs::read_to_string(file()?).ok()?, opened, now())
}

fn read_from(text: &str, opened: &Path, now: u64) -> Option<Vec<PathBuf>> {
    let note: serde_json::Value = serde_json::from_str(text).ok()?;
    if note.get("version")?.as_u64()? != VERSION {
        return None;
    }
    let time = note.get("time")?.as_u64()?;
    if now.saturating_sub(time) > FRESH.as_secs() || time > now + 5 {
        return None;
    }
    if Path::new(note.get("opened")?.as_str()?) != opened {
        return None;
    }
    let paths: Vec<PathBuf> = note.get("paths")?.as_array()?.iter().filter_map(|p| p.as_str()).map(PathBuf::from).collect();
    paths.iter().any(|p| p == opened).then_some(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(opened: &str, time: u64) -> String {
        serde_json::json!({"version": 1, "time": time, "opened": opened, "paths": ["/p/a.jpg", "/p/b.jpg", "/p/c.txt"]}).to_string()
    }

    #[test]
    fn a_fresh_note_about_the_file_gives_strider_order() {
        let got = read_from(&note("/p/b.jpg", 1000), Path::new("/p/b.jpg"), 1010).unwrap();
        assert_eq!(got, [PathBuf::from("/p/a.jpg"), "/p/b.jpg".into(), "/p/c.txt".into()]);
    }

    #[test]
    fn stale_other_or_unknown_notes_are_ignored() {
        assert!(read_from(&note("/p/b.jpg", 1000), Path::new("/p/b.jpg"), 1000 + 31).is_none());
        assert!(read_from(&note("/p/b.jpg", 1000), Path::new("/p/a.jpg"), 1001).is_none());
        assert!(read_from(&note("/p/z.jpg", 1000), Path::new("/p/z.jpg"), 1001).is_none(), "the opened file must be listed");
        assert!(read_from(&note("/p/b.jpg", 1000).replace("\"version\":1", "\"version\":2"), Path::new("/p/b.jpg"), 1001).is_none());
        assert!(read_from("not json", Path::new("/p/b.jpg"), 1001).is_none());
    }

    #[test]
    fn written_then_read_back() {
        let dir = std::env::temp_dir().join(format!("strider-view-{}", std::process::id()));
        let f = dir.join("view.json");
        write_private(&f, &note("/p/a.jpg", now())).unwrap();
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(read_from(&text, Path::new("/p/a.jpg"), now()).is_some());
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::remove_dir_all(dir).ok();
    }
}
