# Changelog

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
