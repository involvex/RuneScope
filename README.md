# RuneScope

Watchlist-first discovery shell for GitHub repositories and npm packages.
Built with Rune (`create-rune-app`), `rune-kit`, and a Root Access AMOLED/phosphor `crate::theme::kit()`.

## What it does

- **Discover:** GitHub/npm presets (Rust, CLI, Tauri, TypeScript, Bun, Zig, Go, Wasm) plus free-text query. Launch and preset chips refetch Discover using saved prefs (query, source, sort, activity, preset). The toolbar query is written to `prefs.json` as you type (not only on Refresh). Source chips (All / GitHub / npm) skip the unused registry; sort chips (Updated / Stars / Name — Stars uses GitHub stars or npm last-week downloads); activity chips (7d / 14d / 30d / 90d / Any) control GitHub `pushed:>=` (default 14d; Any removes the qualifier).
- **Watchlist:** Bookmarked repos and packages. Refresh loads GitHub `/releases/latest` and npm `dist-tags` / publish times. Launch refreshes a non-empty watchlist in parallel with Discover (separate `Latest` slots; one shared locked ETag cache), unless the host reports the network is offline — then Boot still restores prefs/bookmarks, skips those fetches, and retries them once when connectivity returns (toolbar Refresh stays available).
- **Settings:** Optional GitHub PAT (desktop credential store; Android private file). Save replaces; Clear removes it. Anonymous search is rate-limited; the status bar shows `N GitHub left` from `x-ratelimit-remaining` after GitHub fetches.
- **Look:** Black + phosphor green UI; Android launcher is a black square with a green `>` caret.

npm Registry search ranks by relevance, not publish time. The UI labels that clearly. A repo without GitHub Releases falls back to the latest git tag; with neither, it shows “no GitHub release”.

## Develop (desktop)

Uses the shared Cargo target from `CARGO_TARGET_DIR` when set (preferred). Do not pin a local `target-dir` in `.cargo/config.toml`.

```sh
rune dev
# or
cargo run -p desktop
```

Edit `crates/app/src/view.rs` and `crates/app/src/ui/**` for live updates. Struct/state or signature changes rebuild and relaunch.

## Android

Prerequisites:

- `ANDROID_HOME` with platforms + build-tools (`aapt2`, `d8`, `zipalign`, `apksigner`)
- Android NDK (`ANDROID_NDK_LATEST_HOME` or `$ANDROID_HOME/ndk/*`)
- `kotlinc` **2.4.x** and `keytool` on `PATH` (Kotlin 2.5+ emits metadata that current SDK `d8`/R8 cannot parse; max supported is 2.4.0)
- Optional: `RUNE_KOTLINC` pointing at a 2.4.x `kotlinc` when PATH has a newer compiler
- `rustup target add aarch64-linux-android x86_64-linux-android`

Build a debug APK (does not install):

```sh
# PowerShell example when PATH kotlinc is 2.5+:
# $env:RUNE_KOTLINC = "C:\path\to\kotlin-2.4.21\bin\kotlinc.bat"
cargo xtask android --abi arm64-v8a
# or: cargo xtask android --abi x86_64
```

Then run the printed `adb install` / `am start` commands yourself.

The xtask lists every `dev.rune` `.kt` file at the pinned Rune revision (GitHub contents API, with a local fallback list), caches them under `$CARGO_TARGET_DIR/android-host/<rev>/`, and compiles the full set into the APK. The manifest keeps `RuneActivity` (`singleTask`, `adjustNothing`), `dev.rune.lib_name`, `RuneClipboardProvider`, `INTERNET`, and `ACCESS_NETWORK_STATE` (for Boot offline gating).

## Verify

```sh
cargo test -p app
rune check --pins-only   # when rune-cli is installed
```

## Rune pin

Pinned to Rune revision `89d88abc8370`. Update `rune`, `rune-kit`, `rune-theme-opencode`, and every `[patch.crates-io]` entry together, then run `rune check --pins-only`.

## Agent skills

Installed under `.agents/skills/`:

- `rune-ui`
- `rune-cli`
- `rune-kit`
- `rune-android`
