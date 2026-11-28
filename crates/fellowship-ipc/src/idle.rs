//! What happens when the computer is left alone: dim the screen, turn it
//! off, go to sleep, each after its own time, on battery and plugged in
//! apart. Chosen in Settings → Power, kept in `~/.config/fellowship/idle`
//! by the compositor, which does the timing.
//!
//! Locking after a while alone is here too, timed apart from the screen: a
//! screen that turns off does not lock unless the lock's own time has also
//! come. Turning it off never turns off Super+L, the Lock row, or the lock
//! before sleep.

use serde::{Deserialize, Serialize};

/// Seconds, or `None` for never.
pub type After = Option<u32>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdleSettings {
    pub dim: After,
    pub screen_off_battery: After,
    pub screen_off_plugged: After,
    pub sleep_battery: After,
    pub sleep_plugged: After,
    /// Lock the screen after this long alone. Defaulted so a Settings from
    /// before the lock screen, which doesn't send it, still parses.
    #[serde(default = "default_lock")]
    pub lock: After,
}

fn default_lock() -> After {
    Some(600)
}

impl Default for IdleSettings {
    /// As Windows does, except that plugged in never sleeps by itself: a
    /// long job left running shouldn't be cut off.
    fn default() -> Self {
        IdleSettings {
            dim: Some(120),
            screen_off_battery: Some(300),
            screen_off_plugged: Some(600),
            sleep_battery: Some(900),
            sleep_plugged: None,
            lock: default_lock(),
        }
    }
}

impl IdleSettings {
    pub fn screen_off(&self, on_battery: bool) -> After {
        if on_battery { self.screen_off_battery } else { self.screen_off_plugged }
    }

    pub fn sleep(&self, on_battery: bool) -> After {
        if on_battery { self.sleep_battery } else { self.sleep_plugged }
    }
}

/// The times a picker offers, in seconds.
pub const DIM_CHOICES: &[After] = &[None, Some(30), Some(60), Some(120), Some(300)];
pub const SCREEN_OFF_CHOICES: &[After] =
    &[None, Some(60), Some(120), Some(180), Some(300), Some(600), Some(900), Some(1800), Some(3600)];
pub const SLEEP_CHOICES: &[After] =
    &[None, Some(300), Some(600), Some(900), Some(1800), Some(2700), Some(3600), Some(7200)];

pub const LOCK_CHOICES: &[After] =
    &[None, Some(60), Some(120), Some(300), Some(600), Some(900), Some(1800), Some(3600)];

/// "Never", "30 seconds", "5 minutes", "1 hour".
pub fn words(after: After) -> String {
    match after {
        None => "Never".into(),
        Some(s) if s < 60 => format!("{s} seconds"),
        Some(60) => "1 minute".into(),
        Some(s) if s < 3600 => format!("{} minutes", s / 60),
        Some(3600) => "1 hour".into(),
        Some(s) => format!("{} hours", s / 3600),
    }
}

fn value(after: After) -> String {
    after.map(|s| s.to_string()).unwrap_or_else(|| "never".into())
}

fn read(text: &str) -> Option<After> {
    match text.trim() {
        "never" => Some(None),
        n => n.parse().ok().map(Some),
    }
}

pub fn parse(text: &str) -> (IdleSettings, Vec<String>) {
    let mut s = IdleSettings::default();
    let mut problems = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, v)) = line.split_once('=') else {
            problems.push(format!("line {}: no '='", n + 1));
            continue;
        };
        let Some(after) = read(v) else {
            problems.push(format!("line {}: {:?} is not seconds or never", n + 1, v.trim()));
            continue;
        };
        match key.trim() {
            "dim" => s.dim = after,
            "screen-off-battery" => s.screen_off_battery = after,
            "screen-off-plugged" => s.screen_off_plugged = after,
            "sleep-battery" => s.sleep_battery = after,
            "sleep-plugged" => s.sleep_plugged = after,
            "lock" => s.lock = after,
            other => problems.push(format!("line {}: unknown setting {other:?}", n + 1)),
        }
    }
    (s, problems)
}

pub fn format(s: &IdleSettings) -> String {
    format!(
        "# When the computer is left alone: seconds, or never.\n\
         dim = {}\nscreen-off-battery = {}\nscreen-off-plugged = {}\nsleep-battery = {}\nsleep-plugged = {}\nlock = {}\n",
        value(s.dim),
        value(s.screen_off_battery),
        value(s.screen_off_plugged),
        value(s.sleep_battery),
        value(s.sleep_plugged),
        value(s.lock),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_being_written_and_read() {
        let s = IdleSettings { dim: None, screen_off_battery: Some(60), screen_off_plugged: None, sleep_battery: Some(7200), sleep_plugged: Some(1800), lock: None };
        let (back, problems) = parse(&format(&s));
        assert_eq!(back, s);
        assert!(problems.is_empty());
    }

    #[test]
    fn a_bad_line_keeps_its_default_and_says_why() {
        let (s, problems) = parse("dim = soon\nsleep-plugged = 600\n");
        assert_eq!(s.dim, IdleSettings::default().dim);
        assert_eq!(s.sleep_plugged, Some(600));
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn a_file_from_before_the_lock_screen_locks_after_ten_minutes() {
        let (s, problems) = parse("dim = 300\nsleep-plugged = never\n");
        assert_eq!(s.lock, Some(600));
        assert!(problems.is_empty());
        let old: IdleSettings = serde_json::from_str(
            r#"{"dim":120,"screen_off_battery":300,"screen_off_plugged":600,"sleep_battery":900,"sleep_plugged":null}"#,
        )
        .unwrap();
        assert_eq!(old.lock, Some(600));
    }

    #[test]
    fn times_read_naturally() {
        assert_eq!(words(None), "Never");
        assert_eq!(words(Some(30)), "30 seconds");
        assert_eq!(words(Some(60)), "1 minute");
        assert_eq!(words(Some(900)), "15 minutes");
        assert_eq!(words(Some(3600)), "1 hour");
        assert_eq!(words(Some(7200)), "2 hours");
    }
}
