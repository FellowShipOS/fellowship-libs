//! Desktop keyboard shortcuts: the bindings the compositor intercepts, kept
//! in `~/.config/fellowship/shortcuts` (`$FELLOWSHIP_SHORTCUTS_FILE`), applied
//! live over the control socket from Settings → Keyboard shortcuts.
//!
//! Both `Ctrl+Alt+Delete` and `Ctrl+Shift+Esc` default to opening The Grey
//! directly (as `OpenTaskManager` and `OpenTaskManagerAlt`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutGroup {
    System,
    Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShortcutAction {
    // System & session
    LockScreen,
    OpenTaskManager,
    OpenTaskManagerAlt,
    ScreenshotScreen,
    ScreenshotWindow,
    CycleLayoutNext,
    CycleLayoutPrev,
    RestartShell,
    ClipboardHistory,
    // Windows
    CloseWindow,
    MinimizeWindow,
    ToggleMaximize,
    ToggleFullscreen,
    SnapLeft,
    SnapRight,
    MoveLeft,
    MoveRight,
    MoveUp,
    MoveDown,
    ResizeNarrower,
    ResizeWider,
    ResizeShorter,
    ResizeTaller,
    ScreenLeft,
    ScreenRight,
    DesktopLeft,
    DesktopRight,
    WindowToDesktopLeft,
    WindowToDesktopRight,
}

impl ShortcutAction {
    pub const ALL: [ShortcutAction; 29] = [
        ShortcutAction::LockScreen,
        ShortcutAction::OpenTaskManager,
        ShortcutAction::OpenTaskManagerAlt,
        ShortcutAction::ScreenshotScreen,
        ShortcutAction::ScreenshotWindow,
        ShortcutAction::CycleLayoutNext,
        ShortcutAction::CycleLayoutPrev,
        ShortcutAction::RestartShell,
        ShortcutAction::ClipboardHistory,
        ShortcutAction::CloseWindow,
        ShortcutAction::MinimizeWindow,
        ShortcutAction::ToggleMaximize,
        ShortcutAction::ToggleFullscreen,
        ShortcutAction::SnapLeft,
        ShortcutAction::SnapRight,
        ShortcutAction::MoveLeft,
        ShortcutAction::MoveRight,
        ShortcutAction::MoveUp,
        ShortcutAction::MoveDown,
        ShortcutAction::ResizeNarrower,
        ShortcutAction::ResizeWider,
        ShortcutAction::ResizeShorter,
        ShortcutAction::ResizeTaller,
        ShortcutAction::ScreenLeft,
        ShortcutAction::ScreenRight,
        ShortcutAction::DesktopLeft,
        ShortcutAction::DesktopRight,
        ShortcutAction::WindowToDesktopLeft,
        ShortcutAction::WindowToDesktopRight,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::LockScreen => "lock-screen",
            Self::OpenTaskManager => "open-task-manager",
            Self::OpenTaskManagerAlt => "open-task-manager-alt",
            Self::ScreenshotScreen => "screenshot-screen",
            Self::ScreenshotWindow => "screenshot-window",
            Self::CycleLayoutNext => "cycle-layout-next",
            Self::CycleLayoutPrev => "cycle-layout-prev",
            Self::RestartShell => "restart-shell",
            Self::ClipboardHistory => "clipboard-history",
            Self::CloseWindow => "close-window",
            Self::MinimizeWindow => "minimize-window",
            Self::ToggleMaximize => "toggle-maximize",
            Self::ToggleFullscreen => "toggle-fullscreen",
            Self::SnapLeft => "snap-left",
            Self::SnapRight => "snap-right",
            Self::MoveLeft => "move-left",
            Self::MoveRight => "move-right",
            Self::MoveUp => "move-up",
            Self::MoveDown => "move-down",
            Self::ResizeNarrower => "resize-narrower",
            Self::ResizeWider => "resize-wider",
            Self::ResizeShorter => "resize-shorter",
            Self::ResizeTaller => "resize-taller",
            Self::ScreenLeft => "screen-left",
            Self::ScreenRight => "screen-right",
            Self::DesktopLeft => "desktop-left",
            Self::DesktopRight => "desktop-right",
            Self::WindowToDesktopLeft => "window-to-desktop-left",
            Self::WindowToDesktopRight => "window-to-desktop-right",
        }
    }

    pub fn parse_key(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.key().eq_ignore_ascii_case(raw.trim()))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::LockScreen => "Lock screen",
            Self::OpenTaskManager => "Open The Grey (Task Manager)",
            Self::OpenTaskManagerAlt => "Open The Grey (alternate)",
            Self::ScreenshotScreen => "Screenshot of the screen",
            Self::ScreenshotWindow => "Screenshot of the focused window",
            Self::CycleLayoutNext => "Next keyboard layout",
            Self::CycleLayoutPrev => "Previous keyboard layout",
            Self::RestartShell => "Restart the desktop shell",
            Self::ClipboardHistory => "Clipboard history",
            Self::CloseWindow => "Close window",
            Self::MinimizeWindow => "Minimize window",
            Self::ToggleMaximize => "Maximize or restore window",
            Self::ToggleFullscreen => "Fullscreen or restore window",
            Self::SnapLeft => "Snap window to left half",
            Self::SnapRight => "Snap window to right half",
            Self::MoveLeft => "Move window left",
            Self::MoveRight => "Move window right",
            Self::MoveUp => "Move window up",
            Self::MoveDown => "Move window down",
            Self::ResizeNarrower => "Make window narrower",
            Self::ResizeWider => "Make window wider",
            Self::ResizeShorter => "Make window shorter",
            Self::ResizeTaller => "Make window taller",
            Self::ScreenLeft => "Move window to the screen on the left",
            Self::ScreenRight => "Move window to the screen on the right",
            Self::DesktopLeft => "Go to the desktop on the left",
            Self::DesktopRight => "Go to the desktop on the right",
            Self::WindowToDesktopLeft => "Take window to the desktop on the left",
            Self::WindowToDesktopRight => "Take window to the desktop on the right",
        }
    }

    pub fn group(self) -> ShortcutGroup {
        match self {
            Self::LockScreen
            | Self::OpenTaskManager
            | Self::OpenTaskManagerAlt
            | Self::ScreenshotScreen
            | Self::ScreenshotWindow
            | Self::CycleLayoutNext
            | Self::CycleLayoutPrev
            | Self::RestartShell
            | Self::ClipboardHistory => ShortcutGroup::System,
            _ => ShortcutGroup::Windows,
        }
    }

    pub fn default_combo(self) -> KeyCombo {
        let super_only = |k: &str| KeyCombo { ctrl: false, alt: false, shift: false, super_key: true, key: k.into() };
        let super_shift = |k: &str| KeyCombo { ctrl: false, alt: false, shift: true, super_key: true, key: k.into() };
        let super_ctrl = |k: &str| KeyCombo { ctrl: true, alt: false, shift: false, super_key: true, key: k.into() };
        match self {
            Self::LockScreen => super_only("l"),
            Self::OpenTaskManager => KeyCombo { ctrl: true, alt: true, shift: false, super_key: false, key: "Delete".into() },
            Self::OpenTaskManagerAlt => KeyCombo { ctrl: true, alt: false, shift: true, super_key: false, key: "Esc".into() },
            Self::ScreenshotScreen => KeyCombo { ctrl: false, alt: false, shift: false, super_key: false, key: "Print".into() },
            Self::ScreenshotWindow => KeyCombo { ctrl: false, alt: true, shift: false, super_key: false, key: "Print".into() },
            Self::CycleLayoutNext => super_only("Space"),
            Self::CycleLayoutPrev => super_shift("Space"),
            Self::RestartShell => super_shift("r"),
            Self::ClipboardHistory => super_only("v"),
            Self::CloseWindow => super_only("q"),
            Self::MinimizeWindow => super_only("h"),
            Self::ToggleMaximize => super_only("m"),
            Self::ToggleFullscreen => super_only("f"),
            Self::SnapLeft => super_ctrl("Left"),
            Self::SnapRight => super_ctrl("Right"),
            Self::MoveLeft => super_only("Left"),
            Self::MoveRight => super_only("Right"),
            Self::MoveUp => super_only("Up"),
            Self::MoveDown => super_only("Down"),
            Self::ResizeNarrower => super_shift("Left"),
            Self::ResizeWider => super_shift("Right"),
            Self::ResizeShorter => super_shift("Up"),
            Self::ResizeTaller => super_shift("Down"),
            Self::ScreenLeft => KeyCombo { ctrl: false, alt: true, shift: true, super_key: true, key: "Left".into() },
            Self::ScreenRight => KeyCombo { ctrl: false, alt: true, shift: true, super_key: true, key: "Right".into() },
            // Cinnamon's: Super+Ctrl and Super+Shift with the arrows are
            // already snapping and resizing.
            Self::DesktopLeft => KeyCombo { ctrl: true, alt: true, shift: false, super_key: false, key: "Left".into() },
            Self::DesktopRight => KeyCombo { ctrl: true, alt: true, shift: false, super_key: false, key: "Right".into() },
            Self::WindowToDesktopLeft => KeyCombo { ctrl: true, alt: true, shift: true, super_key: false, key: "Left".into() },
            Self::WindowToDesktopRight => KeyCombo { ctrl: true, alt: true, shift: true, super_key: false, key: "Right".into() },
        }
    }
}

/// One keyboard shortcut combination.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyCombo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    /// Canonical key name: lowercase ASCII letter/digit (e.g. `"q"`, `"1"`),
    /// or named key (`"Left"`, `"Space"`, `"Delete"`, `"Esc"`, `"Print"`, `"F1"`..`"F12"`, ...).
    pub key: String,
}

impl KeyCombo {
    /// Whether this combination is safe to bind as a global desktop shortcut
    /// without breaking ordinary typing (requires Ctrl, Alt, or Super, unless
    /// the key is Print or F1–F12).
    pub fn is_valid_global(&self) -> bool {
        if self.key.is_empty() {
            return false;
        }
        if self.ctrl || self.alt || self.super_key {
            return true;
        }
        // Standalone Print or F1..F12 (optionally with Shift) are safe; plain
        // typing keys or Shift+letter are not.
        self.key == "Print" || is_function_key(&self.key)
    }

    /// Format for humans and the config file: `Super+Ctrl+Left`, `Ctrl+Alt+Delete`, `Print`.
    pub fn display_string(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.super_key {
            parts.push("Super".into());
        }
        if self.ctrl {
            parts.push("Ctrl".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.shift {
            parts.push("Shift".into());
        }
        parts.push(display_key(&self.key));
        parts.join("+")
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut super_key = false;
        let mut key: Option<String> = None;

        for part in trimmed.split('+') {
            let token = part.trim();
            if token.is_empty() {
                return None;
            }
            match token.to_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" => alt = true,
                "shift" => shift = true,
                "super" | "mod" | "logo" | "meta" => super_key = true,
                _ => {
                    if key.is_some() {
                        return None;
                    }
                    key = normalize_key_name(token);
                    key.as_ref()?;
                }
            }
        }

        let combo = KeyCombo { ctrl, alt, shift, super_key, key: key? };
        combo.is_valid_global().then_some(combo)
    }
}

impl std::fmt::Display for KeyCombo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.display_string())
    }
}

fn is_function_key(key: &str) -> bool {
    key.strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=12).contains(&n))
}

fn display_key(key: &str) -> String {
    if key.len() == 1 {
        return key.to_ascii_uppercase();
    }
    match key {
        "Minus" => "-".into(),
        "Equal" => "=".into(),
        "BracketLeft" => "[".into(),
        "BracketRight" => "]".into(),
        "Semicolon" => ";".into(),
        "Apostrophe" => "'".into(),
        "Comma" => ",".into(),
        "Period" => ".".into(),
        "Slash" => "/".into(),
        "Backslash" => "\\".into(),
        "Grave" => "`".into(),
        other => other.to_string(),
    }
}

/// Normalize a key token into its canonical name.
pub fn normalize_key_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() == 1 {
        let ch = trimmed.chars().next()?;
        if ch.is_ascii_alphanumeric() {
            return Some(ch.to_ascii_lowercase().to_string());
        }
        return match ch {
            '-' => Some("Minus".into()),
            '=' => Some("Equal".into()),
            '[' => Some("BracketLeft".into()),
            ']' => Some("BracketRight".into()),
            ';' => Some("Semicolon".into()),
            '\'' => Some("Apostrophe".into()),
            ',' => Some("Comma".into()),
            '.' => Some("Period".into()),
            '/' => Some("Slash".into()),
            '\\' => Some("Backslash".into()),
            '`' => Some("Grave".into()),
            _ => None,
        };
    }
    let lower = trimmed.to_lowercase();
    if let Some(rest) = lower.strip_prefix('f')
        && let Ok(n) = rest.parse::<u8>()
        && (1..=12).contains(&n)
    {
        return Some(format!("F{n}"));
    }
    Some(match lower.as_str() {
        "left" | "arrowleft" => "Left".into(),
        "right" | "arrowright" => "Right".into(),
        "up" | "arrowup" => "Up".into(),
        "down" | "arrowdown" => "Down".into(),
        "space" | "spacebar" => "Space".into(),
        "tab" => "Tab".into(),
        "esc" | "escape" => "Esc".into(),
        "return" | "enter" => "Return".into(),
        "delete" | "del" => "Delete".into(),
        "backspace" => "Backspace".into(),
        "print" | "printscreen" | "sysreq" | "sys_req" => "Print".into(),
        "home" => "Home".into(),
        "end" => "End".into(),
        "pageup" | "page_up" => "PageUp".into(),
        "pagedown" | "page_down" => "PageDown".into(),
        "insert" | "ins" => "Insert".into(),
        "minus" => "Minus".into(),
        "equal" => "Equal".into(),
        "bracketleft" => "BracketLeft".into(),
        "bracketright" => "BracketRight".into(),
        "semicolon" => "Semicolon".into(),
        "apostrophe" => "Apostrophe".into(),
        "comma" => "Comma".into(),
        "period" => "Period".into(),
        "slash" => "Slash".into(),
        "backslash" => "Backslash".into(),
        "grave" => "Grave".into(),
        _ => return None,
    })
}

/// What conflicts with a proposed shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conflict {
    /// Already assigned to another configurable desktop shortcut.
    Action(ShortcutAction),
    /// Reserved by a built-in compositor binding (e.g. window switcher or VT switch).
    Reserved(&'static str),
}

/// Complete desktop shortcut table. Actions missing from the map fall back to
/// `default_combo()`; an explicit `None` disables that action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutsConfig {
    pub bindings: BTreeMap<ShortcutAction, Option<KeyCombo>>,
}

impl Default for ShortcutsConfig {
    fn default() -> Self {
        let mut bindings = BTreeMap::new();
        for action in ShortcutAction::ALL {
            bindings.insert(action, Some(action.default_combo()));
        }
        ShortcutsConfig { bindings }
    }
}

impl ShortcutsConfig {
    pub fn get(&self, action: ShortcutAction) -> Option<&KeyCombo> {
        match self.bindings.get(&action) {
            Some(entry) => entry.as_ref(),
            None => None,
        }
    }

    pub fn set(&mut self, action: ShortcutAction, combo: Option<KeyCombo>) {
        self.bindings.insert(action, combo);
    }

    pub fn is_default(&self, action: ShortcutAction) -> bool {
        self.get(action) == Some(&action.default_combo())
    }

    pub fn any_customized(&self) -> bool {
        ShortcutAction::ALL.into_iter().any(|a| !self.is_default(a))
    }

    /// Check whether `combo` conflicts with a reserved system shortcut or
    /// another configurable action (ignoring `for_action` itself).
    pub fn conflict_for(&self, for_action: ShortcutAction, combo: &KeyCombo) -> Option<Conflict> {
        if let Some(reason) = reserved_reason(combo) {
            return Some(Conflict::Reserved(reason));
        }
        for action in ShortcutAction::ALL {
            if action == for_action {
                continue;
            }
            if self.get(action) == Some(combo) {
                return Some(Conflict::Action(action));
            }
        }
        None
    }

    /// Validate that no two actions share the same binding and none use a
    /// reserved or invalid binding.
    pub fn validate(&self) -> Result<(), String> {
        for action in ShortcutAction::ALL {
            let Some(combo) = self.get(action) else { continue };
            if !combo.is_valid_global() {
                return Err(format!(
                    "{} ({}) needs Ctrl, Alt, or Super (or Print / F1\u{2013}F12).",
                    action.label(),
                    combo
                ));
            }
            if let Some(conflict) = self.conflict_for(action, combo) {
                return Err(match conflict {
                    Conflict::Action(other) => {
                        format!("{combo} is used by both {} and {}.", action.label(), other.label())
                    }
                    Conflict::Reserved(reason) => {
                        format!("{combo} is reserved for {reason}.")
                    }
                });
            }
        }
        Ok(())
    }
}

/// Built-in bindings that cannot be reassigned (switcher hold-and-release and
/// kernel VT switching).
pub fn reserved_reason(combo: &KeyCombo) -> Option<&'static str> {
    if combo.key == "Tab" && !combo.ctrl && (combo.alt ^ combo.super_key) {
        return Some("the window switcher");
    }
    if combo.ctrl && combo.alt && !combo.super_key && !combo.shift && is_function_key(&combo.key) {
        return Some("switching virtual consoles");
    }
    None
}

pub fn parse(text: &str) -> (ShortcutsConfig, Vec<String>) {
    let mut problems = Vec::new();
    // Pass 1: parse valid non-reserved entries, keeping the last entry per
    // action while remembering its line number so swaps and replacements
    // (e.g. moving Super+M from toggle-maximize to close-window) don't collide
    // with untouched defaults from later lines.
    let mut parsed: BTreeMap<ShortcutAction, (usize, Option<KeyCombo>)> = BTreeMap::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            problems.push(format!("line {}: no '='", n + 1));
            continue;
        };
        let Some(action) = ShortcutAction::parse_key(key) else {
            problems.push(format!("line {}: unknown shortcut '{}'", n + 1, key.trim()));
            continue;
        };
        let value = value.trim();
        if matches!(value.to_lowercase().as_str(), "none" | "disabled" | "off") {
            parsed.insert(action, (n + 1, None));
            continue;
        }
        match KeyCombo::parse(value) {
            Some(combo) => {
                if let Some(reason) = reserved_reason(&combo) {
                    problems.push(format!(
                        "line {}: {} (reserved for {reason}), keeping default",
                        n + 1,
                        combo
                    ));
                } else {
                    parsed.insert(action, (n + 1, Some(combo)));
                }
            }
            None => problems.push(format!("line {}: invalid shortcut '{value}'", n + 1)),
        }
    }

    // Pass 2: seed untouched actions with their defaults, leave parsed actions
    // unassigned until applied in file order so swaps resolve cleanly.
    let mut cfg = ShortcutsConfig { bindings: BTreeMap::new() };
    for action in ShortcutAction::ALL {
        let initial = if parsed.contains_key(&action) { None } else { Some(action.default_combo()) };
        cfg.set(action, initial);
    }

    let mut ordered: Vec<(usize, ShortcutAction, Option<KeyCombo>)> =
        parsed.into_iter().map(|(action, (line_no, combo))| (line_no, action, combo)).collect();
    ordered.sort_by_key(|(line_no, _, _)| *line_no);

    for (line_no, action, opt_combo) in ordered {
        let Some(combo) = opt_combo else {
            cfg.set(action, None);
            continue;
        };
        if let Some(conflict) = cfg.conflict_for(action, &combo) {
            let why = match conflict {
                Conflict::Action(other) => format!("already used by {}", other.key()),
                Conflict::Reserved(reason) => format!("reserved for {reason}"),
            };
            problems.push(format!("line {line_no}: {combo} ({why}), keeping default"));
            let fallback = action.default_combo();
            if cfg.conflict_for(action, &fallback).is_none() {
                cfg.set(action, Some(fallback));
            }
        } else {
            cfg.set(action, Some(combo));
        }
    }
    (cfg, problems)
}

pub fn format(cfg: &ShortcutsConfig) -> String {
    let mut lines = Vec::new();
    for action in ShortcutAction::ALL {
        let value = match cfg.get(action) {
            Some(combo) => combo.display_string(),
            None => "none".to_string(),
        };
        lines.push(format!("{} = {value}", action.key()));
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_include_both_the_grey_shortcuts() {
        let cfg = ShortcutsConfig::default();
        assert!(cfg.validate().is_ok());
        assert!(!cfg.any_customized());
        assert_eq!(cfg.get(ShortcutAction::OpenTaskManager).unwrap().display_string(), "Ctrl+Alt+Delete");
        assert_eq!(cfg.get(ShortcutAction::OpenTaskManagerAlt).unwrap().display_string(), "Ctrl+Shift+Esc");
        assert_eq!(cfg.get(ShortcutAction::LockScreen).unwrap().display_string(), "Super+L");
        assert_eq!(cfg.get(ShortcutAction::SnapLeft).unwrap().display_string(), "Super+Ctrl+Left");
    }

    #[test]
    fn shortcuts_round_trip_through_config_format() {
        let mut cfg = ShortcutsConfig::default();
        cfg.set(ShortcutAction::CloseWindow, KeyCombo::parse("Ctrl+Shift+Q"));
        cfg.set(ShortcutAction::RestartShell, None);
        assert!(cfg.any_customized());
        let text = format(&cfg);
        let (back, problems) = parse(&text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back, cfg);
    }

    #[test]
    fn conflicts_with_other_actions_and_reserved_keys_are_detected() {
        let cfg = ShortcutsConfig::default();
        let maximize = KeyCombo::parse("Super+M").unwrap();
        assert_eq!(cfg.conflict_for(ShortcutAction::CloseWindow, &maximize), Some(Conflict::Action(ShortcutAction::ToggleMaximize)));
        assert_eq!(cfg.conflict_for(ShortcutAction::ToggleMaximize, &maximize), None);

        let alt_tab = KeyCombo::parse("Alt+Tab").unwrap();
        assert_eq!(cfg.conflict_for(ShortcutAction::CloseWindow, &alt_tab), Some(Conflict::Reserved("the window switcher")));

        let vt1 = KeyCombo::parse("Ctrl+Alt+F1").unwrap();
        assert_eq!(cfg.conflict_for(ShortcutAction::CloseWindow, &vt1), Some(Conflict::Reserved("switching virtual consoles")));

        // Plain typing keys are rejected.
        assert!(KeyCombo::parse("a").is_none());
        assert!(KeyCombo::parse("Shift+A").is_none());
        // Print and F-keys are allowed standalone.
        assert!(KeyCombo::parse("Print").is_some());
        assert!(KeyCombo::parse("F12").is_some());
    }

    #[test]
    fn swapped_and_replaced_shortcuts_round_trip_without_false_conflicts() {
        // Replacement where the new owner appears earlier in ShortcutAction::ALL.
        let mut replaced = ShortcutsConfig::default();
        replaced.set(ShortcutAction::CloseWindow, KeyCombo::parse("Super+M"));
        replaced.set(ShortcutAction::ToggleMaximize, None);
        assert!(replaced.validate().is_ok());
        let (back, problems) = parse(&format(&replaced));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back, replaced);

        // Swap the two The Grey shortcuts.
        let mut swapped = ShortcutsConfig::default();
        swapped.set(ShortcutAction::OpenTaskManager, KeyCombo::parse("Ctrl+Shift+Esc"));
        swapped.set(ShortcutAction::OpenTaskManagerAlt, KeyCombo::parse("Ctrl+Alt+Delete"));
        assert!(swapped.validate().is_ok());
        let (back, problems) = parse(&format(&swapped));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back, swapped);

        // Genuine conflict in a hand-edited file still produces a valid config.
        let (cfg, problems) = parse("close-window = Super+M\n");
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(cfg.validate().is_ok());
        assert_eq!(cfg.get(ShortcutAction::CloseWindow).unwrap().display_string(), "Super+Q");
        assert_eq!(cfg.get(ShortcutAction::ToggleMaximize).unwrap().display_string(), "Super+M");
    }
}
