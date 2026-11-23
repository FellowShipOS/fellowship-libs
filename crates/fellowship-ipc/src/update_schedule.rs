//! When the desktop checks for updates on its own (DESK-018): every day or
//! every week on a chosen day, at a chosen time, as Windows Update offers.
//! Chosen in Settings → Updates, kept in `~/.config/fellowship/updates`,
//! and carried out by the shell, which re-reads it every minute, so a change
//! applies without restarting anything.

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Frequency {
    Off,
    #[default]
    Daily,
    Weekly,
}

impl Frequency {
    pub const ALL: [Frequency; 3] = [Frequency::Off, Frequency::Daily, Frequency::Weekly];

    fn key(self) -> &'static str {
        match self {
            Frequency::Off => "off",
            Frequency::Daily => "daily",
            Frequency::Weekly => "weekly",
        }
    }
}

impl std::fmt::Display for Frequency {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Frequency::Off => "Off",
            Frequency::Daily => "Every day",
            Frequency::Weekly => "Every week",
        })
    }
}

/// A day of the week, Monday first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Day(pub u8);

impl Day {
    pub const ALL: [Day; 7] = [Day(0), Day(1), Day(2), Day(3), Day(4), Day(5), Day(6)];
    const NAMES: [&'static str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

    fn key(self) -> String {
        Self::NAMES[self.0 as usize % 7].to_lowercase()
    }
}

impl std::fmt::Display for Day {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(Self::NAMES[self.0 as usize % 7])
    }
}

/// A time of day, to the minute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
}

impl Time {
    /// Every half hour of the day, for a picker.
    pub fn half_hours() -> Vec<Time> {
        (0..48).map(|i| Time { hour: i / 2, minute: (i % 2) * 30 }).collect()
    }

    fn parse(text: &str) -> Option<Time> {
        let (h, m) = text.trim().split_once(':')?;
        let (hour, minute) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
        (hour < 24 && minute < 60).then_some(Time { hour, minute })
    }
}

impl Default for Time {
    fn default() -> Self {
        Time { hour: 2, minute: 0 }
    }
}

/// 2:00 AM, as the clock in the top bar would say it.
impl std::fmt::Display for Time {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (twelve, half) = match self.hour {
            0 => (12, "AM"),
            h @ 1..=11 => (h, "AM"),
            12 => (12, "PM"),
            h => (h - 12, "PM"),
        };
        write!(f, "{twelve}:{:02} {half}", self.minute)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Schedule {
    pub frequency: Frequency,
    /// Used when weekly.
    pub day: Day,
    pub time: Time,
}

impl Schedule {
    /// `check`, `day` and `time` lines; anything unreadable keeps its default.
    pub fn parse(text: &str) -> Schedule {
        let mut s = Schedule::default();
        for (key, value) in text.lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| l.split_once('=')) {
            let value = value.trim();
            match key.trim() {
                "check" => {
                    if let Some(f) = Frequency::ALL.into_iter().find(|f| f.key() == value) {
                        s.frequency = f;
                    }
                }
                "day" => {
                    if let Some(d) = Day::ALL.into_iter().find(|d| d.key() == value.to_lowercase()) {
                        s.day = d;
                    }
                }
                "time" => {
                    if let Some(t) = Time::parse(value) {
                        s.time = t;
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn format(&self) -> String {
        format!(
            "# When to check for updates: check = off, daily or weekly; day for weekly; time as HH:MM.\ncheck = {}\nday = {}\ntime = {:02}:{:02}\n",
            self.frequency.key(),
            self.day.key(),
            self.time.hour,
            self.time.minute
        )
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

pub fn save(schedule: &Schedule) -> Result<(), String> {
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
        let weekly = Schedule { frequency: Frequency::Weekly, day: Day(5), time: Time { hour: 14, minute: 30 } };
        assert_eq!(Schedule::parse(&weekly.format()), weekly);
        for f in Frequency::ALL {
            let s = Schedule { frequency: f, ..Schedule::default() };
            assert_eq!(Schedule::parse(&s.format()), s);
        }
    }

    #[test]
    fn the_default_is_every_day_at_two_in_the_morning() {
        assert_eq!(Schedule::parse(""), Schedule { frequency: Frequency::Daily, day: Day(0), time: Time { hour: 2, minute: 0 } });
        // The earlier file's "6h" and nonsense keep the defaults.
        assert_eq!(Schedule::parse("check = 6h\ntime = 25:00\n"), Schedule::default());
    }

    #[test]
    fn times_read_as_the_clock_shows_them() {
        assert_eq!(Time { hour: 0, minute: 0 }.to_string(), "12:00 AM");
        assert_eq!(Time { hour: 2, minute: 0 }.to_string(), "2:00 AM");
        assert_eq!(Time { hour: 12, minute: 30 }.to_string(), "12:30 PM");
        assert_eq!(Time { hour: 23, minute: 30 }.to_string(), "11:30 PM");
        assert_eq!(Time::half_hours().len(), 48);
    }
}
