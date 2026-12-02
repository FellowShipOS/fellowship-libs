//! Print every colour of every theme, one per line, to compare with the NAS
//! build: `FELLOWSHIP_THEMES_DIR=…/themes cargo run -p fellowship-theme --example theme-colours`.
use fellowship_theme::{Mode, all, themes_dir};

fn main() {
    for theme in all(&themes_dir()).expect("theme files") {
        for mode in [Mode::Light, Mode::Dark] {
            for (name, rgb) in theme.colours(mode).named() {
                println!("{} {mode} {name} {}", theme.id, rgb.hex());
            }
        }
    }
}
