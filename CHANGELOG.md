# Changelog

## 0.9.1 (2026-12-09)

- `freedesktop-trash`: hardened per-disk `.Trash-<uid>` creation using `mkdirat`
  + `openat(O_DIRECTORY | O_NOFOLLOW)` with `fstat` ownership verification and
  fail-closed `fchmod(0o700)` tightening (SR-04).
- `freedesktop-trash`: replaced check-then-rename in `trash()` and `restore()`
  with atomic Linux `renameat2(..., RENAME_NOREPLACE)` (falling back only to
  atomic `hard_link` when unsupported, never replacing `rename`, SR-05).

## 0.9.0 (2026-12-07)

- `fellowship-theme`: `icons::app_icons`, a different icon for one app
  (FellowshipOS Desktop RC1 G2). The list is kept in
  `~/.config/fellowship/app-icons` as `<desktop id> = <icon name or picture
  path>`, never in a copy of the app's `.desktop` file. `keep_picture` copies a
  chosen PNG or SVG into `~/.local/share/icons/fellowship-app-icons/` under a
  new name each time; `forget_picture` deletes one of those once no app uses it.
- `fellowship-theme`: `IconFiles::names_in(context)` lists the icon names a
  chain has in a context, for choosing an app's icon from the set.
- `open-with`: an app's chosen icon comes before its own, so Strider's and
  Westlight's Open With show it. `open-with` now depends on `fellowship-theme`.

## 0.8.0 (2026-12-07)

- `fellowship-theme`: icon sizes (FellowshipOS Desktop RC1 G1,
  `docs/icons-design.md` there). `icons::Choice` gains `sizes: Sizes`, with a
  `Size` (small, medium, large) each for the dock, the launcher and Strider's
  folders. They are saved in `~/.config/fellowship/icons` as `dock =`,
  `launcher =` and `files =`; a missing or unknown value is medium, so files
  from before read as today's sizes. **Breaking:** code that builds a
  `Choice` with a struct literal needs `..Default::default()` or `sizes`.
- Records 0.7.2, which was tagged without a version bump or a changelog entry:
  `fellowship-ipc` gained a control flag on casts and a portal-scoped
  `RemoteInput` request (`df1cb6d`).

## 0.7.1 (2026-12-05)

- Brings 0.7.0's clipboard history and 0.6.1's MIT licensing together on
  main. No API change from 0.7.0; the v0.7.0 tag itself carries no LICENSE.

## 0.7.0 (2026-12-04)

- `fellowship-ipc`: clipboard history (FellowshipOS Desktop DESK-023):
  - New `clipboard` module: `ClipEntry`, `ClipKind`, `ClipboardSettings`
    (history, keep, keep-pins, other-tools) with `parse`/`format` for
    `~/.config/fellowship/clipboard`, base64 helpers, `KEEP_CHOICES`,
    `MAX_PINS`, `THUMBNAIL_HEIGHT`.
  - Requests `ClipboardHistory`, `ClipboardPaste { id, paste }`,
    `ClipboardPin`, `ClipboardRemove`, `ClipboardClear`, `ClipboardSettings`,
    `SetClipboardSettings`; responses `ClipboardHistory`, `ClipboardSettings`.
  - Shell requests `OpenClipboard` and `ClipboardChanged`.
  - `ShortcutAction::ClipboardHistory`, default Super+V.

## 0.6.1 (2026-12-05)

- Licensing: the repository and all workspace crates are explicitly MIT
  licensed, with a root LICENSE and `license.workspace = true` in every crate.
- Documentation: register the independent Fellowship Notepad repository and its
  tag-pinned Desktop package integration. No shared API or theme format change.

## 0.6.0 (2026-12-04)

- `fellowship-focus` moved here from `fellowship-desktop` so Strider, Westlight,
  Theme Studio, and Desktop share one keyboard-focus and text-input library:
  - Added `Button::id` on `fellowship_focus::button`.
  - Added `fellowship_focus::text_input`: drop-in replacement for
    `iced::widget::text_input` with right-click and `ContextMenu`/`Shift+F10`
    editing context menu (Undo, Redo, Cut, Copy, Paste, Select All, clamping
    inside viewport edges and respecting `.secure(true)`), per-field Undo/Redo
    (`Ctrl+Z`, `Ctrl+Shift+Z`, `Ctrl+Y`) that captures those shortcuts while
    focused, and middle-click primary-selection paste plus primary-selection
    sync on ordinary fields.
- `fellowship-ipc`:
  - Added backward-compatible `mirror_of: Option<String>` (`#[serde(default)]`)
    to `OutputInfo` and `LayoutEntry` for Display Mirror mode.

## 0.5.0 (2026-12-03)

- `fellowship-theme`:
  - Added optional per-theme `login_wallpaper` field (separate from desktop
    wallpapers) with filename validation, TOML serialization, asset copying and
    pruning (`Theme::login_wallpaper`, `Theme::login_wallpaper_name`,
    `Theme::set_login_wallpaper`, `Theme::resolved_login_wallpaper`,
    `default_login_wallpaper`).
  - Built-in Fellowship theme (`data/fellowship.toml`) declares
    `login_wallpaper = "fellowship-login.jpg"` as the default login/lock
    artwork fallback.
  - Added `greeter::save_custom_atomic` and `greeter::detect_image_extension`
    plus `Appearance.custom` so user-owned custom themes and their validated
    PNG/JPEG/WebP login wallpapers persist safely in `/var/lib/fellowship/greeter/`
    across logout and reboot without exposing `/home`, and clean up when
    switching back to a shipped theme.

## 0.4.0 (2026-12-02)

- `fellowship-theme::icons::files`: finding an icon's file in the chosen icon
  set, by name and context (`IconFiles`, `Context`, `is_vector`). It moved
  here from fellowship-desktop's `fellowship-apps` with its history.
- `fellowship-util`, a new crate: `atomic_write` and `OwnSession`, also from
  `fellowship-apps`, with their tests.
- Both so Strider can leave fellowship-desktop (its split plan, phase 4): the
  generic helpers are libraries here, as GNOME and KDE do it; the desktop's
  app list, favorites and pinned apps stay in `fellowship-apps` there.

## 0.3.0 (2026-12-02)

- `fellowship-theme` (Theme Studio Phase 1):
  - Breaking API change: `Theme::wallpaper` and `fellowship_theme::wallpaper`
    now return `Option<PathBuf>` so palette-only themes can omit wallpapers and
    draw a solid desktop colour.
  - Added user-owned theme discovery alongside shipped themes (`discover`,
    `discover_default`, `user_themes_dir`, `ThemeOrigin`), reserving all shipped
    IDs, skipping broken user files individually with per-file `ThemeProblem`
    diagnostics, and preserving the built-in Fellowship fallback.
  - Added `FORMAT_VERSION = 1` (treating unversioned files as v1 and reporting
    clear unsupported-version errors for future versions), `ModePalette`,
    `author` metadata, TOML serialization (`Theme::to_toml`), atomic saves
    (`save_user` / `save_user_theme`), wallpaper asset copying and pruning
    (`copy_wallpaper_asset`, `prune_unused_wallpapers`), and user theme
    lifecycle operations (`rename_user`, `duplicate`, `delete_user` with
    Fellowship fallback when deleting the active theme).
  - Added applied theme revision tracking (`apply_choice`, `bump_revision`,
    `applied_revision`) and `FileStamp` so saving edits to the active theme
    leaves running apps untouched until Apply while reapplying the same theme
    ID triggers reload for updated colours and same-filename wallpapers.

## 0.2.0 (2026-12-02)

- `fellowship-ipc` and `fellowship-theme` move here from fellowship-desktop,
  with their history (Chris: Westlight is public and needs them, and
  fellowship-desktop is private).
- `fellowship-ipc` no longer has the `release` module or the `fellowship-msg`
  command. Both read fellowship-desktop's own files and stay there.
- `fellowship-theme`: the built-in Fellowship theme is
  `crates/fellowship-theme/data/fellowship.toml`, and `BUILTIN_FELLOWSHIP` is
  public so the desktop can check its `themes/fellowship.toml` against it. A
  development build finds theme files and icons through
  `FELLOWSHIP_DEV_THEMES_DIR` and `FELLOWSHIP_DEV_DATA_DIR`, read when it is
  compiled. The tests that read the desktop's theme files moved to
  fellowship-desktop.

## 0.1.0 (2026-12-02)

- The five crates move here from fellowship-desktop, with their history:
  `natural-order`, `freedesktop-trash`, `freedesktop-thumbnails`, `open-with`
  and `strider-view`. No code changes.
