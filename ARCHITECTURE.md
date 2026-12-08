# FellowshipOS federated repository architecture

> **CURRENT, not a migration proposal.** As of FellowshipOS Desktop **0.15.0** (2026-12-03), the desktop is the integrating product, **not** the source repository for all apps. The earlier monolithic layout and the staged extraction work in Desktop 0.12.0–0.15.0 are historical. This document is the shared, public ownership map for humans and coding agents. Always check the live repository state before acting; version examples below are not immutable.

## Repository ownership: edit the owner, not a leftover copy

| Repository | Canonical owner of | Integration contract |
| --- | --- | --- |
| [slackerchris/fellowship-desktop](https://github.com/FellowShipOS/fellowship-desktop) (private) | Rust compositor, shell, greet/lock screens, Settings and other session apps, **The Grey**, desktop theme definitions and installed artwork, image/ISO builder, installer, apt feed and cross-app/system tests | Integrates independent packages and tag-pinned `fellowship-libs` via Cargo; owns `image/{strider,westlight,theme-studio,notepad}/PIN`. |
| [slackerchris/fellowship-libs](https://github.com/FellowShipOS/fellowship-libs) (public, **this repository**) | Shared reusable Rust crates: `fellowship-theme`, `fellowship-ipc`, `fellowship-focus`, `fellowship-util`, `natural-order`, `freedesktop-trash`, `freedesktop-thumbnails`, `open-with`, `strider-view` | Versioned release tags; consumers pin tags and commit their `Cargo.lock`. Never depend on the private desktop checkout. |
| [slackerchris/strider](https://github.com/FellowShipOS/strider) (public) | Strider file manager implementation (`fellowship-files` binary / `org.fellowship.Files` app ID), its app-specific tests, and `docs/files-design.md` | Standalone repository and independently versioned `strider` .deb, built from desktop's `image/strider/PIN`; desktop keeps cross-app/nested tests. |
| [slackerchris/fellowship-theme-studio](https://github.com/FellowShipOS/fellowship-theme-studio) (public) | Theme Studio application, editor, generator, portable `.fellowship-theme` packages, app-specific tests and its design plan | Independently versioned `fellowship-theme-studio` .deb built from desktop's `image/theme-studio/PIN`. Theme *format, parsing and shared theme API* belong in `fellowship-libs`. |
| [slackerchris/westlight](https://github.com/FellowShipOS/westlight) (public) | Westlight image viewer/editor, core, app-specific tests and its design spec | Standalone build by default; desktop enables the `fellowship` feature and builds the independent `westlight` package from `image/westlight/PIN`. |
| [slackerchris/fellowship-notepad](https://github.com/FellowShipOS/fellowship-notepad) (public) | Fellowship Notepad native editor, RusTXT-derived core, syntax/Markdown support, app-specific tests and upstream synchronization | Standalone build by default; desktop enables the `fellowship` feature and builds the independent `fellowship-notepad` package from `image/notepad/PIN`. |

**Other products are separate:** FellowshipOS Multi-purpose (`~/Git/fellowshipos`) and FellowshipNAS (`~/Git/FellowshipOS-NAS`) are not the Desktop repository and are not required build-time dependencies. Do not silently write code across products.

## How to route changes

- **Login/lock UI, authentication, session behavior, wallpaper rendering, shipped default Fellowship archway artwork:** `fellowship-desktop` (greeter/lock/shell/assets/theme files).
- **Theme Studio user interface**, including a choice to configure login/lock wallpaper: `fellowship-theme-studio`.
- **Shared theme fields, parsing/serialization, discovery and validation**, including any `login_wallpaper` schema/API: `fellowship-libs` (`fellowship-theme`). `fellowship-desktop/themes/fellowship.toml` and the library's built-in `crates/fellowship-theme/data/fellowship.toml` must remain synchronized and validated by desktop tests.
- **File manager behavior:** `strider`. **Image viewer behavior:** `westlight`. **Text editor behavior:** `fellowship-notepad`. **Shared icon-file lookup and helpers:** `fellowship-libs`. **Desktop app list/favorites and release metadata:** `fellowship-desktop`.
- The Grey remains part of `fellowship-desktop`; do not invent a split for it.

**An architectural requirement is not proof of implementation.** Confirm source/tests/tag pins before claiming a feature ships. The themed login wallpaper work may be in progress even though Theme Studio already exists as a separate package.

## Mandatory coding-agent preflight (Neon, Qwen, Claude, or any contributor)

1. Identify the **owning repository** from this map. Open that repository's `AGENTS.md`, `README.md`, current changelog/version, and relevant code. For a multi-repo task, inspect each owner, not only desktop.
2. In **each checkout**, run `git status --short --branch`, `git remote -v`, `git fetch --prune origin`, `git log -1 --oneline HEAD`, `git log -1 --oneline origin/main`, and `git rev-list --left-right --count HEAD...origin/main`. Verify remotes and current source layout before editing. Check `Cargo.toml`, `Cargo.lock`, and `image/*/PIN` as relevant.
3. If local `main` is behind or diverged, **stop before modifying or rewriting history**. Preserve working-tree changes and local-only commits in a branch/backups, assess what has already landed upstream, then integrate onto current `origin/main`. Do not silently reset, force-push, duplicate migrated files, or discard work.
4. Never treat an old `crates/fellowship-files` or `crates/fellowship-theme-studio` path in a historical document as a current owner. The authoritative owner is its independent repository.
5. Read current docs **before** dated session handoffs. Historical plans, screenshots, task notes, and logs record how a feature *was* designed; they are not current implementation instructions. Amend a current doc when ownership changes, preserving historic records with explicit labels.
6. Run applicable `--locked` builds, tests, lint, package and cross-app checks. Never commit a `Cargo.lock` created with local path overrides.

## Cross-repository change and release order

1. Implement/test shared API or theme-format changes in `fellowship-libs`. Tag a release; do not retarget an existing tag.
2. Update and test affected independent apps (Theme Studio, Strider, Westlight, Fellowship Notepad) against the new **tag**, not an uncommitted local path override. Release/tag each changed app.
3. Update `fellowship-desktop` only for its owned behavior and **dependency/pin integration**: Cargo tag references + lockfile, and the independent package `image/*/PIN` tag **and matching commit**. Test the desktop and cross-app integrations.
4. Release packages/apt feed and ISO **separately** according to Desktop's `docs/versioning.md` and publisher instructions. A source version bump, package publish and ISO publish are different events. Do not publish without requested authorization and checks.

Do **not** bump all repositories merely because one has changed. Independent versions are deliberate.

## Working tree layout and source of truth

Chris's normal Desktop checkout is `~/Git/fellowship-desktop`. Independent development checkouts belong in its git-ignored `external/` directory: `external/fellowship-libs`, `external/strider`, `external/fellowship-theme-studio`, `external/westlight`, and `external/fellowship-notepad`. See Desktop's `docs/local-layout.md` for the user's local layout. **These paths are distinct Git repositories**, not members of the Desktop Cargo workspace or files tracked by Desktop.

Remote `main`, released Git tags, tag-pinned commits, and current `AGENTS.md` are the sources of truth for the current layout. Desktop's `docs/repo-split-plan.md` describes *how* the extraction happened; some numbered phases and old tag examples there are historical, not marching orders. Verify the current remote head and pinned versions instead of assuming a version from this document.

## Documentation discipline

When ownership or integration changes, update this shared map **and** all affected `AGENTS.md`, READMEs, current guides, and package pins within the same coordinated change. Link to the owner rather than copying evolving app instructions into Desktop. Keep historical handoffs readable but labeled. Every coding agent should treat stale local docs as suspect until reconciled with current `origin/main`.
