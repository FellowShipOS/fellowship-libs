//! Clipboard history: what was copied recently, kept by the compositor in
//! memory, shown by the shell (Super+V and the top-bar icon) and set up in
//! Settings → Privacy → Clipboard history. Settings are kept in
//! `~/.config/fellowship/clipboard` by the compositor.
//!
//! The history goes when you log out. Pinned items are kept across sign-ins
//! only when `keep_pins` is on. Other clipboard tools (`ext-data-control`)
//! are let in only when `other_tools` is on.

use serde::{Deserialize, Serialize};

/// What a copy was, judged from the types its app offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClipKind {
    Text,
    /// Formatted text; it also carries plain text where the app gave one.
    Html,
    /// Files copied in a file manager.
    Files,
    Image,
}

impl ClipKind {
    pub fn label(self) -> &'static str {
        match self {
            ClipKind::Text => "Text",
            ClipKind::Html => "Formatted text",
            ClipKind::Files => "Files",
            ClipKind::Image => "Image",
        }
    }
}

/// One entry, as the shell lists it: never the full data, only enough to
/// recognise it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipEntry {
    pub id: u64,
    pub kind: ClipKind,
    /// The first few lines of text, the file names, or "Image, 1920 × 1080".
    pub preview: String,
    /// For images: a small PNG (at most `THUMBNAIL_HEIGHT` high).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "base64_opt")]
    pub thumbnail: Option<Vec<u8>>,
    /// The app id of the window it was copied from, when known.
    #[serde(default)]
    pub app: Option<String>,
    /// When it was copied, in seconds since 1970.
    pub copied_at: u64,
    pub pinned: bool,
    /// What Ctrl+V pastes now.
    pub current: bool,
}

/// Thumbnails are scaled to this height (or less) by the compositor.
pub const THUMBNAIL_HEIGHT: u32 = 96;

/// The choices for how many unpinned items are kept.
pub const KEEP_CHOICES: &[u32] = &[10, 25, 50, 100];

/// At most this many pinned items.
pub const MAX_PINS: usize = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardSettings {
    /// Keep a history at all. Off, only the current copy is kept (so it
    /// still survives its app closing).
    pub history: bool,
    /// How many unpinned items to keep.
    pub keep: u32,
    /// Keep pinned items across sign-ins, in a file only you can read.
    pub keep_pins: bool,
    /// Let other programs read and set the clipboard through the
    /// `ext-data-control` and `wlr-data-control` protocols.
    pub other_tools: bool,
}

impl Default for ClipboardSettings {
    fn default() -> Self {
        ClipboardSettings { history: true, keep: 25, keep_pins: false, other_tools: false }
    }
}

fn yes_no(text: &str) -> Option<bool> {
    match text.trim() {
        "yes" | "true" | "on" => Some(true),
        "no" | "false" | "off" => Some(false),
        _ => None,
    }
}

fn word(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

/// Read `~/.config/fellowship/clipboard`: `key = value` lines. A bad line
/// keeps its default and is reported.
pub fn parse(text: &str) -> (ClipboardSettings, Vec<String>) {
    let mut s = ClipboardSettings::default();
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
        let bad = || format!("line {}: {:?} is not a valid value for {}", n + 1, v.trim(), key.trim());
        match key.trim() {
            "history" => match yes_no(v) {
                Some(b) => s.history = b,
                None => problems.push(bad()),
            },
            "keep" => match v.trim().parse::<u32>() {
                Ok(k) if (1..=500).contains(&k) => s.keep = k,
                _ => problems.push(bad()),
            },
            "keep-pins" => match yes_no(v) {
                Some(b) => s.keep_pins = b,
                None => problems.push(bad()),
            },
            "other-tools" => match yes_no(v) {
                Some(b) => s.other_tools = b,
                None => problems.push(bad()),
            },
            other => problems.push(format!("line {}: unknown setting {other:?}", n + 1)),
        }
    }
    (s, problems)
}

pub fn format(s: &ClipboardSettings) -> String {
    format!(
        "# Clipboard history (Settings → Privacy → Clipboard history).\n\
         history = {}\nkeep = {}\nkeep-pins = {}\nother-tools = {}\n",
        word(s.history),
        s.keep,
        word(s.keep_pins),
        word(s.other_tools),
    )
}

/// Bytes as base64 text (the pin file uses it too).
pub fn encode_base64(bytes: &[u8]) -> String {
    base64_opt::encode(bytes)
}

pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    base64_opt::decode(text)
}

/// Bytes as base64 in JSON, so a thumbnail is a short string rather than a
/// list of numbers.
mod base64_opt {
    use serde::{Deserialize, Deserializer, Serializer};

    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn encode(bytes: &[u8]) -> String {
        let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            out.push(TABLE[(n >> 18) as usize & 63] as char);
            out.push(TABLE[(n >> 12) as usize & 63] as char);
            out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
            out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
        }
        out
    }

    pub fn decode(text: &str) -> Option<Vec<u8>> {
        let value = |c: u8| TABLE.iter().position(|&t| t == c).map(|p| p as u32);
        let text = text.trim_end_matches('=').as_bytes();
        let mut out = Vec::with_capacity(text.len() * 3 / 4);
        for chunk in text.chunks(4) {
            if chunk.len() == 1 {
                return None;
            }
            let mut n = 0u32;
            for (i, &c) in chunk.iter().enumerate() {
                n |= value(c)? << (18 - 6 * i);
            }
            out.push((n >> 16) as u8);
            if chunk.len() > 2 {
                out.push((n >> 8) as u8);
            }
            if chunk.len() > 3 {
                out.push(n as u8);
            }
        }
        Some(out)
    }

    pub fn serialize<S: Serializer>(value: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match value {
            Some(bytes) => s.serialize_some(&encode(bytes)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
        let text: Option<String> = Option::deserialize(d)?;
        match text {
            None => Ok(None),
            Some(t) => decode(&t).map(Some).ok_or_else(|| serde::de::Error::custom("bad base64")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_being_written_and_read() {
        let s = ClipboardSettings { history: false, keep: 50, keep_pins: true, other_tools: true };
        let (back, problems) = parse(&format(&s));
        assert_eq!(back, s);
        assert!(problems.is_empty());
        assert_eq!(parse("").0, ClipboardSettings::default());
    }

    #[test]
    fn a_bad_line_keeps_its_default_and_says_why() {
        let (s, problems) = parse("keep = lots\nkeep-pins = yes\nwhatever = 1\n");
        assert_eq!(s.keep, 25);
        assert!(s.keep_pins);
        assert_eq!(problems.len(), 2);
    }

    #[test]
    fn thumbnails_travel_as_base64() {
        for len in 0..10 {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 37 + 5) as u8).collect();
            assert_eq!(base64_opt::decode(&base64_opt::encode(&bytes)).unwrap(), bytes);
        }
        assert_eq!(base64_opt::encode(b"Man"), "TWFu");
        assert_eq!(base64_opt::encode(b"Ma"), "TWE=");
        let entry = ClipEntry {
            id: 3,
            kind: ClipKind::Image,
            preview: "Image".into(),
            thumbnail: Some(vec![0x89, b'P', b'N', b'G']),
            app: None,
            copied_at: 1,
            pinned: false,
            current: true,
        };
        let json = serde_json::to_string(&entry).unwrap();
        assert!(json.contains("\"iVBORw==\""), "{json}");
        assert_eq!(serde_json::from_str::<ClipEntry>(&json).unwrap(), entry);
    }
}
