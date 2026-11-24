//! Which FellowshipOS this is: the installed `fellowship-desktop` package's
//! version, as the update feed and the upgrade script deliver it. The crates'
//! own version numbers are not the release.

/// `0.4.6`, or `0.4.6+git202611230422.c28a08c` on a build from source.
pub fn installed() -> Option<String> {
    let status = std::fs::read_to_string("/var/lib/dpkg/status").ok()?;
    version_in(&status, "fellowship-desktop")
}

/// The version of `package` in a dpkg status file, if it is installed.
pub fn version_in(status: &str, package: &str) -> Option<String> {
    status.split("\n\n").find_map(|stanza| {
        let mut name = None;
        let mut version = None;
        let mut installed = false;
        for line in stanza.lines() {
            if let Some(v) = line.strip_prefix("Package: ") {
                name = Some(v.trim());
            } else if let Some(v) = line.strip_prefix("Version: ") {
                version = Some(v.trim());
            } else if let Some(v) = line.strip_prefix("Status: ") {
                installed = v.trim().ends_with(" installed");
            }
        }
        (name == Some(package) && installed).then(|| version.map(str::to_string)).flatten()
    })
}

/// The release a version belongs to: `0.4.6` for
/// `0.4.6+git202611230422.c28a08c+dirty`.
pub fn release(version: &str) -> &str {
    version.split(['+', '~', '-']).next().unwrap_or(version)
}

/// The build, when it is not a published release: `git202611230422.c28a08c+dirty`.
pub fn build(version: &str) -> Option<&str> {
    version.split_once('+').map(|(_, rest)| rest)
}

/// What a version is called: `The Shire` for 0.x and for 1.0's release
/// candidates, `Rivendell` for 1.x. The names are in `CODENAMES`.
pub fn codename(version: &str) -> Option<&'static str> {
    let major: u32 = version.split('.').next()?.parse().ok()?;
    // Only what comes before a `+`: a build's own name may have a `~`.
    let candidate = version.split('+').next().unwrap_or(version).contains('~');
    let major = if candidate { major.saturating_sub(1) } else { major };
    include_str!("../../../CODENAMES").lines().find_map(|line| {
        let (number, name) = line.split_once(' ')?;
        (number.parse() == Ok(major)).then(|| name.trim())
    })
}

/// `0.4.6 (The Shire)`, `1.0.0 RC 1 (The Shire)`, or the release alone where
/// it has no name.
pub fn named(version: &str) -> String {
    let before_build = version.split('+').next().unwrap_or(version);
    let number = match before_build.split_once("~rc") {
        Some((number, rc)) => format!("{number} RC {rc}"),
        None => release(version).to_string(),
    };
    match codename(version) {
        Some(name) => format!("{number} ({name})"),
        None => number,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "Package: fellowship-dummy\nStatus: install ok installed\nVersion: 9.9\n\nPackage: fellowship-desktop\nStatus: install ok installed\nPriority: optional\nVersion: 0.4.6+git202611230422.c28a08c+dirty\nDescription: The FellowshipOS desktop\n\nPackage: gone\nStatus: deinstall ok config-files\nVersion: 1.0\n";

    #[test]
    fn the_installed_desktop_package_is_the_release() {
        assert_eq!(version_in(STATUS, "fellowship-desktop").as_deref(), Some("0.4.6+git202611230422.c28a08c+dirty"));
        assert_eq!(version_in(STATUS, "gone"), None, "removed, only its settings left");
        assert_eq!(version_in(STATUS, "absent"), None);
    }

    #[test]
    fn releases_have_names() {
        assert_eq!(codename("0.5.4"), Some("The Shire"));
        assert_eq!(codename("0.4.6+git202611230422.c28a08c+dirty"), Some("The Shire"));
        assert_eq!(codename("1.0.0~rc1"), Some("The Shire"), "not 1.0 yet");
        assert_eq!(codename("1.0.0"), Some("Rivendell"));
        assert_eq!(codename("1.2.0+git1.a~b"), Some("Rivendell"));
        assert_eq!(codename("99.0"), None);
        assert_eq!(named("0.5.4"), "0.5.4 (The Shire)");
        assert_eq!(named("1.0.0~rc1"), "1.0.0 RC 1 (The Shire)");
        assert_eq!(named("99.0+git1"), "99.0");
    }

    #[test]
    fn a_build_from_source_names_its_release_and_its_build() {
        let v = "0.4.6+git202611230422.c28a08c+dirty";
        assert_eq!(release(v), "0.4.6");
        assert_eq!(build(v), Some("git202611230422.c28a08c+dirty"));
        assert_eq!(build("0.4.6"), None);
    }
}
