//! Small helpers shared by the FellowshipOS desktop and its apps. They came
//! here from fellowship-desktop's `fellowship-apps` on 2026-12-02, so Strider
//! can use them outside the desktop.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

/// Start a command in a session of its own, with no controlling terminal.
///
/// The compositor's is the console it runs on. An app that kept it and ran
/// an interactive shell (ChatGPT does, to read the environment) was stopped
/// by the kernel's job control as a background job: running, but with no
/// window (Dell, 2026-11-23). In the compositor's own process group that
/// shell takes the console over instead.
pub trait OwnSession {
    fn own_session(&mut self) -> &mut Self;
}

impl OwnSession for Command {
    fn own_session(&mut self) -> &mut Self {
        // SAFETY: setsid is async-signal-safe, and nothing else runs between
        // fork and exec. It only fails for a group leader, which a new child
        // is not.
        unsafe {
            self.pre_exec(|| {
                if libc::setsid() == -1 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
            })
        }
    }
}

/// Write a config file without ever leaving it half written: the text goes to
/// a temporary file beside the target, which then takes its place in one
/// rename, so a crash part way leaves the old file whole. A file that is a
/// link (a dotfiles checkout, say) is written where the link points, and the
/// old permissions carry over. Used for settings files across the
/// desktop (the dock, favorites, pinned apps) and by Strider.
pub fn atomic_write(path: &Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;

    let target = match std::fs::canonicalize(path) {
        Ok(real) => real,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => path.to_path_buf(),
        Err(err) => return Err(err),
    };
    let dir = target.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = dir.join(format!(".{name}.fellowship-{}", std::process::id()));

    let written = (|| {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(contents.as_bytes())?;
        if let Ok(old) = std::fs::metadata(&target) {
            file.set_permissions(old.permissions())?;
        }
        file.sync_all()?;
        std::fs::rename(&temp, &target)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_creates_parents_and_replaces_whole() {
        let dir = std::env::temp_dir().join(format!("fellowship-atomic-{}", std::process::id()));
        let path = dir.join("nested/favorites");
        atomic_write(&path, "one\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\n");
        atomic_write(&path, "two\nthree\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two\nthree\n");
        // No temporary file left beside it.
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn atomic_write_keeps_a_link_and_its_permissions() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let dir = std::env::temp_dir().join(format!("fellowship-atomic-link-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("dotfiles")).unwrap();
        let real = dir.join("dotfiles/pinned");
        let link = dir.join("pinned");
        std::fs::write(&real, "old\n").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&real, &link).unwrap();

        atomic_write(&link, "new\n").unwrap();

        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "still a link");
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "new\n");
        assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::remove_dir_all(dir).ok();
    }
}
