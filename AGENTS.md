# Repository guidance

**fellowship-libs** holds the small crates that more than one FellowshipOS
app uses (see README.md). They moved here from fellowship-desktop on
2026-12-02 with their history; the plan is fellowship-desktop's
`docs/repo-split-plan.md`.

- This repository builds and tests on its own. Never make a build, test or
  CI step here depend on fellowship-desktop, Westlight or any other checkout.
- A crate belongs here only when two or more apps use it and it depends on no
  Fellowship crate. The desktop's own contracts (`fellowship-ipc`,
  `fellowship-theme`, `fellowship-apps`) stay in fellowship-desktop.
- `strider-view` is a file format between two apps that release apart. A change
  to the note bumps its `VERSION`, and readers keep reading the previous
  version for at least one release of each app.
- `main` is the one long-lived branch. One commit, one area, with the crate as
  the subject's prefix (`natural-order:`, `docs:`).

## Releases

- One version for the workspace (`[workspace.package]`), recorded in
  CHANGELOG.md, tagged `vX.Y.Z` on `main`. Tags are never moved or deleted.
- `Cargo.lock` is committed and every build in CI uses `--locked`.
- Users pin a tag, and their `Cargo.lock` records its commit. A release here
  does nothing until a user moves its pin.

## Working on these crates together with an app

Point the app at this checkout with an untracked `.cargo/config.toml` in the
app's checkout:

```toml
[patch."https://github.com/slackerchris/fellowship-libs"]
natural-order = { path = "../fellowship-libs/crates/natural-order" }  # relative to the app's checkout
```

Remove it before committing the app's `Cargo.lock`.

Bring new features and policy changes to Chris before starting them.
