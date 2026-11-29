//! The shape of a notification, shared by the daemon that keeps them and
//! the shell that draws them, plus the persisted preferences (Do Not Disturb
//! and muted apps) shared by the daemon and Settings.
//!
//! The daemon owns `org.freedesktop.Notifications` (the standard interface
//! apps already speak) and a small Fellowship interface for what the
//! standard never defined: the history, the unread count, do-not-disturb,
//! and per-app mute. The history travels over that interface as JSON lines
//! of `Record`, which keeps the shell free of a zbus dependency of its own.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Why a notification went away, as the standard's `NotificationClosed`
/// reasons: expired, dismissed by the person, closed by a call.
pub const CLOSED_EXPIRED: u32 = 1;
pub const CLOSED_DISMISSED: u32 = 2;
pub const CLOSED_PROGRAMMATIC: u32 = 3;

/// One notification, as kept in the history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub id: u32,
    /// The app that sent it, as it named itself.
    pub app: String,
    /// The freedesktop `desktop-entry` hint when the app sent one (without
    /// trailing `.desktop`). Empty when not sent.
    #[serde(default)]
    pub desktop_entry: String,
    pub summary: String,
    pub body: String,
    /// The icon as the app named it: a path, a URI, or a themed icon name.
    /// Empty when the app gave none.
    pub icon: String,
    /// 0 low, 1 normal, 2 critical, from the urgency hint. Critical ones
    /// stay until dismissed.
    pub urgency: u8,
    /// Button key and label, in pairs, as the standard sends them.
    pub actions: Vec<String>,
    /// Milliseconds since the epoch, when it was shown.
    pub shown_ms: u64,
    /// When it stops being on screen, in the same clock; None means it
    /// stays: critical ones, and those asked to persist.
    pub expires_ms: Option<u64>,
    /// Set once it has gone from the screen, with the standard's reason.
    pub closed: Option<u32>,
    /// Whether the person has seen it since; the bell's count is these.
    pub unread: bool,
}

/// What a Notify call asked for, already read out of the hints.
#[derive(Debug, Clone, PartialEq)]
pub struct New {
    pub app: String,
    pub desktop_entry: String,
    pub replaces_id: u32,
    pub icon: String,
    pub summary: String,
    pub body: String,
    pub actions: Vec<String>,
    pub urgency: u8,
    pub persist: bool,
    /// The app's own timeout in milliseconds; -1 is the server's default.
    pub timeout: i32,
}

/// The default a normal notification gets when the app does not say.
pub const DEFAULT_TIMEOUT_MS: u64 = 5_000;

impl New {
    /// When this should leave the screen, given the clock now. The
    /// standard's zero means "never", and critical ones and those asked
    /// to persist stay until dismissed.
    pub fn expires(&self, now_ms: u64) -> Option<u64> {
        if self.persist || self.urgency >= 2 || self.timeout == 0 {
            return None;
        }
        let ms = if self.timeout < 0 {
            DEFAULT_TIMEOUT_MS
        } else {
            self.timeout.max(1_000) as u64
        };
        Some(now_ms + ms)
    }
}

/// Persisted notification preferences, stored in
/// `~/.config/fellowship/notifications` (`$FELLOWSHIP_NOTIFICATIONS_CONFIG`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefs {
    pub dnd: bool,
    /// App names or desktop-entry ids whose notifications are muted.
    pub muted_apps: Vec<String>,
}

/// Canonical comparison key for an app name or desktop entry: trimmed,
/// case-folded, with any trailing `.desktop` removed.
pub fn normalize_app_key(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_lowercase();
    lower.strip_suffix(".desktop").unwrap_or(&lower).to_string()
}

impl Prefs {
    /// `~/.config/fellowship/notifications`, or `$FELLOWSHIP_NOTIFICATIONS_CONFIG`.
    pub fn config_path() -> Option<PathBuf> {
        if let Some(p) = std::env::var_os("FELLOWSHIP_NOTIFICATIONS_CONFIG")
            && !p.is_empty()
        {
            return Some(PathBuf::from(p));
        }
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|d| !d.as_os_str().is_empty())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("fellowship").join("notifications"))
    }

    pub fn parse(text: &str) -> Self {
        let mut prefs = Prefs::default();
        for raw in text.lines() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            match key.trim() {
                "dnd" => prefs.dnd = matches!(value.to_lowercase().as_str(), "true" | "1" | "yes" | "on"),
                "muted" => {
                    prefs.set_app_muted(value, true);
                }
                _ => {}
            }
        }
        prefs
    }

    pub fn format(&self) -> String {
        let mut lines = vec![format!("dnd = {}", if self.dnd { "true" } else { "false" })];
        for app in &self.muted_apps {
            let clean = app.replace(['\r', '\n'], " ");
            let clean = clean.trim();
            if !clean.is_empty() {
                lines.push(format!("muted = {clean}"));
            }
        }
        lines.join("\n") + "\n"
    }

    /// Whether a notification from `(app_name, desktop_entry)` is muted.
    pub fn is_app_muted(&self, app_name: &str, desktop_entry: &str) -> bool {
        let k_app = normalize_app_key(app_name);
        let k_de = normalize_app_key(desktop_entry);
        self.muted_apps.iter().any(|m| {
            let km = normalize_app_key(m);
            !km.is_empty() && ((!k_app.is_empty() && km == k_app) || (!k_de.is_empty() && km == k_de))
        })
    }

    /// Add or remove an app from `muted_apps`. Returns true if the list changed.
    pub fn set_app_muted(&mut self, app: &str, muted: bool) -> bool {
        let clean = app.replace(['\r', '\n'], " ");
        let clean = clean.trim();
        let key = normalize_app_key(clean);
        if key.is_empty() {
            return false;
        }
        if muted {
            if self.muted_apps.iter().any(|m| normalize_app_key(m) == key) {
                return false;
            }
            self.muted_apps.push(clean.to_string());
            self.muted_apps.sort_by_key(|a| a.to_lowercase());
            true
        } else {
            let before = self.muted_apps.len();
            self.muted_apps.retain(|m| normalize_app_key(m) != key);
            self.muted_apps.len() != before
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(urgency: u8, timeout: i32, persist: bool) -> New {
        New {
            app: "test".into(),
            desktop_entry: String::new(),
            replaces_id: 0,
            icon: String::new(),
            summary: "s".into(),
            body: "b".into(),
            actions: Vec::new(),
            urgency,
            persist,
            timeout,
        }
    }

    #[test]
    fn a_normal_notification_times_out_on_the_default() {
        let n = new(1, -1, false);
        assert_eq!(n.expires(1000), Some(1000 + DEFAULT_TIMEOUT_MS));
    }

    #[test]
    fn an_app_timeout_is_honoured_but_never_below_a_second() {
        assert_eq!(new(1, 3000, false).expires(0), Some(3000));
        assert_eq!(new(1, 100, false).expires(0), Some(1000));
    }

    #[test]
    fn critical_persistent_and_zero_timeout_stay_until_dismissed() {
        assert_eq!(new(2, 5000, false).expires(0), None);
        assert_eq!(new(0, 5000, true).expires(0), None);
        assert_eq!(new(0, 0, false).expires(0), None, "the standard's never");
    }

    #[test]
    fn prefs_round_trip_and_match_case_insensitively() {
        let mut prefs = Prefs { dnd: true, ..Default::default() };
        assert!(prefs.set_app_muted("Chromium", true));
        assert!(!prefs.set_app_muted("chromium.desktop", true), "deduped by normalized key");
        assert!(prefs.set_app_muted("notify-send", true));

        let text = prefs.format();
        let parsed = Prefs::parse(&text);
        assert_eq!(parsed, prefs);
        assert!(parsed.is_app_muted("chromium", ""));
        assert!(parsed.is_app_muted("Google Chrome", "chromium.desktop"));
        assert!(parsed.is_app_muted("notify-send", ""));
        assert!(!parsed.is_app_muted("Updates", ""));

        let mut unmuted = parsed;
        assert!(unmuted.set_app_muted("CHROMIUM", false));
        assert!(!unmuted.is_app_muted("Chromium", "chromium"));
    }
}
