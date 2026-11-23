//! How often the desktop checks for updates on its own (DESK-018): chosen
//! in Settings → Updates, kept in `~/.config/fellowship/updates`, and acted
//! on by the shell, which re-reads it before every check, so a change
//! applies without restarting anything.

use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Schedule {
    Off,
    SixHours,
    #[default]
    Daily,
    Weekly,
}

impl Schedule {
    pub const ALL: [Schedule; 4] = [Schedule::Off, Schedule::SixHours, Schedule::Daily, Schedule::Weekly];

    pub fn every(self) -> Option<Duration> {
        match self {
            Schedule::Off => None,
            Schedule::SixHours => Some(Duration::from_secs(6 * 3600)),
            Schedule::Daily => Some(Duration::from_secs(24 * 3600)),
            Schedule::Weekly => Some(Duration::from_secs(7 * 24 * 3600)),
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Schedule::Off => "Off",
            Schedule::SixHours => "Every 6 hours",
            Schedule::Daily => "Daily",
            Schedule::Weekly => "Weekly",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Schedule::Off => "off",
            Schedule::SixHours => "6h",
            Schedule::Daily => "daily",
            Schedule::Weekly => "weekly",
        }
    }

    /// The `check = …` line; anything unreadable is the default.
    pub fn parse(text: &str) -> Schedule {
        text.lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == "check")
            .and_then(|(_, v)| Schedule::ALL.into_iter().find(|s| s.key() == v.trim()))
            .unwrap_or_default()
    }

    pub fn format(self) -> String {
        format!("# How often to check for updates: off, 6h, daily or weekly.\ncheck = {}\n", self.key())
    }
}

impl std::fmt::Display for Schedule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.words())
    }
}

fn path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("fellowship/updates"))
}

pub fn load() -> Schedule {
    path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Schedule::parse(&t)).unwrap_or_default()
}

pub fn save(schedule: Schedule) -> Result<(), String> {
    let path = path().ok_or("no home directory to save the update schedule in")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("new");
    std::fs::write(&tmp, schedule.format()).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_schedule_survives_being_written_and_read() {
        for s in Schedule::ALL {
            assert_eq!(Schedule::parse(&s.format()), s);
        }
        assert_eq!(Schedule::parse("check = fortnightly\n"), Schedule::Daily, "unknown is the default");
        assert_eq!(Schedule::parse(""), Schedule::Daily);
        assert_eq!(Schedule::Off.every(), None);
    }
}
