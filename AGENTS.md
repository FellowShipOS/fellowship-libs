# Repository guidance

> **CURRENT ARCHITECTURE: FEDERATED (Desktop 0.15.0+).** Read the [repository ownership map](https://github.com/slackerchris/fellowship-libs/blob/main/ARCHITECTURE.md) before changing code, checking versions, or following a dated handoff. This checkout owns the shared Rust crates and shared theme format/API. It does **not** own the greeter/lock UI or Theme Studio editor.
>
> **Mandatory preflight:** check `git status --short --branch`, fetch `origin`, compare `HEAD` with `origin/main`, inspect actual repository paths, and verify dependency tags/lockfiles/PINs. If a checkout is behind or diverged, preserve local work and reconcile with current upstream **before** implementation. No destructive resets or force-pushes. Older monolithic paths and migration-phase instructions are historical, not current ownership.

**fellowship-libs** holds the small crates that more than one FellowshipOS
app uses (see README.md). They moved here from fellowship-desktop on
2026-12-02 with their history; the plan is fellowship-desktop's
`docs/repo-split-plan.md`.

- This repository builds and tests on its own. Never make a build, test or
  CI step here depend on fellowship-desktop, Westlight or any other checkout.
- A crate belongs here when an app outside fellowship-desktop needs it.
  `fellowship-ipc` and `fellowship-theme` came here on 2026-12-02 because
  public Westlight needs them and fellowship-desktop is private.
  `fellowship-apps` stays in fellowship-desktop, but its generic helpers came
  here on the same day as libraries: the icon file lookup
  (`fellowship-theme::icons::files`) and `fellowship-util`. Libraries, not a
  service: helpers every app calls often belong in-process, as GTK's icon
  theme or KDE's KIconThemes do.
- `fellowship-ipc` is the compositor's protocol. A change to it is made here,
  tagged, and then the desktop's pin moves; the compositor and its tools
  change in the same fellowship-desktop commit as that pin. Requests and
  replies are JSON, so add variants rather than changing existing ones, and
  keep old ones until no released app sends them.
- `fellowship-theme` reads theme files but holds none, except the built-in
  copy of fellowship-desktop's `themes/fellowship.toml` in
  `crates/fellowship-theme/data/`. Change both together; the desktop's tests
  fail when they differ.
- `strider-view` is a file format between two apps that release apart. A change
  to the note bumps its `VERSION`, and readers keep reading the previous
  version for at least one release of each app.
- `main` is the one long-lived branch. One commit, one area, with the crate as
  the subject's prefix (`ipc:`, `theme:`, `natural-order:`, `docs:`).

## Releases

- One version for the workspace (`[workspace.package]`), recorded in
  CHANGELOG.md, tagged `vX.Y.Z` on `main`. Tags are never moved or deleted.
- `Cargo.lock` is committed and every build in CI uses `--locked`.
- Users pin a tag, and their `Cargo.lock` records its commit. A release here
  does nothing until a user moves its pin.

## Working on these crates together with an app

Point the app's build at this checkout instead of the tag. In
fellowship-desktop, which keeps this checkout at `external/fellowship-libs`,
that's `cargo build --config 'patch."https://github.com/slackerchris/fellowship-libs".<crate>.path="external/fellowship-libs/crates/<crate>"'`
(its `docs/testing.md`). In Westlight, an untracked `.cargo/config.toml`:

```toml
[patch."https://github.com/slackerchris/fellowship-libs"]
natural-order = { path = "../fellowship-libs/crates/natural-order" }
```

Never commit an app's `Cargo.lock` made with the override. Tag a release
here, then move the app's pin.

Bring new features and policy changes to Chris before starting them.
