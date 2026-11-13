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

/// The environment variable the compositor sets for its children.
pub const SOCKET_ENV: &str = "FELLOWSHIP_SOCKET";

/// The socket path for a compositor serving `wayland_display`.
pub fn socket_path(wayland_display: &str) -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join(format!("fellowship-{wayland_display}.sock"))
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
    /// Press or release a key (Linux evdev code, e.g. 35 = H).
    Key { code: u32, pressed: bool },
    /// Save the next frame as a PNG.
    Screenshot { path: String },
    /// The keyboard layouts on offer, and the one in use.
    Keyboard,
    /// Start a program inside the session.
    Spawn { command: String },
    /// Stop the shell and start it again.
    RestartShell,
    /// Whether the shell is running, and its process id.
    ShellStatus,
    /// End the session: every app is closed with it.
    LogOut,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "response", rename_all = "kebab-case")]
pub enum Response {
    Ok,
    Error { message: String },
    Windows { windows: Vec<WindowInfo> },
    Layers { layers: Vec<LayerInfo> },
    Shell { running: bool, pid: Option<u32>, restarts: u32 },
    Keyboard { layouts: Vec<String>, active: Option<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: u64,
    pub title: String,
    pub app_id: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub focused: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    /// Position in the stack, 0 = bottom. Minimized windows have none.
    pub stack: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerInfo {
    pub namespace: String,
    /// Whether the surface has drawn anything yet.
    pub drawn: bool,
    pub layer: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Send one request and wait for the answer.
pub fn send(socket: &Path, request: &Request) -> anyhow::Result<Response> {
    let mut stream = UnixStream::connect(socket)?;
    let mut line = serde_json::to_string(request)?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    let mut reader = BufReader::new(stream);
    let mut answer = String::new();
    reader.read_line(&mut answer)?;
    Ok(serde_json::from_str(&answer)?)
}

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
        "up" => 103,
        "left" => 105,
        "right" => 106,
        "down" => 108,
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
