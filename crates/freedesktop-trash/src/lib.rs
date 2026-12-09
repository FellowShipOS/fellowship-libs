//! The Trash, as the freedesktop Trash specification defines it, so Strider,
//! Westlight, Nemo, the file dialogs and anything built on GIO share one
//! Trash. Shared by Strider and Westlight, with no Fellowship dependencies.
//!
//! An item on the home disk goes to `$XDG_DATA_HOME/Trash`; an item on
//! another disk to `.Trash-$UID` at the top of that disk (the spec's "per
//! disk" trash), because moving it home would mean copying it. Each trashed
//! item has an `.trashinfo` file recording where it came from and when, which
//! is what Restore reads.

use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const RENAME_NOREPLACE: libc::c_uint = 1;

/// One item in a trash: the file in `files/` and its record in `info/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trashed {
    pub original: PathBuf,
    pub file: PathBuf,
    pub info: PathBuf,
}

/// The home trash's folder of items, the one Places shows.
pub fn home_files() -> PathBuf {
    home_trash().join("files")
}

fn home_trash() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or_else(|| home().join(".local/share"))
        .join("Trash")
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into())
}

fn uid() -> u32 {
    unsafe { libc::getuid() }
}

/// The disk an item is on, told by the folder holding it. On an overlay
/// filesystem (a live session's root) a file can report the device of the
/// layer it came from while every folder reports the overlay's, so asking the
/// file itself sent items from a home folder to a `.Trash-UID` beside them.
fn disk_of(path: &Path) -> std::io::Result<u64> {
    std::fs::symlink_metadata(path)?;
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    Ok(std::fs::metadata(folder)?.dev())
}

/// The top of the disk a path is on: the highest folder still on its device.
fn top_of_disk(path: &Path) -> Option<PathBuf> {
    let dev = disk_of(path).ok()?;
    let mut top = path.parent()?.to_path_buf();
    while let Some(up) = top.parent() {
        match std::fs::metadata(up) {
            Ok(m) if m.dev() == dev => top = up.to_path_buf(),
            _ => break,
        }
    }
    Some(top)
}

fn euid() -> u32 {
    unsafe { libc::geteuid() }
}

/// Open or create a private `0o700` directory under `parent_fd` without
/// following symlinks, verifying ownership and tightening permissions
/// fail-closed (SR-04).
fn open_private_subdir(parent_fd: libc::c_int, name: &str) -> std::io::Result<OwnedFd> {
    let cname = CString::new(name).map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid name"))?;
    let mk = unsafe { libc::mkdirat(parent_fd, cname.as_ptr(), 0o700) };
    if mk != 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() != Some(libc::EEXIST) {
            return Err(err);
        }
    }
    let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    let raw = unsafe { libc::openat(parent_fd, cname.as_ptr(), flags) };
    if raw < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `raw` is a valid, newly opened file descriptor owned by us.
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstat(fd.as_raw_fd(), &mut st) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    if (st.st_mode & libc::S_IFMT) != libc::S_IFDIR {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "trash path is not a directory"));
    }
    if st.st_uid != euid() {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "trash directory is owned by another user"));
    }
    if (st.st_mode & 0o077) != 0 {
        if unsafe { libc::fchmod(fd.as_raw_fd(), 0o700) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut after: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstat(fd.as_raw_fd(), &mut after) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        if (after.st_mode & 0o077) != 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "could not tighten trash directory permissions"));
        }
    }
    Ok(fd)
}

/// Prepare a per-disk `.Trash-<uid>` directory safely via `openat` with
/// `O_NOFOLLOW | O_DIRECTORY`, rejecting symlinks, other users' directories,
/// and untightenable permissions (SR-04).
fn prepare_per_disk_trash(top: &Path, trash_name: &str) -> std::io::Result<PathBuf> {
    let ctop = CString::new(top.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid mount path"))?;
    let top_raw = unsafe { libc::open(ctop.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC) };
    if top_raw < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let top_fd = unsafe { OwnedFd::from_raw_fd(top_raw) };
    let trash_fd = open_private_subdir(top_fd.as_raw_fd(), trash_name)?;
    let _files_fd = open_private_subdir(trash_fd.as_raw_fd(), "files")?;
    let _info_fd = open_private_subdir(trash_fd.as_raw_fd(), "info")?;
    Ok(top.join(trash_name))
}

/// Atomically move `from` to `to` without replacing an existing destination
/// (`renameat2(..., RENAME_NOREPLACE)` on Linux, with atomic `hard_link`
/// fallback for files only; never falls back to replacing `rename`, SR-05).
fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    let c_from = CString::new(from.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid source path"))?;
    let c_to = CString::new(to.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid destination path"))?;
    let rc = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            c_from.as_ptr(),
            libc::AT_FDCWD,
            c_to.as_ptr(),
            RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        return Ok(());
    }
    let err = std::io::Error::last_os_error();
    match err.raw_os_error() {
        Some(libc::EEXIST) => Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, err)),
        Some(libc::ENOSYS | libc::EINVAL | libc::EOPNOTSUPP) => {
            std::fs::hard_link(from, to)?;
            std::fs::remove_file(from)
        }
        _ => Err(err),
    }
}

/// Where an item goes, and how its record names its old place: home items
/// by absolute path, per-disk items relative to the disk's top.
fn trash_for(path: &Path) -> Result<(PathBuf, PathBuf), String> {
    let home = home_trash();
    let _ = std::fs::create_dir_all(home.join("files"));
    let _ = std::fs::create_dir_all(home.join("info"));
    let item_dev = disk_of(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if std::fs::metadata(&home).map(|m| m.dev()).ok() == Some(item_dev) {
        return Ok((home, path.to_path_buf()));
    }
    let top = top_of_disk(path).ok_or_else(|| format!("{} can't be moved to the Trash.", path.display()))?;
    let trash_name = format!(".Trash-{}", uid());
    let trash = prepare_per_disk_trash(&top, &trash_name).map_err(|_| no_trash(path))?;
    let relative = path.strip_prefix(&top).map(Path::to_path_buf).unwrap_or_else(|_| path.to_path_buf());
    Ok((trash, relative))
}

/// Whether this disk has a Trash an item could go to. (Strider also rules
/// out GVfs shares, whose FUSE folders can't hold one.)
pub fn can_trash(path: &Path) -> bool {
    trash_for(path).is_ok()
}

fn no_trash(path: &Path) -> String {
    format!("The disk holding \u{201c}{}\u{201d} has no Trash that can be used.", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default())
}

/// `%`-encode a path for a `.trashinfo` file, as the spec asks.
fn encode(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::new();
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~!$&'()*+,;=:@".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Undo `encode`.
fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Move an item to the Trash.
pub fn trash(path: &Path) -> Result<Trashed, String> {
    let (trash, recorded) = trash_for(path)?;
    let name = path.file_name().ok_or_else(|| format!("{} can't be moved to the Trash.", path.display()))?.to_string_lossy().into_owned();
    let date = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S");
    // Claim a name by creating its record first, exclusively; then move the
    // item into place under the same name.
    for n in 1.. {
        let candidate = if n == 1 { name.clone() } else { format!("{name}.{n}") };
        let info = trash.join("info").join(format!("{candidate}.trashinfo"));
        let file = trash.join("files").join(&candidate);
        if file.symlink_metadata().is_ok() {
            continue;
        }
        let claimed = std::fs::OpenOptions::new().write(true).create_new(true).open(&info);
        let mut f = match claimed {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(no_trash(path)),
        };
        use std::io::Write;
        let body = format!("[Trash Info]\nPath={}\nDeletionDate={date}\n", encode(&recorded));
        if f.write_all(body.as_bytes()).is_err() {
            let _ = std::fs::remove_file(&info);
            return Err(no_trash(path));
        }
        match rename_noreplace(path, &file) {
            Ok(()) => return Ok(Trashed { original: path.to_path_buf(), file, info }),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // Another process placed `file` concurrently; release our claim and try next suffix.
                let _ = std::fs::remove_file(&info);
                continue;
            }
            Err(e) => {
                let _ = std::fs::remove_file(&info);
                return Err(format!("\u{201c}{name}\u{201d} couldn't be moved to the Trash: {e}"));
            }
        }
    }
    unreachable!()
}

/// What a trashed file's record says about it.
pub fn record(file: &Path) -> Option<Trashed> {
    let trash = file.parent()?.parent()?;
    let info = trash.join("info").join(format!("{}.trashinfo", file.file_name()?.to_string_lossy()));
    let text = std::fs::read_to_string(&info).ok()?;
    let recorded = text.lines().find_map(|l| l.strip_prefix("Path="))?;
    let recorded = PathBuf::from(decode(recorded));
    let original = if recorded.is_absolute() {
        recorded
    } else {
        // A per-disk trash records paths from the top of its disk.
        trash.parent()?.join(recorded)
    };
    Some(Trashed { original, file: file.to_path_buf(), info })
}

/// Put an item back where it came from. Refuses if something new is there.
pub fn restore(item: &Trashed) -> Result<PathBuf, String> {
    if item.original.symlink_metadata().is_ok() {
        return Err(format!(
            "\u{201c}{}\u{201d} can't be restored: something with that name is already in {}.",
            item.original.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(),
            item.original.parent().map(|p| p.display().to_string()).unwrap_or_default()
        ));
    }
    if let Some(parent) = item.original.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    rename_noreplace(&item.file, &item.original).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!(
                "\u{201c}{}\u{201d} can't be restored: something with that name is already in {}.",
                item.original.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(),
                item.original.parent().map(|p| p.display().to_string()).unwrap_or_default()
            )
        } else {
            format!("Couldn't restore {}: {e}", item.original.display())
        }
    })?;
    let _ = std::fs::remove_file(&item.info);
    Ok(item.original.clone())
}

/// Delete something for good, folders and all.
pub fn delete(path: &Path) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let done = if meta.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    done.map_err(|e| format!("\u{201c}{}\u{201d} couldn't be deleted: {e}", path.display()))
}

/// Delete a trashed item and its record.
pub fn purge(file: &Path) -> Result<(), String> {
    delete(file)?;
    if let Some(item) = record(file) {
        let _ = std::fs::remove_file(item.info);
    }
    Ok(())
}

/// Everything in the home trash, for Empty Trash.
pub fn home_items() -> Vec<PathBuf> {
    std::fs::read_dir(home_files()).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

/// Whether a folder is a trash's `files` folder.
pub fn is_trash_folder(dir: &Path) -> bool {
    dir == home_files() || (dir.ends_with("files") && dir.parent().and_then(|p| p.file_name()).is_some_and(|n| n.to_string_lossy().starts_with(".Trash-")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("freedesktop-trash-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn trash_and_restore_round_trip_with_records() {
                let d = scratch("roundtrip");
        // A home trash inside the scratch folder, on the same disk.
        unsafe { std::env::set_var("XDG_DATA_HOME", d.join("data")) };
        std::fs::create_dir_all(d.join("data")).unwrap();
        let a = d.join("My notes.txt");
        std::fs::write(&a, "x").unwrap();
        let t = trash(&a).unwrap();
        assert!(!a.exists() && t.file.exists());
        let info = std::fs::read_to_string(&t.info).unwrap();
        assert!(info.starts_with("[Trash Info]\nPath=") && info.contains("My%20notes.txt") && info.contains("DeletionDate="), "{info}");
        assert_eq!(record(&t.file).unwrap(), t);
        // A second item with the same name gets its own slot.
        std::fs::write(&a, "y").unwrap();
        let t2 = trash(&a).unwrap();
        assert_ne!(t.file, t2.file);
        assert!(restore(&t2).is_ok() && a.exists());
        assert!(restore(&t).is_err(), "restoring over a newer file is refused");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn per_disk_trash_rejects_symlink_and_regular_file() {
        let d = scratch("symlink-reject");
        let target = d.join("attacker-target");
        std::fs::create_dir(&target).unwrap();
        std::os::unix::fs::symlink(&target, d.join(".Trash-1000")).unwrap();
        let err = prepare_per_disk_trash(&d, ".Trash-1000").unwrap_err();
        assert!(
            matches!(err.raw_os_error(), Some(libc::ELOOP | libc::ENOTDIR)),
            "expected symlink rejection, got: {err:?}"
        );
        // Must not create files/ or info/ inside the symlink target.
        assert!(!target.join("files").exists());
        assert!(!target.join("info").exists());

        // Also reject a regular file occupying .Trash-<uid>.
        let reg = d.join(".Trash-1001");
        std::fs::write(&reg, b"not-a-dir").unwrap();
        let err = prepare_per_disk_trash(&d, ".Trash-1001").unwrap_err();
        assert!(
            matches!(err.raw_os_error(), Some(libc::ENOTDIR)) || err.kind() == std::io::ErrorKind::InvalidInput,
            "expected non-directory rejection, got: {err:?}"
        );

        // Also reject a symlink planted inside .Trash-<uid>/files.
        let trash = d.join(".Trash-1002");
        std::fs::create_dir(&trash).unwrap();
        std::os::unix::fs::symlink(&target, trash.join("files")).unwrap();
        assert!(prepare_per_disk_trash(&d, ".Trash-1002").is_err());

        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn per_disk_trash_tightens_group_and_world_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let d = scratch("perms");
        let trash = d.join(".Trash-2000");
        std::fs::create_dir_all(trash.join("files")).unwrap();
        std::fs::create_dir_all(trash.join("info")).unwrap();
        for p in [&trash, &trash.join("files"), &trash.join("info")] {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o777)).unwrap();
        }
        let prepared = prepare_per_disk_trash(&d, ".Trash-2000").unwrap();
        assert_eq!(prepared, trash);
        for p in [&trash, &trash.join("files"), &trash.join("info")] {
            let mode = std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "expected 0700 on {}, got {mode:o}", p.display());
        }
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn rename_noreplace_never_overwrites_existing_destination() {
        let d = scratch("noreplace");
        let src = d.join("src.txt");
        let dst = d.join("dst.txt");
        std::fs::write(&src, b"source").unwrap();
        std::fs::write(&dst, b"keep-me").unwrap();
        let err = rename_noreplace(&src, &dst).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&dst).unwrap(), b"keep-me");
        assert_eq!(std::fs::read(&src).unwrap(), b"source");

        // Moving to a fresh destination succeeds.
        let fresh = d.join("fresh.txt");
        rename_noreplace(&src, &fresh).unwrap();
        assert!(!src.exists());
        assert_eq!(std::fs::read(&fresh).unwrap(), b"source");
        std::fs::remove_dir_all(d).ok();
    }
}
