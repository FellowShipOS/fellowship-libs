//! Dark, light, or following the day.
//!
//! The choice is kept in `~/.config/fellowship/mode`, a small `key = value`
//! file that Settings writes:
//!
//! ```text
//! mode = auto          # dark, light or auto
//! follows = sun        # sun (sunrise and sunset) or hours
//! light-from = 07:00   # the hours, when it follows them
//! dark-from = 19:00
//! ```
//!
//! `FELLOWSHIP_MODE` (dark, light or auto) overrides `mode` for one session.
//!
//! The desktop is its own "system": fellowship-portal is what tells other apps
//! dark or light, so there is no outside preference to follow. Auto follows the
//! day instead, as Chris chose (2026-11-20): sunrise and sunset where the time
//! zone is, or hours he sets. Sunrise and sunset need no location service; the
//! time zone's own place, from the system's zone table, is close enough to
//! say when it gets dark.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, Datelike, Duration, FixedOffset, Local, NaiveDate, NaiveTime, Offset, TimeZone, Timelike, Utc};

use crate::Mode;

/// What the person chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Dark,
    Light,
    Auto,
}

impl Choice {
    pub fn value(self) -> &'static str {
        match self {
            Choice::Dark => "dark",
            Choice::Light => "light",
            Choice::Auto => "auto",
        }
    }

    pub fn parse(v: &str) -> Option<Choice> {
        match v.trim() {
            "dark" => Some(Choice::Dark),
            "light" => Some(Choice::Light),
            "auto" | "system" => Some(Choice::Auto),
            _ => None,
        }
    }
}

/// What Auto follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follows {
    Sun,
    Hours,
}

/// The whole setting, as kept in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub choice: Choice,
    pub follows: Follows,
    pub light_from: NaiveTime,
    pub dark_from: NaiveTime,
}

pub const DEFAULT_LIGHT_FROM: NaiveTime = match NaiveTime::from_hms_opt(7, 0, 0) {
    Some(t) => t,
    None => unreachable!(),
};
pub const DEFAULT_DARK_FROM: NaiveTime = match NaiveTime::from_hms_opt(19, 0, 0) {
    Some(t) => t,
    None => unreachable!(),
};

impl Default for Setting {
    /// Dark, as Fellowship has always been. Auto, when chosen, starts on the sun.
    fn default() -> Self {
        Setting { choice: Choice::Dark, follows: Follows::Sun, light_from: DEFAULT_LIGHT_FROM, dark_from: DEFAULT_DARK_FROM }
    }
}

fn parse_time(v: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(v.trim(), "%H:%M").ok()
}

impl Setting {
    /// Read the file's text. Unknown or broken lines are skipped, so a bad
    /// value costs that one setting, not the rest.
    pub fn parse(text: &str) -> Setting {
        let mut s = Setting::default();
        for line in text.lines() {
            let Some((k, v)) = line.split('#').next().and_then(|l| l.split_once('=')) else { continue };
            match k.trim() {
                "mode" => s.choice = Choice::parse(v).unwrap_or(s.choice),
                "follows" => match v.trim() {
                    "sun" => s.follows = Follows::Sun,
                    "hours" => s.follows = Follows::Hours,
                    _ => {}
                },
                "light-from" => s.light_from = parse_time(v).unwrap_or(s.light_from),
                "dark-from" => s.dark_from = parse_time(v).unwrap_or(s.dark_from),
                _ => {}
            }
        }
        s
    }

    /// The whole file.
    pub fn to_text(&self) -> String {
        format!(
            "# Written by Fellowship Settings: dark, light or auto, and what auto follows.\n\
             mode = {}\nfollows = {}\nlight-from = {}\ndark-from = {}\n",
            self.choice.value(),
            match self.follows {
                Follows::Sun => "sun",
                Follows::Hours => "hours",
            },
            self.light_from.format("%H:%M"),
            self.dark_from.format("%H:%M"),
        )
    }
}

/// `~/.config/fellowship/mode`.
pub fn setting_file() -> Option<PathBuf> {
    crate::config_home().map(|c| c.join("fellowship/mode"))
}

/// Whether `FELLOWSHIP_MODE` overrides the file's `mode` for this session.
pub fn env_override() -> Option<Choice> {
    std::env::var("FELLOWSHIP_MODE").ok().and_then(|v| Choice::parse(&v))
}

/// The saved setting, without the session override.
pub fn saved() -> Setting {
    setting_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| Setting::parse(&t)).unwrap_or_default()
}

/// The setting in force: the saved one, with `FELLOWSHIP_MODE` applied.
pub fn setting() -> Setting {
    let mut s = saved();
    if let Some(choice) = env_override() {
        s.choice = choice;
    }
    s
}

/// The time zone's own place, as the zone table gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// The zone's name, e.g. `America/New_York`.
    pub zone: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl Place {
    /// The place's name for people: `New York`.
    pub fn name(&self) -> String {
        self.zone.rsplit('/').next().unwrap_or(&self.zone).replace('_', " ")
    }
}

/// The session's time zone name: `TZ`, else where `/etc/localtime` points,
/// else `/etc/timezone`.
pub fn zone_name() -> Option<String> {
    fn after_zoneinfo(p: &str) -> Option<String> {
        let rest = p.rsplit_once("zoneinfo/").map(|(_, r)| r)?;
        let rest = rest.strip_prefix("posix/").or_else(|| rest.strip_prefix("right/")).unwrap_or(rest);
        (!rest.is_empty()).then(|| rest.to_string())
    }
    if let Ok(tz) = std::env::var("TZ") {
        let tz = tz.trim().trim_start_matches(':');
        if tz.starts_with('/') {
            return after_zoneinfo(tz);
        }
        if !tz.is_empty() {
            return Some(tz.to_string());
        }
    }
    if let Some(name) = std::fs::read_link("/etc/localtime").ok().and_then(|p| after_zoneinfo(&p.to_string_lossy())) {
        return Some(name);
    }
    std::fs::read_to_string("/etc/timezone").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// `+404251` or `+4042` as degrees.
fn degrees(s: &str, deg_digits: usize) -> Option<f64> {
    let (sign, digits) = match s.as_bytes().first()? {
        b'+' => (1.0, &s[1..]),
        b'-' => (-1.0, &s[1..]),
        _ => return None,
    };
    if !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let part = |from: usize, len: usize| digits.get(from..from + len).and_then(|d| d.parse::<f64>().ok());
    let d = part(0, deg_digits)?;
    let m = part(deg_digits, 2)?;
    let sec = if digits.len() == deg_digits + 4 { part(deg_digits + 2, 2)? } else { 0.0 };
    if digits.len() != deg_digits + 2 && digits.len() != deg_digits + 4 {
        return None;
    }
    Some(sign * (d + m / 60.0 + sec / 3600.0))
}

/// `+404251-0740023` as (latitude, longitude).
fn coordinates(s: &str) -> Option<(f64, f64)> {
    let split = s[1..].find(['+', '-'])? + 1;
    Some((degrees(&s[..split], 2)?, degrees(&s[split..], 3)?))
}

/// Look a zone up in the zone tables' text.
pub fn place_in(table: &str, zone: &str) -> Option<Place> {
    table.lines().filter(|l| !l.starts_with('#')).find_map(|line| {
        let mut cols = line.split('\t');
        let (_, coords, name) = (cols.next()?, cols.next()?, cols.next()?);
        if name != zone {
            return None;
        }
        let (latitude, longitude) = coordinates(coords)?;
        Some(Place { zone: zone.to_string(), latitude, longitude })
    })
}

fn zoneinfo_dir() -> PathBuf {
    std::env::var_os("FELLOWSHIP_ZONEINFO").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/usr/share/zoneinfo"))
}

fn find_place(dir: &Path, zone: &str) -> Result<Place, String> {
    for table in ["zone1970.tab", "zone.tab"] {
        let Ok(text) = std::fs::read_to_string(dir.join(table)) else {
            continue;
        };
        if let Some(place) = place_in(&text, zone) {
            return Ok(place);
        }
    }
    Err(format!("the time zone {zone} has no place in the system's zone table"))
}

/// The session's time zone's place, or why there is none. Kept until the time
/// zone changes, so asking every second costs nothing.
pub fn place() -> Result<Place, String> {
    static CACHE: Mutex<Option<(String, Result<Place, String>)>> = Mutex::new(None);
    let Some(zone) = zone_name() else {
        return Err("the time zone isn't set".into());
    };
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, found)) = cache.as_ref().filter(|(z, _)| *z == zone) {
        return found.clone();
    }
    let found = find_place(&zoneinfo_dir(), &zone);
    *cache = Some((zone, found.clone()));
    found
}

/// The sun on one day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sun {
    /// Sunrise and sunset, local time.
    RisesAndSets(NaiveTime, NaiveTime),
    /// It doesn't set (polar day).
    Up,
    /// It doesn't rise (polar night).
    Down,
}

/// Sunrise and sunset on `date` at a place, in the time at `offset`. NOAA's
/// approximation; a minute or two out, which is close enough for a desktop.
pub fn sun(date: NaiveDate, latitude: f64, longitude: f64, offset: FixedOffset) -> Sun {
    use std::f64::consts::PI;
    let gamma = 2.0 * PI / 365.0 * (date.ordinal0() as f64);
    let eqtime = 229.18
        * (0.000075 + 0.001868 * gamma.cos() - 0.032077 * gamma.sin() - 0.014615 * (2.0 * gamma).cos()
            - 0.040849 * (2.0 * gamma).sin());
    let decl = 0.006918 - 0.399912 * gamma.cos() + 0.070257 * gamma.sin() - 0.006758 * (2.0 * gamma).cos()
        + 0.000907 * (2.0 * gamma).sin()
        - 0.002697 * (3.0 * gamma).cos()
        + 0.00148 * (3.0 * gamma).sin();
    let lat = latitude.to_radians();
    let cos_ha = (90.833f64.to_radians().cos()) / (lat.cos() * decl.cos()) - lat.tan() * decl.tan();
    if cos_ha > 1.0 {
        return Sun::Down;
    }
    if cos_ha < -1.0 {
        return Sun::Up;
    }
    let ha = cos_ha.acos().to_degrees();
    let at = |utc_minutes: f64| {
        let midnight = Utc.from_utc_datetime(&date.and_time(NaiveTime::MIN));
        let utc = midnight + Duration::seconds((utc_minutes * 60.0).round() as i64);
        let local = utc.with_timezone(&offset).time();
        // Whole minutes, as the clock shows them.
        local.with_second(0).unwrap_or(local).with_nanosecond(0).unwrap_or(local)
    };
    Sun::RisesAndSets(at(720.0 - 4.0 * (longitude + ha) - eqtime), at(720.0 - 4.0 * (longitude - ha) - eqtime))
}

/// What the setting comes to right now.
#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub mode: Mode,
    /// For auto: today's light hours, when the sun rises and sets.
    pub light_hours: Option<(NaiveTime, NaiveTime)>,
    /// For auto: what the hours come from, in words, or why they fell back.
    pub source: Option<String>,
    /// For auto following the sun when it can't: why, for the screen.
    pub problem: Option<String>,
}

fn within(t: NaiveTime, from: NaiveTime, to: NaiveTime) -> bool {
    if from <= to { t >= from && t < to } else { t >= from || t < to }
}

/// What `setting` comes to at `now`, with the time zone's place (or why
/// there is none) given, so this can be checked at any time and place.
pub fn resolve_at(setting: &Setting, now: DateTime<FixedOffset>, place: Result<Place, String>) -> Now {
    let plain = |mode| Now { mode, light_hours: None, source: None, problem: None };
    match setting.choice {
        Choice::Dark => return plain(Mode::Dark),
        Choice::Light => return plain(Mode::Light),
        Choice::Auto => {}
    }
    let by_hours = |problem: Option<String>| {
        let (from, to) = (setting.light_from, setting.dark_from);
        Now {
            mode: if within(now.time(), from, to) { Mode::Light } else { Mode::Dark },
            light_hours: Some((from, to)),
            source: Some("the hours you set".into()),
            problem,
        }
    };
    if setting.follows == Follows::Hours {
        return by_hours(None);
    }
    let place = match place {
        Ok(p) => p,
        Err(why) => {
            return by_hours(Some(format!("Sunrise and sunset can't be worked out: {why}. The set hours are used meanwhile.")));
        }
    };
    let from = format!("sunrise and sunset in {}", place.name());
    match sun(now.date_naive(), place.latitude, place.longitude, now.offset().fix()) {
        Sun::RisesAndSets(rise, set) => Now {
            mode: if within(now.time(), rise, set) { Mode::Light } else { Mode::Dark },
            light_hours: Some((rise, set)),
            source: Some(from),
            problem: None,
        },
        Sun::Up => Now { mode: Mode::Light, light_hours: None, source: Some(format!("{from}: the sun doesn't set today")), problem: None },
        Sun::Down => Now { mode: Mode::Dark, light_hours: None, source: Some(format!("{from}: the sun doesn't rise today")), problem: None },
    }
}

/// What the session's setting comes to now, here.
pub fn resolve(setting: &Setting) -> Now {
    let now = Local::now();
    let place = if setting.choice == Choice::Auto && setting.follows == Follows::Sun { place() } else { Err(String::new()) };
    resolve_at(setting, now.fixed_offset(), place)
}

/// The mode the session should be in now.
pub fn now() -> Mode {
    resolve(&setting()).mode
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    const TABLE: &str = "# comment\n\
        GB,GG,IM,JE\t+513030-0000731\tEurope/London\n\
        US\t+404251-0740023\tAmerica/New_York\tEastern (most areas)\n\
        NO,SJ\t+7800+01600\tArctic/Longyearbyen\n";

    #[test]
    fn the_file_reads_back_what_it_wrote() {
        let s = Setting { choice: Choice::Auto, follows: Follows::Hours, light_from: t(6, 30), dark_from: t(20, 15) };
        assert_eq!(Setting::parse(&s.to_text()), s);
        assert_eq!(Setting::parse(""), Setting::default());
        let broken = Setting::parse("mode = purple\nlight-from = 25:99\nfollows = hours\n");
        assert_eq!(broken, Setting { follows: Follows::Hours, ..Setting::default() });
    }

    #[test]
    fn a_zone_is_found_with_its_place() {
        let ny = place_in(TABLE, "America/New_York").unwrap();
        assert!((ny.latitude - 40.714).abs() < 0.001 && (ny.longitude + 74.006).abs() < 0.001, "{ny:?}");
        assert_eq!(ny.name(), "New York");
        let lyb = place_in(TABLE, "Arctic/Longyearbyen").unwrap();
        assert_eq!((lyb.latitude, lyb.longitude), (78.0, 16.0));
        assert!(place_in(TABLE, "Etc/UTC").is_none());
    }

    #[test]
    fn the_sun_rises_and_sets_about_when_the_almanac_says() {
        // New York, 21 June 2026, EDT: sunrise 05:25, sunset 20:31.
        let edt = FixedOffset::west_opt(4 * 3600).unwrap();
        let june = NaiveDate::from_ymd_opt(2026, 6, 21).unwrap();
        let Sun::RisesAndSets(rise, set) = sun(june, 40.714, -74.006, edt) else { panic!() };
        assert!((rise - t(5, 25)).num_minutes().abs() <= 3, "{rise}");
        assert!((set - t(20, 31)).num_minutes().abs() <= 3, "{set}");
        // London, 21 December 2026, GMT: sunrise 08:04, sunset 15:53.
        let dec = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let Sun::RisesAndSets(rise, set) = sun(dec, 51.508, -0.125, FixedOffset::east_opt(0).unwrap()) else { panic!() };
        assert!((rise - t(8, 4)).num_minutes().abs() <= 3, "{rise}");
        assert!((set - t(15, 53)).num_minutes().abs() <= 3, "{set}");
        // Svalbard has midnight sun in June and polar night in December.
        assert_eq!(sun(june, 78.0, 16.0, FixedOffset::east_opt(7200).unwrap()), Sun::Up);
        assert_eq!(sun(dec, 78.0, 16.0, FixedOffset::east_opt(3600).unwrap()), Sun::Down);
    }

    fn at(h: u32, m: u32) -> DateTime<FixedOffset> {
        let edt = FixedOffset::west_opt(4 * 3600).unwrap();
        edt.from_local_datetime(&NaiveDate::from_ymd_opt(2026, 6, 21).unwrap().and_time(t(h, m))).unwrap()
    }

    #[test]
    fn auto_follows_the_sun_or_the_hours() {
        let ny = || place_in(TABLE, "America/New_York").ok_or_else(String::new);
        let sun = Setting { choice: Choice::Auto, ..Setting::default() };
        assert_eq!(resolve_at(&sun, at(5, 0), ny()).mode, Mode::Dark);
        assert_eq!(resolve_at(&sun, at(12, 0), ny()).mode, Mode::Light);
        assert_eq!(resolve_at(&sun, at(20, 0), ny()).mode, Mode::Light);
        assert_eq!(resolve_at(&sun, at(21, 0), ny()).mode, Mode::Dark);
        let now = resolve_at(&sun, at(12, 0), ny());
        assert_eq!(now.source.as_deref(), Some("sunrise and sunset in New York"));

        let hours = Setting { follows: Follows::Hours, ..sun.clone() };
        assert_eq!(resolve_at(&hours, at(6, 59), ny()).mode, Mode::Dark);
        assert_eq!(resolve_at(&hours, at(7, 0), ny()).mode, Mode::Light);
        assert_eq!(resolve_at(&hours, at(19, 0), ny()).mode, Mode::Dark);

        // Hours that cross midnight: light through the night.
        let night = Setting { light_from: t(22, 0), dark_from: t(6, 0), ..hours.clone() };
        assert_eq!(resolve_at(&night, at(23, 0), ny()).mode, Mode::Light);
        assert_eq!(resolve_at(&night, at(12, 0), ny()).mode, Mode::Dark);

        // No place: the hours, and the reason, for the screen.
        let lost = resolve_at(&sun, at(12, 0), Err("the time zone is UTC".into()));
        assert_eq!(lost.mode, Mode::Light);
        assert!(lost.problem.unwrap().contains("the time zone is UTC"));

        let fixed = Setting { choice: Choice::Light, ..sun };
        assert_eq!(resolve_at(&fixed, at(2, 0), ny()).mode, Mode::Light);
    }
}
