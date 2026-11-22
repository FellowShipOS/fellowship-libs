//! The volume level as PipeWire reports it, shared by the parts that
//! change it: the compositor (volume keys) and the shell (the top bar).
//!
//! Both speak to PipeWire through WirePlumber's `wpctl` — the standard
//! control tool — and both show *what PipeWire says after the change*,
//! clamped and with the mute state, rather than what was asked for.

/// What the default sink says about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub percent: u32,
    pub muted: bool,
}

impl Default for Level {
    fn default() -> Self {
        Level { percent: 65, muted: false }
    }
}

/// Parse `wpctl get-volume` output: `Volume: 0.65`, optionally followed by
/// ` [MUTED]` and a `*` marking an adjusted volume. Anything unparsable is
/// an error rather than a guess — an OSD that lies is worse than none.
pub fn parse_volume(text: &str) -> anyhow::Result<Level> {
    let line = text
        .lines()
        .find(|line| line.trim_start().starts_with("Volume:"))
        .context("no Volume: line")?;
    let rest = line.trim_start().trim_start_matches("Volume:").trim();
    let muted = rest.contains("[MUTED]");
    let number = rest.split_whitespace().next().context("no volume number")?;
    let ratio: f64 = number.parse().with_context(|| format!("{number:?} is not a volume"))?;
    if !ratio.is_finite() || ratio < 0.0 || ratio > 2.0 {
        anyhow::bail!("{ratio} is outside the volume range");
    }
    // PipeWire sinks can be boosted above 1.0 by external tools; clamp the
    // reported percentage to the 0..=100 slider range instead of failing.
    Ok(Level { percent: (ratio.min(1.0) * 100.0).round() as u32, muted })
}

/// The wpctl calls the desktop makes. Five percent is what the volume
/// keys have always stepped by.
pub mod wpctl {
    fn sink(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| arg.to_string()).collect()
    }

    pub fn raise() -> Vec<String> {
        sink(&["set-volume", "@DEFAULT_AUDIO_SINK@", "5%+", "-l", "1.0"])
    }

    pub fn lower() -> Vec<String> {
        sink(&["set-volume", "@DEFAULT_AUDIO_SINK@", "5%-"])
    }

    pub fn mute_toggle() -> Vec<String> {
        sink(&["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
    }

    pub fn read() -> Vec<String> {
        sink(&["get-volume", "@DEFAULT_AUDIO_SINK@"])
    }

    /// Set an exact level, as the slider does.
    pub fn set(percent: u32) -> Vec<String> {
        sink(&[
            "set-volume",
            "@DEFAULT_AUDIO_SINK@",
            &format!("{:.2}", f64::from(percent.min(100)) / 100.0),
        ])
    }
}

use anyhow::Context;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_volume_reads_as_unmuted() {
        let level = parse_volume("Volume: 0.65\n").unwrap();
        assert_eq!(level, Level { percent: 65, muted: false });
    }

    #[test]
    fn the_muted_and_adjusted_marks_are_carried() {
        let level = parse_volume("Volume: 0.40 [MUTED]\n").unwrap();
        assert_eq!(level, Level { percent: 40, muted: true });
        let level = parse_volume("Volume: 1.00 *\n").unwrap();
        assert_eq!(level, Level { percent: 100, muted: false });
    }

    #[test]
    fn rounding_is_honest_at_the_edges() {
        assert_eq!(parse_volume("Volume: 0.00").unwrap().percent, 0);
        assert_eq!(parse_volume("Volume: 0.995").unwrap().percent, 100);
    }

    #[test]
    fn nonsense_is_an_error_not_a_guess() {
        assert!(parse_volume("").is_err());
        assert!(parse_volume("Default audio sink not found").is_err());
        assert!(parse_volume("Volume: lots").is_err());
        assert!(parse_volume("Volume: -0.5").is_err());
    }

    #[test]
    fn boosted_volume_is_clamped_and_raise_limits_to_unity() {
        assert_eq!(parse_volume("Volume: 1.25\n").unwrap(), Level { percent: 100, muted: false });
        assert!(parse_volume("Volume: 2.50\n").is_err());
        let raise = wpctl::raise();
        assert_eq!(raise, vec!["set-volume", "@DEFAULT_AUDIO_SINK@", "5%+", "-l", "1.0"]);
    }

    #[test]
    fn an_exact_set_is_written_the_way_wpctl_wants_it() {
        let args = wpctl::set(40);
        assert_eq!(args[2], "0.40");
        let args = wpctl::set(100);
        assert_eq!(args[2], "1.00");
        let args = wpctl::set(140);
        assert_eq!(args[2], "1.00", "a hostile percent is clamped");
    }
}
