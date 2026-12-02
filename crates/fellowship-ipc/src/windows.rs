//! Window behaviour settings: edge snapping when dragging a window to a
//! screen edge, what double-clicking a title bar does, and how many virtual
//! desktops there are.
//!
//! Kept in `~/.config/fellowship/windows` (`$FELLOWSHIP_WINDOWS_FILE`), read
//! by the compositor at startup and updated live over the control socket from
//! Settings → Windows.

use serde::{Deserialize, Serialize};

/// What double-clicking (or double-tapping) a window's title bar does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TitlebarDoubleClick {
    /// Maximize or restore the window (the default).
    #[default]
    Maximize,
    /// Minimize the window to the dock.
    Minimize,
    /// Toggle whether the window stays above other windows.
    AlwaysOnTop,
    /// Do nothing on double-click.
    None,
}

impl TitlebarDoubleClick {
    pub const ALL: [TitlebarDoubleClick; 4] = [
        TitlebarDoubleClick::Maximize,
        TitlebarDoubleClick::Minimize,
        TitlebarDoubleClick::AlwaysOnTop,
        TitlebarDoubleClick::None,
    ];

    pub fn words(self) -> &'static str {
        match self {
            TitlebarDoubleClick::Maximize => "Maximize or restore",
            TitlebarDoubleClick::Minimize => "Minimize",
            TitlebarDoubleClick::AlwaysOnTop => "Toggle always on top",
            TitlebarDoubleClick::None => "Do nothing",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            TitlebarDoubleClick::Maximize => "maximize",
            TitlebarDoubleClick::Minimize => "minimize",
            TitlebarDoubleClick::AlwaysOnTop => "always-on-top",
            TitlebarDoubleClick::None => "none",
        }
    }

    pub fn parse_key(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "maximize" | "toggle-maximize" => Some(TitlebarDoubleClick::Maximize),
            "minimize" => Some(TitlebarDoubleClick::Minimize),
            "always-on-top" | "always_on_top" => Some(TitlebarDoubleClick::AlwaysOnTop),
            "none" | "nothing" => Some(TitlebarDoubleClick::None),
            _ => None,
        }
    }
}

impl std::fmt::Display for TitlebarDoubleClick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.words())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowSettings {
    /// Snap a dragged window to the left or right half, or maximize at the top
    /// edge of the screen.
    #[serde(default = "default_edge_snapping")]
    pub edge_snapping: bool,
    /// Action taken when double-clicking a Fellowship-drawn title bar.
    #[serde(default)]
    pub titlebar_double_click: TitlebarDoubleClick,
    /// How many virtual desktops, 1 (the default: none to switch between) to
    /// `MOST_DESKTOPS`.
    #[serde(default = "default_desktops")]
    pub desktops: u8,
}

/// The most virtual desktops Settings offers.
pub const MOST_DESKTOPS: u8 = 4;

fn default_desktops() -> u8 {
    1
}

impl WindowSettings {
    /// The number of desktops, within 1 and `MOST_DESKTOPS` whatever the
    /// file said.
    pub fn desktop_count(&self) -> usize {
        self.desktops.clamp(1, MOST_DESKTOPS) as usize
    }
}

fn default_edge_snapping() -> bool {
    true
}

impl Default for WindowSettings {
    fn default() -> Self {
        WindowSettings {
            edge_snapping: default_edge_snapping(),
            titlebar_double_click: TitlebarDoubleClick::Maximize,
            desktops: default_desktops(),
        }
    }
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

pub fn parse(text: &str) -> (WindowSettings, Vec<String>) {
    let mut s = WindowSettings::default();
    let mut problems = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            problems.push(format!("line {}: no '='", n + 1));
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "edge-snapping" | "edge_snapping" => match parse_bool(value) {
                Some(v) => s.edge_snapping = v,
                None => problems.push(format!("line {}: unknown edge-snapping '{value}'", n + 1)),
            },
            "titlebar-double-click" | "titlebar_double_click" => {
                match TitlebarDoubleClick::parse_key(value) {
                    Some(action) => s.titlebar_double_click = action,
                    None => problems.push(format!("line {}: unknown titlebar-double-click '{value}'", n + 1)),
                }
            }
            "desktops" => match value.parse::<u8>() {
                Ok(v) if (1..=MOST_DESKTOPS).contains(&v) => s.desktops = v,
                _ => problems.push(format!("line {}: desktops must be 1 to {MOST_DESKTOPS}, not '{value}'", n + 1)),
            },
            other => problems.push(format!("line {}: unknown setting '{other}'", n + 1)),
        }
    }
    (s, problems)
}

pub fn format(s: &WindowSettings) -> String {
    format!(
        "edge-snapping = {}\ntitlebar-double-click = {}\ndesktops = {}\n",
        if s.edge_snapping { "true" } else { "false" },
        s.titlebar_double_click.key(),
        s.desktop_count(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_keep_current_behaviour() {
        let d = WindowSettings::default();
        assert!(d.edge_snapping);
        assert_eq!(d.titlebar_double_click, TitlebarDoubleClick::Maximize);
    }

    #[test]
    fn settings_round_trip_through_config_format() {
        for action in TitlebarDoubleClick::ALL {
            for snap in [true, false] {
                for desktops in 1..=MOST_DESKTOPS {
                    let s = WindowSettings { edge_snapping: snap, titlebar_double_click: action, desktops };
                    let (back, problems) = parse(&format(&s));
                    assert!(problems.is_empty(), "{problems:?}");
                    assert_eq!(back, s);
                }
            }
        }
    }

    #[test]
    fn bad_lines_report_problems_and_keep_valid_settings() {
        let text = "\
# window prefs
edge-snapping = false
titlebar-double-click = bogus
not-a-line
";
        let (s, problems) = parse(text);
        assert!(!s.edge_snapping);
        assert_eq!(s.titlebar_double_click, TitlebarDoubleClick::Maximize);
        assert_eq!(problems.len(), 2);
    }

    #[test]
    fn desktops_default_to_one_and_stay_in_range() {
        assert_eq!(WindowSettings::default().desktop_count(), 1);
        let (s, problems) = parse("desktops = 3\n");
        assert!(problems.is_empty());
        assert_eq!(s.desktop_count(), 3);
        let (s, problems) = parse("desktops = 9\n");
        assert_eq!(problems.len(), 1);
        assert_eq!(s.desktop_count(), 1);
        let odd = WindowSettings { desktops: 0, ..WindowSettings::default() };
        assert_eq!(odd.desktop_count(), 1);
    }
}
