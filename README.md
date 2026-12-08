# runescope

A Rune app scaffolded by `create-rune-app` (desktop + Android) using `rune-kit` and the OpenCode theme.

## Develop (desktop)

```sh
rune dev
```

Edit `crates/app/src/view.rs` for live updates. Struct/state or signature changes rebuild and relaunch.

## Android

Prerequisites:

- `ANDROID_HOME` with platforms + build-tools (`aapt2`, `d8`, `zipalign`, `apksigner`)
- Android NDK (`ANDROID_NDK_LATEST_HOME` or `$ANDROID_HOME/ndk/*`)
- `kotlinc` and `keytool` on `PATH`
- `rustup target add aarch64-linux-android x86_64-linux-android`

Build a debug APK (does not install):

```sh
cargo xtask android --abi arm64-v8a
# or: cargo xtask android --abi x86_64
```

Then run the printed `adb install` / `am start` commands yourself.

## Verify

```sh
rune check
cargo test -p app
```

## Rune pin

Pinned to Rune `dev` revision `35244aa0bb7c`. Update `rune`, `rune-kit`, `rune-theme-opencode`, and every `[patch.crates-io]` entry together, then run `rune check --pins-only`.

## Agent skills

Installed under `.agents/skills/`:

- `rune-ui`
- `rune-cli`
- `rune-kit`
- `rune-android`
