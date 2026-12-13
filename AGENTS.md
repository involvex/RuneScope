# AGENTS.md

## Commands

- `rune dev` — desktop hot reload / watch-and-restart
- `rune check` — verify pins and `cargo check`
- `cargo test -p app` — headless shell tests
- `cargo xtask android --abi arm64-v8a` — build APK (no adb)

## Layout

- `crates/app` — shared UI (`view.rs` is hot-patchable; panes in `ui/`)
- `crates/desktop` — thin native binary
- `mobile/android` — AndroidManifest.xml
- `xtask` — cross-platform APK packager
- `.agents/skills` — project agent skills

## Conventions

- Keep `rune`, `rune-kit`, `rune-theme-opencode`, and every `[patch.crates-io]` entry on one URL + rev.
- Prefer `crate::theme::kit()` (Root Access AMOLED/phosphor). Keep `rune-theme-opencode` pinned in the workspace even when unused by the app.
- Pad with `Cx::safe_area()` and `bottom.max(cx.keyboard_inset())`.
- Prefer `$CARGO_TARGET_DIR` (shared store) over a local `target/` folder. Do not set `[build] target-dir` in `.cargo/config.toml`.

## Gotchas

- Do not vendor Rune Kotlin sources; xtask discovers and fetches every `dev.rune` `.kt` for the pinned rev (fallback list in `xtask` if the contents API fails).
- Android xtask needs `kotlinc` 2.4.x (not 2.5+); SDK `d8`/R8 still maxes at Kotlin metadata 2.4.0. Use `RUNE_KOTLINC` to override PATH.
- Do not run `adb install` / `am start` from agents; print the commands instead.
- Project skill `rune-ui` is the native UI skill; it is not the personal OpenCode ui-outline skill.
- npm `/-/v1/search` is relevance, not “fresh publishes”. GitHub `/releases/latest` is 404 when a repo only has tags; watch refresh then hits `/tags?per_page=1`.
- Network work runs on `Latest` workers (`ureq` + rustls). Never block the UI thread. Discover/boot, Watch, Detail, and token each use their own `Latest` slot (`jobs::Jobs`). The HTTP ETag cache is one mutex-shared map per `cache.json` path so parallel slots do not clobber saves.

## Current work

- Root Access theme, source/sort/activity/preset chips (Discover refetches), prefs persist including toolbar query as you type; Boot queues Discover and Watchlist refresh in parallel when online (skips when clearly offline, retries once on reconnect); shared locked ETag cache across job slots; status shows GitHub rate-limit remaining; adaptive caret launcher via xtask; Kotlin host list stays in sync with the Rune pin.

## Skills

- `.agents/skills/rune-ui/SKILL.md`
- `.agents/skills/rune-cli/SKILL.md`
- `.agents/skills/rune-kit/SKILL.md`
- `.agents/skills/rune-android/SKILL.md`

## Learned preferences

- User runs `adb install` / app launch themselves.
- Prefer shared `CARGO_TARGET_DIR` over per-repo `target/` to save disk.

## Learned workspace facts

- Repo: https://github.com/involvex/RuneScope
- Needs Rust nightly (edition 2024); `rust-toolchain.toml` pins `nightly`.
