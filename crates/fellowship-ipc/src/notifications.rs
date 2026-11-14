//! The shape of a notification, shared by the daemon that keeps them and
//! the shell that draws them.
//!
//! The daemon owns `org.freedesktop.Notifications` (the standard interface
//! apps already speak) and a small Fellowship interface for what the
//! standard never defined: the history, the unread count, and do-not-disturb.
//! The history travels over that interface as JSON lines of `Record`, which
//! keeps the shell free of a zbus dependency of its own.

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
pub const DEFAULT_TIMEOUT_MS: u64 = 10_000;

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

#[cfg(test)]
mod tests {
    use super::*;

    fn new(urgency: u8, timeout: i32, persist: bool) -> New {
        New {
            app: "test".into(),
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
}
