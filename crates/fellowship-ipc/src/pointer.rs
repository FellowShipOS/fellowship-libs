//! Mice and touchpads (DESK-010): the settings Settings → Mouse and touchpad
//! changes, and what each connected device can do.
//!
//! The compositor owns the libinput devices, so it applies these and saves
//! them in `~/.config/fellowship/pointer`; Settings asks for them over the
//! control socket. The file is plain `key value` lines.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PointerSettings {
    /// Swap the primary and secondary buttons.
    pub left_handed: bool,
    /// libinput's speed, -1 (slowest) to 1 (fastest).
    pub mouse_speed: f64,
    /// Pointer acceleration off: the pointer moves as far as the hand does.
    pub mouse_flat: bool,
    pub mouse_natural: bool,
    pub touchpad_speed: f64,
    pub tap: bool,
    /// Tap, then put the finger back down and slide to drag.
    pub tap_drag: bool,
    /// Lifting the finger mid-drag doesn't drop what is being dragged.
    pub tap_drag_lock: bool,
    pub touchpad_natural: bool,
    /// Scroll along the touchpad's edge rather than with two fingers.
    pub edge_scroll: bool,
    /// Right-click with two fingers rather than in the bottom-right corner.
    pub clickfinger: bool,
    pub disable_while_typing: bool,
}

impl Default for PointerSettings {
    /// What the desktop has always done: tapping and natural scrolling on
    /// for touchpads, libinput's own defaults for the rest.
    fn default() -> Self {
        PointerSettings {
            left_handed: false,
            mouse_speed: 0.0,
            mouse_flat: false,
            mouse_natural: false,
            touchpad_speed: 0.0,
            tap: true,
            tap_drag: true,
            tap_drag_lock: false,
            touchpad_natural: true,
            edge_scroll: false,
            clickfinger: false,
            disable_while_typing: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PointerKind {
    Mouse,
    Touchpad,
    Touchscreen,
}

/// A connected pointing device and the settings its hardware supports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerDevice {
    pub name: String,
    pub kind: PointerKind,
    pub speed: bool,
    /// Both acceleration profiles (flat and adaptive) are on offer.
    pub flat: bool,
    pub natural: bool,
    pub left_handed: bool,
    pub tap: bool,
    pub edge_scroll: bool,
    pub two_finger_scroll: bool,
    pub clickfinger: bool,
    pub button_areas: bool,
    pub disable_while_typing: bool,
}

fn bool_word(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

pub fn format(s: &PointerSettings) -> String {
    format!(
        "# Mice and touchpads, as set in Settings → Mouse and touchpad.\n\
         # Delete this file to go back to the defaults.\n\
         left-handed {}\n\
         mouse-speed {:.2}\n\
         mouse-acceleration {}\n\
         mouse-natural-scroll {}\n\
         touchpad-speed {:.2}\n\
         tap {}\n\
         tap-drag {}\n\
         tap-drag-lock {}\n\
         touchpad-natural-scroll {}\n\
         scroll {}\n\
         right-click {}\n\
         disable-while-typing {}\n",
        bool_word(s.left_handed),
        s.mouse_speed,
        bool_word(!s.mouse_flat),
        bool_word(s.mouse_natural),
        s.touchpad_speed,
        bool_word(s.tap),
        bool_word(s.tap_drag),
        bool_word(s.tap_drag_lock),
        bool_word(s.touchpad_natural),
        if s.edge_scroll { "edge" } else { "two-finger" },
        if s.clickfinger { "two-finger" } else { "corner" },
        bool_word(s.disable_while_typing),
    )
}

/// The settings a file holds, starting from the defaults. Lines that can't
/// be read are reported and skipped; unknown keys (from a later version)
/// are ignored.
pub fn parse(text: &str) -> (PointerSettings, Vec<String>) {
    let mut s = PointerSettings::default();
    let mut problems = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(char::is_whitespace) else {
            problems.push(format!("line {}: expected `key value`", n + 1));
            continue;
        };
        let value = value.trim();
        let on = match value {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        };
        let speed = value.parse::<f64>().ok().filter(|v| (-1.0..=1.0).contains(v));
        let mut bad = false;
        let mut flag = |slot: &mut bool| match on {
            Some(b) => *slot = b,
            None => bad = true,
        };
        match key {
            "left-handed" => flag(&mut s.left_handed),
            "mouse-acceleration" => {
                let mut accel = !s.mouse_flat;
                flag(&mut accel);
                s.mouse_flat = !accel;
            }
            "mouse-natural-scroll" => flag(&mut s.mouse_natural),
            "tap" => flag(&mut s.tap),
            "tap-drag" => flag(&mut s.tap_drag),
            "tap-drag-lock" => flag(&mut s.tap_drag_lock),
            "touchpad-natural-scroll" => flag(&mut s.touchpad_natural),
            "disable-while-typing" => flag(&mut s.disable_while_typing),
            "mouse-speed" => match speed {
                Some(v) => s.mouse_speed = v,
                None => bad = true,
            },
            "touchpad-speed" => match speed {
                Some(v) => s.touchpad_speed = v,
                None => bad = true,
            },
            "scroll" => match value {
                "edge" => s.edge_scroll = true,
                "two-finger" => s.edge_scroll = false,
                _ => bad = true,
            },
            "right-click" => match value {
                "two-finger" => s.clickfinger = true,
                "corner" => s.clickfinger = false,
                _ => bad = true,
            },
            _ => {}
        }
        if bad {
            problems.push(format!("line {}: {key} can't be {value:?}", n + 1));
        }
    }
    (s, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_file_reads_back_the_same() {
        let s = PointerSettings {
            left_handed: true,
            mouse_speed: -0.4,
            mouse_flat: true,
            mouse_natural: true,
            touchpad_speed: 0.3,
            tap: false,
            tap_drag: false,
            tap_drag_lock: true,
            touchpad_natural: false,
            edge_scroll: true,
            clickfinger: true,
            disable_while_typing: false,
        };
        let (back, problems) = parse(&format(&s));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back, s);
    }

    #[test]
    fn no_file_means_the_defaults() {
        assert_eq!(parse("").0, PointerSettings::default());
    }

    #[test]
    fn a_bad_line_is_reported_and_the_rest_still_count() {
        let (s, problems) = parse("tap off\nmouse-speed 7\ntouchpad-speed -0.5\nscroll sideways\nfuture-key x\n");
        assert!(!s.tap);
        assert_eq!(s.mouse_speed, 0.0);
        assert_eq!(s.touchpad_speed, -0.5);
        assert!(!s.edge_scroll);
        assert_eq!(problems.len(), 2, "{problems:?}");
    }
}
