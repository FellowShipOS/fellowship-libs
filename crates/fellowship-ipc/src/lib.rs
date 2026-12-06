//! Messages between the compositor and its tools.
//!
//! The compositor listens on a Unix socket and takes one JSON request per
//! line, answering with one JSON response line. `fellowship-msg` is the
//! command-line client. Input requests go through the same code path as real
//! keyboard and mouse events, which is what lets us test window handling
//! without a person at the keyboard.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub mod clipboard;
pub mod idle;
pub mod notifications;
pub mod pointer;
pub mod update_schedule;
pub mod screenshots;
pub mod shortcuts;
pub mod volume;
pub mod windows;

/// The environment variable the compositor sets for its children.
/// The live ISO ("Try FellowshipOS"): booted by live-boot, which puts
/// `boot=live` on the kernel command line. Only root and the bootloader set
/// that, and an installed system never has it, so the live session's "no
/// locking" can't carry over into an install. Never decided by user name or
/// an empty password.
pub fn live_session() -> bool {
    std::fs::read_to_string("/proc/cmdline").is_ok_and(|line| cmdline_is_live(&line))
}

fn cmdline_is_live(line: &str) -> bool {
    line.split_whitespace().any(|word| word == "boot=live")
}

#[cfg(test)]
mod live_tests {
    #[test]
    fn only_the_live_boot_word_counts() {
        assert!(super::cmdline_is_live("BOOT_IMAGE=/live/vmlinuz boot=live components quiet"));
        assert!(!super::cmdline_is_live("BOOT_IMAGE=/vmlinuz root=UUID=x ro quiet"));
        assert!(!super::cmdline_is_live("root=/dev/sda1 noboot=live"));
        assert!(!super::cmdline_is_live("fellowship.boot=livex"));
    }
}

pub const SOCKET_ENV: &str = "FELLOWSHIP_SOCKET";

/// The socket path for a compositor serving `wayland_display`.
pub fn socket_path(wayland_display: &str) -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join(format!("fellowship-{wayland_display}.sock"))
}

/// The socket the *shell* listens on, for requests from the compositor (open
/// the launcher, show a title-bar menu). The reverse of `socket_path`: the
/// compositor connects, the shell accepts.
pub fn shell_socket_path(wayland_display: &str) -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join(format!("fellowship-shell-{wayland_display}.sock"))
}

/// A request from the compositor to the shell, over `shell_socket_path`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "kebab-case")]
pub enum ShellRequest {
    /// Open (or close) the launcher — a lone Super tap.
    OpenLauncher,
    /// Show the title-bar menu of a window at a point in desktop coordinates.
    TitlebarMenu {
        id: u64,
        x: i32,
        y: i32,
        title: String,
        maximized: bool,
        minimized: bool,
        always_on_top: bool,
    },
    /// The volume keys changed the sound level; show it on screen. The
    /// numbers are what PipeWire reports after the change, not what the
    /// key asked for.
    VolumeOsd { percent: u32, muted: bool },
    /// A brightness key was pressed. The shell changes the backlight (through
    /// logind, which it already talks to) and shows the level (DESK-020).
    BrightnessKey { up: bool },
    /// The theme or the mode changed: read the colours again and fade the
    /// new wallpaper in, without restarting.
    ThemeChanged,
    /// The virtual desktops changed: how many, or which is showing.
    Desktops { count: usize, current: usize },
    /// What is being shared now; none when sharing stops.
    Sharing { casts: Vec<CastInfo> },
    /// A screenshot was saved: say so, with a button that opens it.
    ScreenshotSaved { path: String },
    /// Whether any visible window currently overlaps the dock's footprint at
    /// the bottom of the screen, for the dock's dodge-windows mode.
    DockOverlap { overlapped: bool },
    /// The screens now: sent when the shell connects and whenever one is
    /// plugged in, taken away, moved, or made the primary one. The shell
    /// puts a top bar on each and the dock on the primary one.
    Screens { screens: Vec<ScreenInfo> },
    /// Open (or close) the clipboard history: Super+V, or whatever
    /// `ShortcutAction::ClipboardHistory` is bound to.
    OpenClipboard,
    /// The clipboard history changed (a copy, a pin, a removal): an open
    /// history popup asks for the list again.
    ClipboardChanged,
}

/// One screen, as the shell needs it: its connector name, where it sits in
/// the desktop (logical pixels) and whether it is the primary one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenInfo {
    pub name: String,
    pub primary: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// A window is fullscreen on it: its bars step aside.
    #[serde(default)]
    pub fullscreen: bool,
    /// The pointer is on it (as of when this was sent).
    #[serde(default)]
    pub pointer: bool,
}

/// A window action the shell asks the compositor to perform, from a title-bar
/// menu. Sent over the control socket as `Request::WindowAction`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    ToggleAlwaysOnTop,
    Close,
}

/// Parse a compositor→shell request from a line of JSON, so the shell does not
/// need to depend on serde_json itself.
pub fn parse_shell_request(line: &str) -> Option<ShellRequest> {
    serde_json::from_str(line).ok()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "kebab-case")]
pub enum Request {
    /// List every window, mapped or minimized.
    Windows,
    /// List shell surfaces (wallpaper, panel, launcher).
    Layers,
    /// Move the pointer to a position in desktop coordinates.
    PointerMove { x: f64, y: f64 },
    /// Press or release a mouse button (Linux evdev code, e.g. 0x110 = left).
    Button { button: u32, pressed: bool },
    /// Touch down at a position in desktop coordinates.
    TouchDown { slot: u32, x: f64, y: f64 },
    /// Touch motion to a position in desktop coordinates.
    TouchMotion { slot: u32, x: f64, y: f64 },
    /// Touch release for a slot.
    TouchUp { slot: u32 },
    /// Press or release a key (Linux evdev code, e.g. 35 = H).
    Key { code: u32, pressed: bool },
    /// The cursor the focused client last asked the compositor to show.
    Cursor,
    /// Frames asked for, and frames presented, since the session started.
    Frames,
    /// Save the next frame as a PNG; only the window in front when `window`.
    Screenshot {
        path: String,
        #[serde(default)]
        window: bool,
    },
    /// Change the keyboard layouts (the first is the default) and key
    /// repeat, at once, and keep them.
    SetKeyboard { layouts: Vec<String>, repeat_delay: i32, repeat_rate: i32 },
    /// Put a PNG on the clipboard, held by the compositor so it can still
    /// be pasted after the program that copied it has gone.
    CopyImage { path: String },
    /// What happens when the computer is left alone, and whether it is on
    /// battery now.
    Idle,
    /// Change it, apply it at once, and keep it for the next session.
    SetIdle { settings: idle::IdleSettings },
    /// Take a screenshot as Print Screen does (Alt+Print when `window`):
    /// into the Screenshots folder, with a notification once it is saved.
    TakeScreenshot { window: bool },
    /// The keyboard layouts on offer, and the one in use.
    Keyboard,
    /// Start a program inside the session.
    Spawn { command: String },
    /// Stop the shell and start it again.
    RestartShell,
    /// Read the chosen theme again and apply it: the window frames, the files
    /// apps read their look from, and the shell (restarted, windows kept).
    ReloadTheme,
    /// Share a screen or a window; answered with the PipeWire node once the
    /// stream has started. The portal asks, after the person has chosen.
    /// `control` is `true` only for an approved `RemoteDesktop` control session.
    StartCast {
        target: CastTarget,
        app: String,
        cursor: bool,
        #[serde(default)]
        control: bool,
    },
    /// Inject remote keyboard or pointer input for an active control cast.
    /// Strictly portal-authorized and refused whenever the session is locked.
    RemoteInput { cast_id: u64, event: RemoteInputEvent },
    StopCast { id: u64 },
    /// Stop sharing everything.
    StopCasts,
    /// What is being shared.
    Casts,
    /// Show an app's windows as cards over its dock icon: every window with
    /// one of `app_ids`, or, for windows without an app id, this `title`.
    /// `offset_x` is how far the pointer is right of the icon's centre. The
    /// compositor puts the cards away itself when the pointer leaves them
    /// and the icon.
    DockCards {
        app_ids: Vec<String>,
        #[serde(default)]
        title: Option<String>,
        offset_x: i32,
    },
    /// Put the dock's window cards away now.
    HideDockCards,
    /// How many virtual desktops there are, and which is showing.
    Desktops,
    /// Go to a virtual desktop (counting from 0).
    SwitchDesktop { desktop: usize },
    /// Bring forward the most recently used window among every window with
    /// one of `app_ids` (or, without an app id, this `title`), going to its
    /// desktop first. The dock's click on an app whose windows are all on
    /// other desktops.
    ActivateApp {
        app_ids: Vec<String>,
        #[serde(default)]
        title: Option<String>,
    },
    /// Whether window cards are showing, and for which windows.
    DockCardsShown,
    /// Save a small PNG of what would be shared.
    Preview { target: CastTarget, path: String },
    /// Whether the shell is running, and its process id.
    ShellStatus,
    /// End the session: every app is closed with it.
    LogOut,
    /// Lock the session now (the lock screen, and the lock tests). Lock-only:
    /// nothing on this socket unlocks — only the locker's password check does.
    Lock,
    /// Lock with the lock screen, as Super+L and the power menu's Lock row do.
    /// Refused on the live ISO and where the lock's PAM service is missing.
    LockScreen,
    /// Perform a window action (from a title-bar menu).
    WindowAction { id: u64, action: WindowAction },
    /// The screens: what each can do and what it is doing.
    Outputs,
    /// The screens, as the shell is told about them (`ShellRequest::Screens`);
    /// a shell started mid-session asks for them.
    Screens,
    /// Try an arrangement: where each screen sits, which is primary, which
    /// are on and how each is turned. Reverts like `ConfigureOutput` unless
    /// confirmed.
    ConfigureLayout { screens: Vec<LayoutEntry> },
    /// Show each screen's name in large type on that screen for a moment.
    IdentifyScreens,
    /// Test only (`--test-ipc`, nested backend): take a screen away as if its
    /// cable had been pulled, or bring it back.
    TestUnplug { name: String },
    TestPlug { name: String },
    /// Try a mode and scale on a screen. It reverts on its own unless
    /// `ConfirmOutput` comes within `REVERT_SECONDS`.
    ConfigureOutput { name: String, mode: ModeInfo, scale: f64 },
    /// Keep the configuration being tried, and save it for the next session.
    ConfirmOutput,
    /// Go back to the configuration before the one being tried, now.
    RevertOutput,
    /// The mouse and touchpad settings, and the pointing devices connected.
    Pointer,
    /// Apply mouse and touchpad settings to every device now, and save them.
    SetPointer { settings: pointer::PointerSettings },
    /// The window behaviour settings (edge snapping, title-bar double-click).
    WindowsConfig,
    /// Apply window behaviour settings now, and save them.
    SetWindowsConfig { settings: windows::WindowSettings },
    /// The desktop keyboard shortcuts.
    Shortcuts,
    /// Apply new desktop keyboard shortcuts live, and save them.
    SetShortcuts { config: shortcuts::ShortcutsConfig },
    /// Temporarily pass shortcut keys directly to the focused window while
    /// Settings is capturing a new key combination. Cleared automatically on
    /// focus change, close or lock.
    SetShortcutCapture { active: bool },
    /// What the live-update watcher has applied: the version stamp it last
    /// saw, and whether the running compositor's own binary was replaced
    /// (so window handling waits for the next log-in). Settings reads this
    /// after an install to say only what still needs a restart.
    UpdateStatus,
    /// The clipboard history, pinned items first, then newest first.
    ClipboardHistory,
    /// Put an entry back on the clipboard. With `paste`, also paste it into
    /// the window that had the keyboard before the history popup opened
    /// (Ctrl+V, or Ctrl+Shift+V in a terminal).
    ClipboardPaste { id: u64, #[serde(default)] paste: bool },
    ClipboardPin { id: u64, pinned: bool },
    ClipboardRemove { id: u64 },
    /// Remove everything but the pinned items.
    ClipboardClear,
    ClipboardSettings,
    /// Apply clipboard settings now, and keep them.
    SetClipboardSettings { settings: clipboard::ClipboardSettings },
}

/// What can be shared.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum CastTarget {
    Screen { name: String },
    Window { id: u64 },
}

/// One of the dock's window cards, and where it and its close button are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DockCardInfo {
    pub id: u64,
    pub card: (i32, i32, i32, i32),
    pub close: (i32, i32, i32, i32),
}

/// Remote input forwarded by `fellowship-portal` for an active `RemoteDesktop`
/// control cast.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum RemoteInputEvent {
    /// Absolute pointer position in stream-local logical coordinates (`0..width`, `0..height`).
    PointerMotion { x: f64, y: f64 },
    /// Mouse button press/release using Linux evdev button codes (`272` = left, etc.).
    PointerButton { button: u32, pressed: bool },
    /// Discrete wheel scroll (`axis`: `0` = vertical, `1` = horizontal).
    PointerScroll { axis: u32, steps: i32 },
    /// Keyboard press/release using Linux evdev keycodes (no +8 XKB offset).
    Key { code: u32, pressed: bool },
    /// Release all currently held remote buttons and keys for this cast.
    ReleaseAll,
}

/// One share.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CastInfo {
    pub id: u64,
    /// The app it was given to.
    pub app: String,
    pub target: CastTarget,
    /// Whether this share also grants remote keyboard and pointer control.
    #[serde(default)]
    pub control: bool,
}

/// How long a display change waits to be confirmed before it is undone.
pub const REVERT_SECONDS: u32 = 15;

/// A display mode. The refresh rate is in millihertz (59950 = 59.95 Hz), so
/// modes that round to the same whole number stay apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModeInfo {
    pub width: i32,
    pub height: i32,
    pub refresh_mhz: i32,
}

impl std::fmt::Display for ModeInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}@{}.{:03}", self.width, self.height, self.refresh_mhz / 1000, self.refresh_mhz % 1000)
    }
}

impl std::str::FromStr for ModeInfo {
    type Err = String;
    /// `1920x1080@60` or `1920x1080@59.950`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let bad = || format!("not a mode: {text:?} (expected e.g. 1920x1080@60)");
        let (size, rate) = text.split_once('@').ok_or_else(bad)?;
        let (w, h) = size.split_once('x').ok_or_else(bad)?;
        let rate: f64 = rate.parse().map_err(|_| bad())?;
        let mode = ModeInfo {
            width: w.parse().map_err(|_| bad())?,
            height: h.parse().map_err(|_| bad())?,
            refresh_mhz: (rate * 1000.0).round() as i32,
        };
        if mode.width <= 0 || mode.height <= 0 || mode.refresh_mhz <= 0 {
            return Err(bad());
        }
        Ok(mode)
    }
}

/// One screen, as `Request::Outputs` reports it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputInfo {
    /// The connector name, e.g. `eDP-1` or `HDMI-A-1`.
    pub name: String,
    /// Built into the machine (a laptop panel), not plugged in.
    pub internal: bool,
    /// Physical size in millimetres, when the screen reports one.
    pub width_mm: i32,
    pub height_mm: i32,
    pub current: ModeInfo,
    /// The mode the screen asks for, its native one.
    pub preferred: Option<ModeInfo>,
    /// Every mode it offers, largest and fastest first.
    pub modes: Vec<ModeInfo>,
    pub scale: f64,
    /// The scales this compositor can draw at.
    pub scales: Vec<f64>,
    /// Seconds left before a change being tried is undone; none when nothing
    /// is waiting to be confirmed.
    pub revert_in: Option<u32>,
    /// Where it sits in the desktop, in logical pixels.
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    /// The dock and notifications go on this one.
    #[serde(default)]
    pub primary: bool,
    /// Switched on. A screen switched off in Settings is still listed.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// How it is turned.
    #[serde(default)]
    pub transform: Rotation,
    /// What its arrangement is remembered by (make, model and serial).
    #[serde(default)]
    pub id: String,
    /// "Make Model", for people.
    #[serde(default)]
    pub label: String,
    /// When set, this output mirrors (replicas) the named output instead of
    /// extending the desktop beside it.
    #[serde(default)]
    pub mirror_of: Option<String>,
}

fn yes() -> bool {
    true
}

/// How a screen is turned, clockwise.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rotation {
    #[default]
    Normal,
    /// Turned a quarter clockwise: the top of the picture is on the right.
    Right,
    UpsideDown,
    /// Turned a quarter anticlockwise: the top is on the left.
    Left,
}

impl Rotation {
    pub const ALL: [Rotation; 4] = [Rotation::Normal, Rotation::Left, Rotation::UpsideDown, Rotation::Right];

    pub fn word(self) -> &'static str {
        match self {
            Rotation::Normal => "normal",
            Rotation::Right => "right",
            Rotation::UpsideDown => "upside-down",
            Rotation::Left => "left",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.word() == word)
    }

    /// Whether width and height swap.
    pub fn sideways(self) -> bool {
        matches!(self, Rotation::Left | Rotation::Right)
    }
}

/// One screen's place in an arrangement being tried.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutEntry {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub primary: bool,
    pub enabled: bool,
    pub transform: Rotation,
    /// When set, mirror the named output rather than extending the desktop.
    #[serde(default)]
    pub mirror_of: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "response", rename_all = "kebab-case")]
pub enum Response {
    Ok,
    Error { message: String },
    Windows { windows: Vec<WindowInfo> },
    Layers { layers: Vec<LayerInfo> },
    Shell { running: bool, pid: Option<u32>, restarts: u32 },
    Keyboard {
        layouts: Vec<String>,
        active: Option<String>,
        #[serde(default)]
        repeat_delay: i32,
        #[serde(default)]
        repeat_rate: i32,
    },
    Cursor { shape: String },
    CastStarted { id: u64, node: u32, x: i32, y: i32, width: i32, height: i32 },
    Casts { casts: Vec<CastInfo> },
    /// The virtual desktops: how many, which is showing (from 0), and which
    /// desktop each window is on.
    Desktops { count: usize, current: usize, windows: Vec<(u64, usize)> },
    /// The dock's window cards, in order; empty when none are up. Places
    /// are on the desktop: x, y, width, height.
    DockCards { cards: Vec<DockCardInfo>, row: Option<(i32, i32, i32, i32)> },
    /// `pointer` counts the redraws the pointer asked for (motion, cursor
    /// shape), which a test can read on its own: other events repaint the
    /// screen too, and they are not the pointer's doing.
    Frames { redraws: u64, painted: u64, pointer: u64 },
    Outputs { outputs: Vec<OutputInfo> },
    Screens { screens: Vec<ScreenInfo> },
    Pointer { settings: pointer::PointerSettings, devices: Vec<pointer::PointerDevice> },
    WindowsConfig { settings: windows::WindowSettings },
    Shortcuts { config: shortcuts::ShortcutsConfig },
    Idle { settings: idle::IdleSettings, has_battery: bool, on_battery: bool },
    /// `stamp` is the version the package's postinst last wrote (none until
    /// the first upgrade); `comp_changed` is whether the running compositor
    /// is now an old binary, replaced on disk, that runs until next log-in.
    UpdateStatus { stamp: Option<String>, comp_changed: bool },
    ClipboardHistory { entries: Vec<clipboard::ClipEntry> },
    ClipboardSettings { settings: clipboard::ClipboardSettings },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: u64,
    pub title: String,
    pub app_id: String,
    /// Whether the compositor draws this window's frame. A client that
    /// decorates itself — Chrome does — has none, and its own title bar is
    /// the only one on screen.
    pub decorated: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub focused: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub always_on_top: bool,
    /// Position in the stack, 0 = bottom. Minimized windows have none.
    pub stack: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerInfo {
    pub namespace: String,
    /// Whether the surface has drawn anything yet.
    pub drawn: bool,
    pub layer: String,
    /// Where it is on its screen (from the screen's top-left corner).
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// The screen it is on.
    #[serde(default)]
    pub output: String,
}

/// Send one request and wait for the answer.
pub fn send(socket: &Path, request: &Request) -> anyhow::Result<Response> {
    let mut stream = UnixStream::connect(socket)?;
    // A compositor that has stopped answering must not hang its caller too.
    stream.set_read_timeout(Some(std::time::Duration::from_secs(30)))?;
    let mut line = serde_json::to_string(request)?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    let mut reader = BufReader::new(stream);
    let mut answer = String::new();
    reader.read_line(&mut answer)?;
    Ok(match serde_json::from_str(&answer)? {
        Response::Error { message } if message.contains("unknown variant") => Response::Error { message: OUTDATED.into() },
        other => other,
    })
}

/// What a request newer than the running compositor gets back: an update
/// was installed, and the compositor only changes at login.
pub const OUTDATED: &str = "Log out and back in to finish updating the desktop, then try again.";

/// Linux evdev key codes for the keys `fellowship-msg` knows by name.
pub fn key_code(name: &str) -> Option<u32> {
    let name = name.to_ascii_lowercase();
    let code = match name.as_str() {
        "esc" | "escape" => 1,
        "1" => 2,
        "2" => 3,
        "3" => 4,
        "4" => 5,
        "5" => 6,
        "6" => 7,
        "7" => 8,
        "8" => 9,
        "9" => 10,
        "0" => 11,
        "backspace" => 14,
        "tab" => 15,
        "q" => 16,
        "w" => 17,
        "e" => 18,
        "r" => 19,
        "t" => 20,
        "y" => 21,
        "u" => 22,
        "i" => 23,
        "o" => 24,
        "p" => 25,
        "enter" | "return" => 28,
        "ctrl" | "control" => 29,
        "a" => 30,
        "s" => 31,
        "d" => 32,
        "f" => 33,
        "g" => 34,
        "h" => 35,
        "j" => 36,
        "k" => 37,
        "l" => 38,
        "shift" => 42,
        "z" => 44,
        "x" => 45,
        "c" => 46,
        "v" => 47,
        "b" => 48,
        "n" => 49,
        "m" => 50,
        "alt" => 56,
        "space" => 57,
        "print" | "printscreen" => 99,
        "mute" | "volumemute" => 113,
        "volumedown" => 114,
        "volumeup" => 115,
        "up" => 103,
        "left" => 105,
        "right" => 106,
        "down" => 108,
        "home" => 102,
        "end" => 107,
        "pageup" => 104,
        "pagedown" => 109,
        "insert" => 110,
        "delete" | "del" => 111,
        "minus" | "-" => 12,
        "equal" | "=" => 13,
        "slash" | "/" => 53,
        "period" | "." => 52,
        "comma" | "," => 51,
        "semicolon" | ";" => 39,
        "f1" => 59,
        "f2" => 60,
        "f3" => 61,
        "f4" => 62,
        "f5" => 63,
        "f6" => 64,
        "f7" => 65,
        "f8" => 66,
        "f9" => 67,
        "f10" => 68,
        "f11" => 87,
        "f12" => 88,
        "super" | "logo" | "meta" => 125,
        _ => return None,
    };
    Some(code)
}

/// Linux evdev codes for mouse buttons.
pub fn button_code(name: &str) -> Option<u32> {
    match name {
        "left" => Some(0x110),
        "right" => Some(0x111),
        "middle" => Some(0x112),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_entry_mirror_of_is_backward_compatible() {
        let old = r#"{"name":"HDMI-A-1","x":1920,"y":0,"primary":false,"enabled":true,"transform":"normal"}"#;
        let parsed: LayoutEntry = serde_json::from_str(old).expect("parse legacy LayoutEntry");
        assert_eq!(parsed.mirror_of, None);

        let mirrored = LayoutEntry {
            name: "HDMI-A-1".into(),
            x: 0,
            y: 0,
            primary: false,
            enabled: true,
            transform: Rotation::Normal,
            mirror_of: Some("eDP-1".into()),
        };
        let json = serde_json::to_string(&mirrored).unwrap();
        let round: LayoutEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(round, mirrored);
    }
}
