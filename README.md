# fellowship-libs

**Federated architecture:** This is the independent home of shared crates, not the desktop app or the editor. Before touching a feature, read the [repository ownership map](ARCHITECTURE.md) and this repo's [agent guidance](AGENTS.md). Desktop, Strider, Theme Studio, Westlight and Fellowship Notepad release independently.

Small Rust crates shared by FellowshipOS applications, including Strider,
Westlight, Theme Studio, Fellowship Notepad and FellowshipOS Desktop.

| Crate | What it does |
| --- | --- |
| `natural-order` | File name order as people expect it: "file2" before "file10", case and a leading dot ignored |
| `freedesktop-trash` | The freedesktop.org Trash: moving to it with a record, and putting back |
| `freedesktop-thumbnails` | The freedesktop.org thumbnail cache |
| `open-with` | The apps that open a file type, through GIO |
| `strider-view` | The note Strider leaves when it opens a file, so Westlight goes through the pictures in Strider's order |
| `fellowship-ipc` | The messages between the FellowshipOS compositor and its tools and apps (the `fellowship-msg` command stays in fellowship-desktop) |
| `fellowship-focus` | Keyboard focus for iced buttons (`Focusable`, `button`, `next`/`previous`) and shared editable `text_input` (right-click/`Shift+F10` edit menu, per-field Undo/Redo, middle-click primary-selection paste) |
| `fellowship-theme` | FellowshipOS themes: reading the theme files, the built-in Fellowship theme, fonts, icons (the icon set chosen, and finding an icon's file in it: `icons::files`) and wallpapers. The theme files themselves are fellowship-desktop's `themes/` |
| `fellowship-util` | Writing a file all or nothing (`atomic_write`), and starting a program in a session of its own (`OwnSession`) |

None of them needs the Fellowship desktop to build, and each can be used alone.

## Using them

Take a crate from a release tag, never a branch:

```toml
[dependencies]
natural-order = { git = "https://github.com/FellowShipOS/fellowship-libs", tag = "v0.4.0" }
```

and commit your `Cargo.lock`, which records the tag's commit.

## Building

```sh
cargo test --workspace
```

`open-with` needs GLib's development files (`libglib2.0-dev` on Debian).

## License

MIT; see [LICENSE](LICENSE). All workspace crates inherit `license.workspace = true`.
