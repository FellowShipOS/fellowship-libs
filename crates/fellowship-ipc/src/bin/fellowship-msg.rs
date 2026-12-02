//! fellowship-msg: talk to a running FellowshipOS compositor.
//!
//! Usage:
//!   fellowship-msg [--socket PATH] windows | layers | shell-status | keyboard
//!   fellowship-msg [--socket PATH] cursor | frames | update-status
//!   fellowship-msg move X Y
//!   fellowship-msg click [left|right|middle] [X Y]
//!   fellowship-msg drag [left|right] X1 Y1 X2 Y2 [--hold KEY]
//!   fellowship-msg key COMBO            e.g. alt+h, alt+shift+right
//!   fellowship-msg keydown COMBO        hold keys down without letting go
//!   fellowship-msg keyup COMBO          let them go
//!   fellowship-msg screenshot [--window]   into Screenshots, as Print Screen
//!   fellowship-msg screenshot PATH       the next frame, to PATH
//!   fellowship-msg lock
//!   fellowship-msg lock-screen           lock with the lock screen, as Super+L
//!   fellowship-msg spawn COMMAND...
//!   fellowship-msg restart-shell
//!   fellowship-msg reload-theme
//!   fellowship-msg log-out
//!   fellowship-msg outputs              screens, their modes and scale
//!   fellowship-msg pointer              mouse and touchpad settings, and the devices
//!   fellowship-msg output-set NAME MODE [SCALE]   e.g. eDP-1 1920x1080@60 1.25;
//!                                       reverts after 15 s unless confirmed
//!   fellowship-msg output-confirm       keep the change and save it
//!   fellowship-msg output-revert        undo it now
//!   fellowship-msg screens              the screens as the shell sees them
//!   fellowship-msg layout NAME@X,Y[,primary][,off][,left|right|upside-down]...
//!                                       try an arrangement (reverts like
//!                                       output-set unless confirmed)
//!   fellowship-msg identify             show each screen's name on it
//!   fellowship-msg test-unplug NAME     nested, --test-ipc: pull a screen
//!   fellowship-msg test-plug NAME       and plug it back in
//!   fellowship-msg share screen NAME [APP] | share window ID [APP]
//!                                       share as the portal would, without asking;
//!                                       answers once the PipeWire stream has started
//!   fellowship-msg shares               what is being shared
//!   fellowship-msg stop-shares          stop sharing everything, as the bar's Stop
//!   fellowship-msg dock-cards           the window cards over a dock icon, if any are up
//!   fellowship-msg desktops             how many desktops, which is showing, each window's
//!   fellowship-msg desktop N            go to desktop N (from 1)
//!   fellowship-msg set-desktops N       have N desktops, as Settings → Windows does
//!   fellowship-msg activate-app APP_ID  bring the app's last-used window forward, on any desktop

use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, bail};
use fellowship_ipc::{Request, Response, SOCKET_ENV, button_code, key_code, send, socket_path};

fn main() {
    if let Err(err) = run() {
        eprintln!("fellowship-msg: {err:#}");
        std::process::exit(1);
    }
}

fn find_socket() -> anyhow::Result<PathBuf> {
    if let Some(path) = std::env::var_os(SOCKET_ENV) {
        return Ok(PathBuf::from(path));
    }
    // Outside the session WAYLAND_DISPLAY points at the host desktop, so look
    // for a compositor socket first.
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let found: Vec<PathBuf> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| {
                    n.starts_with("fellowship-")
                        && !n.starts_with("fellowship-shell-")
                        && n.ends_with(".sock")
                })
        })
        .collect();
    match found.len() {
        1 => Ok(found[0].clone()),
        0 => {
            let display = std::env::var("WAYLAND_DISPLAY").context("no compositor socket found")?;
            Ok(socket_path(&display))
        }
        _ => bail!("several compositors are running; pass --socket (found {found:?})"),
    }
}

fn expect_ok(response: Response) -> anyhow::Result<()> {
    match response {
        Response::Ok => Ok(()),
        Response::Error { message } => bail!(message),
        other => bail!("unexpected answer: {other:?}"),
    }
}

fn key(socket: &Path, code: u32, pressed: bool) -> anyhow::Result<()> {
    expect_ok(send(socket, &Request::Key { code, pressed })?)
}

fn button(socket: &Path, button: u32, pressed: bool) -> anyhow::Result<()> {
    expect_ok(send(socket, &Request::Button { button, pressed })?)
}

fn pointer(socket: &Path, x: f64, y: f64) -> anyhow::Result<()> {
    expect_ok(send(socket, &Request::PointerMove { x, y })?)
}

fn num(arg: Option<&String>) -> anyhow::Result<f64> {
    Ok(arg.context("missing number")?.parse()?)
}

fn run() -> anyhow::Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let socket = if args.first().map(String::as_str) == Some("--socket") {
        args.remove(0);
        PathBuf::from(args.remove(0))
    } else {
        find_socket()?
    };
    let Some(command) = args.first().cloned() else {
        bail!("missing command; see the top of fellowship-msg.rs for usage");
    };
    let rest = &args[1..];

    match command.as_str() {
        "windows" | "layers" | "shell-status" | "keyboard" | "cursor" | "frames" | "update-status" => {
            let request = match command.as_str() {
                "windows" => Request::Windows,
                "layers" => Request::Layers,
                "keyboard" => Request::Keyboard,
                "cursor" => Request::Cursor,
                "frames" => Request::Frames,
                "update-status" => Request::UpdateStatus,
                _ => Request::ShellStatus,
            };
            let response = send(&socket, &request)?;
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        "pointer" => {
            let response = send(&socket, &Request::Pointer)?;
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        "outputs" => {
            let response = send(&socket, &Request::Outputs)?;
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        "share" => {
            let what = rest.first().context("missing what to share: screen NAME or window ID")?;
            let target = match what.as_str() {
                "screen" => fellowship_ipc::CastTarget::Screen {
                    name: rest.get(1).context("missing screen name; see: fellowship-msg outputs")?.clone(),
                },
                "window" => fellowship_ipc::CastTarget::Window {
                    id: rest.get(1).context("missing window id; see: fellowship-msg windows")?.parse()?,
                },
                other => bail!("share screen NAME or share window ID, not {other}"),
            };
            let app = rest.get(2).cloned().unwrap_or_else(|| "fellowship-msg".into());
            let response = send(&socket, &Request::StartCast { target, app, cursor: true })?;
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        "shares" => {
            let response = send(&socket, &Request::Casts)?;
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        "stop-shares" => expect_ok(send(&socket, &Request::StopCasts)?)?,
        "desktops" => {
            let response = send(&socket, &Request::Desktops)?;
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        "desktop" => {
            let n: usize = rest.first().context("missing desktop number, from 1")?.parse()?;
            let desktop = n.checked_sub(1).context("desktops count from 1")?;
            expect_ok(send(&socket, &Request::SwitchDesktop { desktop })?)?;
        }
        "set-desktops" => {
            let n: u8 = rest.first().context("missing how many desktops")?.parse()?;
            let Response::WindowsConfig { mut settings } = send(&socket, &Request::WindowsConfig)? else {
                bail!("the compositor did not say its window settings");
            };
            settings.desktops = n;
            expect_ok(send(&socket, &Request::SetWindowsConfig { settings })?)?;
        }
        "activate-app" => {
            let app = rest.first().context("missing app id")?.clone();
            expect_ok(send(&socket, &Request::ActivateApp { app_ids: vec![app], title: None })?)?;
        }
        "dock-cards" => {
            let response = send(&socket, &Request::DockCardsShown)?;
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        "output-set" => {
            let name = rest.first().context("missing output name, e.g. eDP-1")?.clone();
            let mode = rest
                .get(1)
                .context("missing mode, e.g. 1920x1080@60")?
                .parse::<fellowship_ipc::ModeInfo>()
                .map_err(anyhow::Error::msg)?;
            let scale = match rest.get(2) {
                Some(s) => s.parse::<f64>().context("scale must be a number, e.g. 1.25")?,
                None => 1.0,
            };
            expect_ok(send(&socket, &Request::ConfigureOutput { name, mode, scale })?)?;
            println!(
                "applied; reverts in {}s unless confirmed with: fellowship-msg output-confirm",
                fellowship_ipc::REVERT_SECONDS
            );
        }
        "output-confirm" => expect_ok(send(&socket, &Request::ConfirmOutput)?)?,
        "screens" => {
            let response = send(&socket, &Request::Screens)?;
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        "layout" => {
            let screens = rest.iter().map(|one| layout_entry(one)).collect::<anyhow::Result<Vec<_>>>()?;
            expect_ok(send(&socket, &Request::ConfigureLayout { screens })?)?;
            println!(
                "applied; reverts in {}s unless confirmed with: fellowship-msg output-confirm",
                fellowship_ipc::REVERT_SECONDS
            );
        }
        "identify" => expect_ok(send(&socket, &Request::IdentifyScreens)?)?,
        "test-unplug" => {
            let name = rest.first().context("missing screen name")?.clone();
            expect_ok(send(&socket, &Request::TestUnplug { name })?)?
        }
        "test-plug" => {
            let name = rest.first().context("missing screen name")?.clone();
            expect_ok(send(&socket, &Request::TestPlug { name })?)?
        }
        "output-revert" => expect_ok(send(&socket, &Request::RevertOutput)?)?,
        "move" => pointer(&socket, num(rest.first())?, num(rest.get(1))?)?,
        "click" => {
            let name = rest.first().map(String::as_str).unwrap_or("left");
            let code = button_code(name).context("unknown button")?;
            if rest.len() >= 3 {
                pointer(&socket, num(rest.get(1))?, num(rest.get(2))?)?;
                sleep(Duration::from_millis(30));
            }
            button(&socket, code, true)?;
            sleep(Duration::from_millis(30));
            button(&socket, code, false)?;
        }
        "drag" => {
            let code = button_code(rest.first().context("missing button")?).context("unknown button")?;
            let (x1, y1, x2, y2) = (
                num(rest.get(1))?,
                num(rest.get(2))?,
                num(rest.get(3))?,
                num(rest.get(4))?,
            );
            let hold = match rest.get(5).map(String::as_str) {
                Some("--hold") => Some(key_code(rest.get(6).context("--hold needs a key")?).context("unknown key")?),
                _ => None,
            };
            if let Some(k) = hold {
                key(&socket, k, true)?;
            }
            pointer(&socket, x1, y1)?;
            sleep(Duration::from_millis(30));
            button(&socket, code, true)?;
            let steps = 20;
            for i in 1..=steps {
                let t = i as f64 / steps as f64;
                pointer(&socket, x1 + (x2 - x1) * t, y1 + (y2 - y1) * t)?;
                sleep(Duration::from_millis(16));
            }
            button(&socket, code, false)?;
            if let Some(k) = hold {
                key(&socket, k, false)?;
            }
        }
        "key" => {
            let combo = rest.first().context("missing key combination")?;
            let codes = combo
                .split('+')
                .map(|k| key_code(k).with_context(|| format!("unknown key {k}")))
                .collect::<anyhow::Result<Vec<_>>>()?;
            for &c in &codes {
                key(&socket, c, true)?;
                sleep(Duration::from_millis(10));
            }
            for &c in codes.iter().rev() {
                key(&socket, c, false)?;
                sleep(Duration::from_millis(10));
            }
        }
        "keydown" | "keyup" => {
            let combo = rest.first().context("missing key combination")?;
            let pressed = command == "keydown";
            for name in combo.split('+') {
                let code = key_code(name).with_context(|| format!("unknown key {name}"))?;
                key(&socket, code, pressed)?;
            }
        }
        "screenshot" if rest.is_empty() || rest == ["--window"] => {
            // Started from the launcher or a menu: give it a moment to close,
            // so it isn't in the picture.
            sleep(Duration::from_millis(350));
            let window = !rest.is_empty();
            expect_ok(send(&socket, &Request::TakeScreenshot { window })?)?;
        }
        "screenshot" => {
            let path = rest.first().context("missing path")?;
            let path = std::path::absolute(path)?;
            expect_ok(send(
                &socket,
                &Request::Screenshot { path: path.display().to_string(), window: false },
            )?)?;
        }
        "spawn" => expect_ok(send(&socket, &Request::Spawn { command: rest.join(" ") })?)?,
        "restart-shell" => expect_ok(send(&socket, &Request::RestartShell)?)?,
        "reload-theme" => expect_ok(send(&socket, &Request::ReloadTheme)?)?,
        "log-out" => expect_ok(send(&socket, &Request::LogOut)?)?,
        "lock" => expect_ok(send(&socket, &Request::Lock)?)?,
        "lock-screen" => expect_ok(send(&socket, &Request::LockScreen)?)?,
        other => bail!("unknown command {other}"),
    }
    Ok(())
}

/// `NAME@X,Y[,primary][,off][,left|right|upside-down]`.
fn layout_entry(text: &str) -> anyhow::Result<fellowship_ipc::LayoutEntry> {
    let (name, rest) = text.split_once('@').context("expected NAME@X,Y")?;
    let mut parts = rest.split(',');
    let x = parts.next().context("expected NAME@X,Y")?.parse()?;
    let y = parts.next().context("expected NAME@X,Y")?.parse()?;
    let mut entry = fellowship_ipc::LayoutEntry {
        name: name.to_string(),
        x,
        y,
        primary: false,
        enabled: true,
        transform: fellowship_ipc::Rotation::Normal,
    };
    for word in parts {
        match word {
            "primary" => entry.primary = true,
            "off" => entry.enabled = false,
            other => {
                entry.transform = fellowship_ipc::Rotation::from_word(other)
                    .with_context(|| format!("{other:?} is not primary, off, left, right or upside-down"))?
            }
        }
    }
    Ok(entry)
}
