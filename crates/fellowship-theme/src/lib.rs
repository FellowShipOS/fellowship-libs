//! FellowshipOS colours and wallpapers.
//!
//! For now this holds the default "Fellowship" theme as constants. The shared
//! TOML theme file (milestone 3) will replace these, so the NAS web desktop and
//! this desktop read one definition.

use std::path::PathBuf;

/// A colour as 8-bit sRGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// The colour as 0.0–1.0 floats, in the order red, green, blue.
    pub fn to_f32(self) -> [f32; 3] {
        [
            self.0 as f32 / 255.0,
            self.1 as f32 / 255.0,
            self.2 as f32 / 255.0,
        ]
    }
}

/// The palette Chris set for FellowshipOS on 2026-11-07 (dark mode).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    /// Desktop background: midnight forest.
    pub background: Rgb,
    /// Windows and panels: dark pine.
    pub panel: Rgb,
    /// Raised surfaces: moss charcoal.
    pub raised: Rgb,
    /// Borders: weathered green.
    pub border: Rgb,
    /// Primary text: pale parchment.
    pub text: Rgb,
    /// Secondary text: muted linen.
    pub text_muted: Rgb,
    /// Buttons and selection: aged gold.
    pub accent: Rgb,
    /// Healthy: leaf green.
    pub ok: Rgb,
    /// Warnings: amber.
    pub warning: Rgb,
    /// Errors: muted vermilion.
    pub error: Rgb,
}

pub const FELLOWSHIP_DARK: Palette = Palette {
    background: Rgb(0x10, 0x1A, 0x17),
    panel: Rgb(0x1B, 0x29, 0x23),
    raised: Rgb(0x29, 0x39, 0x2F),
    border: Rgb(0x40, 0x52, 0x47),
    text: Rgb(0xEF, 0xE7, 0xD5),
    text_muted: Rgb(0xB7, 0xB2, 0x9E),
    accent: Rgb(0xC5, 0xA4, 0x65),
    ok: Rgb(0x86, 0xB8, 0x8A),
    warning: Rgb(0xE0, 0xA4, 0x52),
    error: Rgb(0xD8, 0x76, 0x67),
};

/// Where FellowshipOS data files (wallpapers and later theme files) live.
///
/// `FELLOWSHIP_DATA_DIR` wins. Otherwise an installed system uses
/// `/usr/share/fellowship`, and a development build uses the workspace's
/// `assets` folder.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("FELLOWSHIP_DATA_DIR") {
        return PathBuf::from(dir);
    }
    let installed = PathBuf::from("/usr/share/fellowship");
    if installed.is_dir() {
        return installed;
    }
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"))
}

/// The default wallpaper for the dark Fellowship theme.
pub fn wallpaper() -> PathBuf {
    data_dir().join("wallpapers/fellowship-dark.jpg")
}

/// The FellowshipOS tree, used on the panel's Apps button.
pub fn logo() -> PathBuf {
    data_dir().join("icons/fellowship-tree.png")
}
