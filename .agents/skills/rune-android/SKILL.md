---
name: rune-android
description: >-
  Build and package Rune Android apps with cdylib, rune::android_main!, the
  RuneActivity manifest, and cargo xtask android. Use when editing Android
  entry points, AndroidManifest.xml, or APK packaging in a create-rune-app project.
---

# Rune Android

## Rust

- `crates/app` is `cdylib` + `rlib`.
- Export `rune::android_main!(start)` behind `cfg(target_os = "android")`.
- Pad with `Cx::safe_area()` and `Cx::keyboard_inset()`.

## Manifest

`mobile/android/AndroidManifest.xml` must keep:

- `Theme.DeviceDefault.NoActionBar`
- `android:windowSoftInputMode="adjustNothing"`
- `dev.rune.RuneActivity` (prefer `launchMode="singleTask"` for deep links)
- `meta-data android:name="dev.rune.lib_name"` matching the underscored crate name
- `RuneClipboardProvider` authority `<package>.rune.clipboard`

## Package

Needs `kotlinc` **2.4.x** (not 2.5+): current SDK `d8`/R8 only parses Kotlin metadata up to 2.4.0. Set `RUNE_KOTLINC` when PATH has a newer compiler. The xtask fails fast if `kotlinc -version` reports 2.5+.

```sh
cargo xtask android --abi arm64-v8a
# or --abi x86_64
```

The xtask discovers every `dev.rune` `.kt` at the pinned revision (contents API + fallback list) and compiles them; do not vendor `.kt` files into the app.

Prints `adb install` / `am start` lines. Do **not** run adb install or launch — the developer runs those on their device.
