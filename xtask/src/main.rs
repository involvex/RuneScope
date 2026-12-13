//! Android APK packager for this workspace.
//!
//! Usage:
//!   cargo xtask android [--abi arm64-v8a|x86_64] [--release] [--build-only]
//!
//! Builds a signed debug APK and prints adb install/launch lines.
//! Does not run adb — install and start the APK yourself.

// `env::set_var` is unsafe on edition 2024; used only before spawning cargo.
#![allow(unsafe_code)]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const APP_PACKAGE: &str = "dev.runescope.app";
const LIB_STEM: &str = "runescope";
const RUNE_ANDROID_HOST_DIR: &str = "crates/rune/android/src/main/java/dev/rune";
/// Fallback when the GitHub contents API is unreachable. Keep in sync with the pinned Rune rev.
const FALLBACK_KOTLIN_FILES: &[&str] = &[
    "RuneActivity.kt",
    "RuneClipboard.kt",
    "RuneClipboardProvider.kt",
    "RuneCredentials.kt",
    "RuneDisplayFeatures.kt",
    "RuneInputConnection.kt",
    "RuneMediaPlayer.kt",
    "RuneSelectionOverlay.kt",
    "RuneSpellChecker.kt",
    "RuneUserPresence.kt",
    "RuneView.kt",
];

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let Some(cmd) = args.next() else {
        eprintln!("usage: cargo xtask android [--abi arm64-v8a|x86_64] [--release] [--build-only]");
        return ExitCode::FAILURE;
    };
    if cmd != "android" {
        eprintln!("unknown xtask command {cmd} (expected android)");
        return ExitCode::FAILURE;
    }

    let mut abi = "x86_64".to_string();
    let mut release = false;
    let mut build_only = true;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--abi" => {
                abi = args.next().unwrap_or_else(|| "x86_64".into());
            }
            "--release" => release = true,
            "--build-only" => build_only = true,
            "--install-hint" => build_only = true,
            other => {
                eprintln!("unknown flag {other}");
                return ExitCode::FAILURE;
            }
        }
    }
    let _ = build_only;

    if let Err(err) = run_android(&abi, release) {
        eprintln!("error: {err}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn run_android(abi: &str, release: bool) -> Result<(), String> {
    let (target, _) = match abi {
        "arm64-v8a" => ("aarch64-linux-android", abi),
        "x86_64" => ("x86_64-linux-android", abi),
        other => return Err(format!("unsupported ABI {other} (expected arm64-v8a or x86_64)")),
    };

    let root = workspace_root()?;
    let rev = read_rune_rev(&root.join("Cargo.toml"))?;
    let profile = if release { "release" } else { "debug" };

    let sdk = env::var("ANDROID_HOME")
        .or_else(|_| env::var("ANDROID_SDK_ROOT"))
        .map_err(|_| "ANDROID_HOME (or ANDROID_SDK_ROOT) is not set".to_string())?;
    let sdk = PathBuf::from(sdk);
    if !sdk.is_dir() {
        return Err(format!("Android SDK not found at {}", sdk.display()));
    }

    let ndk = find_ndk(&sdk)?;
    let platform_dir = newest_subdir(&sdk.join("platforms"), "android-")?;
    let build_tools = newest_subdir(&sdk.join("build-tools"), "")?;
    let android_jar = platform_dir.join("android.jar");
    if !android_jar.is_file() {
        return Err(format!("missing {}", android_jar.display()));
    }

    let prebuilt = ndk_prebuilt(&ndk)?;
    let ndk_bin = ndk.join("toolchains/llvm/prebuilt").join(&prebuilt).join("bin");
    let clang = newest_clang(&ndk_bin, target)?;
    let ar = ndk_bin.join(if cfg!(windows) { "llvm-ar.exe" } else { "llvm-ar" });

    let target_env = target.replace('-', "_");
    let target_upper = target_env.to_ascii_uppercase();
    // SAFETY: single-threaded setup before cargo spawn.
    unsafe {
        env::set_var(format!("CC_{target_env}"), &clang);
        env::set_var(format!("AR_{target_env}"), &ar);
        env::set_var(format!("CARGO_TARGET_{target_upper}_LINKER"), &clang);
    }

    println!("Building app ({target}, {profile})...");
    let mut cargo = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo
        .arg("build")
        .arg("--manifest-path")
        .arg(root.join("Cargo.toml"))
        .arg("--target")
        .arg(target)
        .arg("-p")
        .arg("app")
        .current_dir(&root);
    if release {
        cargo.arg("--release");
    }
    run_cmd(&mut cargo)?;

    let so_name = format!("lib{LIB_STEM}.so");
    let cargo_target = cargo_target_dir(&root);
    let so_path = cargo_target.join(target).join(profile).join(&so_name);
    if !so_path.is_file() {
        return Err(format!("expected shared library missing: {}", so_path.display()));
    }

    let out = cargo_target.join("android/app").join(abi);
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(out.join(format!("apk/lib/{abi}"))).map_err(io_err)?;
    fs::create_dir_all(out.join("dex")).map_err(io_err)?;

    let kt_dir = ensure_kotlin_host(&root, &rev)?;
    let kt_sources = kotlin_sources_in(&kt_dir)?;
    if kt_sources.is_empty() {
        return Err(format!(
            "no Kotlin host sources under {}; expected *.kt from {}",
            kt_dir.display(),
            RUNE_ANDROID_HOST_DIR
        ));
    }
    let kotlinc_bin = resolve_kotlinc()?;
    ensure_kotlinc_compatible(&kotlinc_bin)?;
    println!(
        "Compiling Kotlin host (dev.rune, {} files) with {}...",
        kt_sources.len(),
        kotlinc_bin.display()
    );
    let classes_jar = out.join("classes.jar");
    let mut kotlinc = command_path(&kotlinc_bin);
    kotlinc
        .arg("-cp")
        .arg(&android_jar)
        .arg("-jvm-target")
        .arg("11")
        .arg("-d")
        .arg(&classes_jar);
    for path in &kt_sources {
        kotlinc.arg(path);
    }
    run_cmd(&mut kotlinc)?;

    let mut d8_inputs = vec![classes_jar.clone()];
    if let Some(stdlib) = kotlin_stdlib() {
        d8_inputs.push(stdlib);
    }
    let d8 = build_tools.join(if cfg!(windows) { "d8.bat" } else { "d8" });
    let mut d8_cmd = command_path(&d8);
    d8_cmd
        .arg("--lib")
        .arg(&android_jar)
        .arg("--min-api")
        .arg("26")
        .arg("--output")
        .arg(out.join("dex"));
    for input in &d8_inputs {
        d8_cmd.arg(input);
    }
    run_cmd(&mut d8_cmd)?;

    println!("Packaging APK...");
    let aapt2 = build_tools.join(if cfg!(windows) { "aapt2.exe" } else { "aapt2" });
    let unaligned = out.join("unaligned.apk");
    let manifest = root.join("mobile/android/AndroidManifest.xml");
    let res_dir = root.join("mobile/android/res");
    let compiled_res = out.join("compiled-res");
    let _ = fs::remove_dir_all(&compiled_res);
    fs::create_dir_all(&compiled_res).map_err(io_err)?;
    if res_dir.is_dir() {
        run_cmd(
            Command::new(&aapt2)
                .arg("compile")
                .arg("--dir")
                .arg(&res_dir)
                .arg("-o")
                .arg(&compiled_res),
        )?;
    }
    let flats: Vec<PathBuf> = fs::read_dir(&compiled_res)
        .map_err(io_err)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("flat"))
        .collect();
    let manifest_text = fs::read_to_string(&manifest).unwrap_or_default();
    if flats.is_empty() && manifest_text.contains("@mipmap/") {
        return Err(format!(
            "manifest references @mipmap/ but aapt2 produced no .flat files under {}; check {}",
            compiled_res.display(),
            res_dir.display()
        ));
    }
    let mut link = Command::new(&aapt2);
    link.arg("link")
        .arg("-I")
        .arg(&android_jar)
        .arg("--manifest")
        .arg(&manifest)
        .arg("-o")
        .arg(&unaligned)
        .arg("--auto-add-overlay");
    for flat in &flats {
        link.arg(flat);
    }
    run_cmd(&mut link)?;

    fs::copy(out.join("dex/classes.dex"), out.join("apk/classes.dex")).map_err(io_err)?;
    fs::copy(&so_path, out.join(format!("apk/lib/{abi}/{so_name}"))).map_err(io_err)?;

    // Store classes.dex + native lib into the APK zip.
    let apk_dir = out.join("apk");
    zip_add(
        &unaligned,
        &apk_dir,
        &[
            PathBuf::from("classes.dex"),
            PathBuf::from(format!("lib/{abi}/{so_name}")),
        ],
    )?;

    let zipalign = build_tools.join(if cfg!(windows) { "zipalign.exe" } else { "zipalign" });
    let aligned = out.join("aligned.apk");
    run_cmd(
        Command::new(&zipalign)
            .arg("-f")
            .arg("-p")
            .arg("4")
            .arg(&unaligned)
            .arg(&aligned),
    )?;

    let keystore = out.join("debug.keystore");
    if !keystore.is_file() {
        run_cmd(
            script_or_program("keytool")?
                .args([
                    "-genkeypair",
                    "-noprompt",
                    "-keystore",
                ])
                .arg(&keystore)
                .args([
                    "-storepass",
                    "android",
                    "-keypass",
                    "android",
                    "-alias",
                    "androiddebugkey",
                    "-keyalg",
                    "RSA",
                    "-keysize",
                    "2048",
                    "-validity",
                    "10000",
                    "-dname",
                    "CN=Rune Debug,O=Rune,C=US",
                ]),
        )?;
    }

    let apk = out.join(format!("app-{abi}.apk"));
    let apksigner = build_tools.join(if cfg!(windows) { "apksigner.bat" } else { "apksigner" });
    run_cmd(
        command_path(&apksigner)
            .arg("sign")
            .arg("--ks")
            .arg(&keystore)
            .arg("--ks-pass")
            .arg("pass:android")
            .arg("--key-pass")
            .arg("pass:android")
            .arg("--out")
            .arg(&apk)
            .arg(&aligned),
    )?;

    println!("Built APK: {}", apk.display());
    println!();
    println!("Install and launch (run these yourself):");
    println!("  adb install -r \"{}\"", apk.display());
    println!("  adb shell am start -n {APP_PACKAGE}/dev.rune.RuneActivity");
    println!("  adb logcat -s Rune");
    Ok(())
}

fn workspace_root() -> Result<PathBuf, String> {
    let mut dir = env::current_dir().map_err(io_err)?;
    loop {
        if dir.join("Cargo.toml").is_file() && dir.join("crates/app").is_dir() {
            return Ok(dir);
        }
        if !dir.pop() {
            return Err("could not find workspace root (missing crates/app)".into());
        }
    }
}

fn read_rune_rev(manifest: &Path) -> Result<String, String> {
    let text = fs::read_to_string(manifest).map_err(io_err)?;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("rune ") || line.starts_with("rune=") {
            if let Some(rev) = extract_rev(line) {
                return Ok(rev);
            }
        }
    }
    Err("could not find rune rev in workspace Cargo.toml".into())
}

fn extract_rev(line: &str) -> Option<String> {
    let key = "rev = \"";
    let start = line.find(key)? + key.len();
    let end = line[start..].find('"')? + start;
    Some(line[start..end].to_string())
}

fn cargo_target_dir(root: &Path) -> PathBuf {
    match env::var_os("CARGO_TARGET_DIR") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => root.join("target"),
    }
}

fn ensure_kotlin_host(root: &Path, rev: &str) -> Result<PathBuf, String> {
    let cache = cargo_target_dir(root).join(format!("android-host/{rev}/dev/rune"));
    let names = list_kotlin_host_files(rev)?;
    let marker = cache.join(".ok");
    let marker_body = names.join("\n");
    let cache_complete = marker.is_file()
        && fs::read_to_string(&marker).unwrap_or_default().trim() == marker_body.trim()
        && names.iter().all(|name| cache.join(name).is_file());
    if cache_complete {
        return Ok(cache);
    }
    fs::create_dir_all(&cache).map_err(io_err)?;
    println!("Fetching Kotlin host at rev {rev} ({} files)...", names.len());
    for name in &names {
        let url = format!(
            "https://raw.githubusercontent.com/anomalyco/rune/{rev}/{RUNE_ANDROID_HOST_DIR}/{name}"
        );
        let body = http_get(&url)?;
        fs::write(cache.join(name), body).map_err(io_err)?;
    }
    // Drop stale .kt files left from an older incomplete allowlist for this rev.
    for entry in fs::read_dir(&cache).map_err(io_err)? {
        let path = entry.map_err(io_err)?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("kt") {
            continue;
        }
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !names.iter().any(|n| n == file_name) {
            let _ = fs::remove_file(&path);
        }
    }
    fs::write(&marker, marker_body.as_bytes()).map_err(io_err)?;
    Ok(cache)
}

fn list_kotlin_host_files(rev: &str) -> Result<Vec<String>, String> {
    let url = format!(
        "https://api.github.com/repos/anomalyco/rune/contents/{RUNE_ANDROID_HOST_DIR}?ref={rev}"
    );
    match http_get_github_json(&url) {
        Ok(body) => {
            let names = kotlin_names_from_contents_json(&body);
            if names.is_empty() {
                Err(format!(
                    "GitHub contents listing for rev {rev} returned no .kt files under {RUNE_ANDROID_HOST_DIR}"
                ))
            } else {
                Ok(names)
            }
        }
        Err(err) => {
            eprintln!("warning: {err}; using fallback Kotlin host file list");
            Ok(FALLBACK_KOTLIN_FILES
                .iter()
                .map(|s| (*s).to_string())
                .collect())
        }
    }
}

fn kotlin_sources_in(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths = fs::read_dir(dir)
        .map_err(io_err)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("kt"))
        .collect::<Vec<_>>();
    paths.sort();
    Ok(paths)
}

/// Pull `"name": "….kt"` entries from a GitHub contents API array (no JSON crate).
fn kotlin_names_from_contents_json(body: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = body;
    while let Some(idx) = rest.find("\"name\"") {
        rest = &rest[idx + "\"name\"".len()..];
        let Some(colon) = rest.find(':') else {
            break;
        };
        rest = &rest[colon + 1..];
        let Some(quote) = rest.find('"') else {
            break;
        };
        rest = &rest[quote + 1..];
        let Some(end) = rest.find('"') else {
            break;
        };
        let name = &rest[..end];
        rest = &rest[end + 1..];
        if name.ends_with(".kt") && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    names.sort();
    names
}

fn http_get(url: &str) -> Result<Vec<u8>, String> {
    // Prefer curl for TLS reliability across hosts.
    let output = Command::new("curl")
        .args(["-fsSL", url])
        .output()
        .map_err(|err| format!("curl failed: {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "curl {url} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(output.stdout)
}

fn http_get_github_json(url: &str) -> Result<String, String> {
    // GitHub requires a User-Agent; Accept keeps the contents schema stable.
    let output = Command::new("curl")
        .args([
            "-fsSL",
            "-H",
            "User-Agent: runescope-xtask",
            "-H",
            "Accept: application/vnd.github+json",
            url,
        ])
        .output()
        .map_err(|err| format!("curl failed: {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "curl {url} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    String::from_utf8(output.stdout).map_err(|err| format!("GitHub JSON was not UTF-8: {err}"))
}

fn find_ndk(sdk: &Path) -> Result<PathBuf, String> {
    if let Ok(p) = env::var("ANDROID_NDK_LATEST_HOME").or_else(|_| env::var("ANDROID_NDK_HOME")) {
        let p = PathBuf::from(p);
        if p.is_dir() {
            return Ok(p);
        }
    }
    newest_subdir(&sdk.join("ndk"), "")
}

fn newest_subdir(dir: &Path, prefix: &str) -> Result<PathBuf, String> {
    let mut entries = fs::read_dir(dir)
        .map_err(|_| format!("missing {}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter(|p| {
            prefix.is_empty()
                || p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(prefix))
        })
        .collect::<Vec<_>>();
    entries.sort();
    entries
        .pop()
        .ok_or_else(|| format!("no entries under {}", dir.display()))
}

fn ndk_prebuilt(ndk: &Path) -> Result<String, String> {
    let base = ndk.join("toolchains/llvm/prebuilt");
    let mut names = fs::read_dir(&base)
        .map_err(|_| format!("missing {}", base.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect::<Vec<_>>();
    names.sort();
    // Prefer host triple matches.
    #[cfg(target_os = "windows")]
    let prefer = "windows-x86_64";
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    let prefer = "linux-x86_64";
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let prefer = "darwin-arm64";
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    let prefer = "darwin-x86_64";
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    let prefer = "";
    if !prefer.is_empty() {
        if names.iter().any(|n| n == prefer) {
            return Ok(prefer.to_string());
        }
    }
    names
        .into_iter()
        .next_back()
        .ok_or_else(|| format!("no NDK prebuilt under {}", base.display()))
}

fn newest_clang(ndk_bin: &Path, target: &str) -> Result<PathBuf, String> {
    let suffix = if cfg!(windows) { "-clang.cmd" } else { "-clang" };
    let mut matches = fs::read_dir(ndk_bin)
        .map_err(io_err)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(target) && n.ends_with(suffix))
        })
        .collect::<Vec<_>>();
    matches.sort();
    matches
        .pop()
        .ok_or_else(|| format!("NDK clang for {target} not found in {}", ndk_bin.display()))
}

fn resolve_kotlinc() -> Result<PathBuf, String> {
    if let Ok(path) = env::var("RUNE_KOTLINC") {
        let path = PathBuf::from(path.trim());
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!("RUNE_KOTLINC is set but not a file: {}", path.display()));
    }
    for name in ["kotlinc.bat", "kotlinc", "kotlinc.cmd"] {
        if let Some(path) = which(name) {
            return Ok(path);
        }
    }
    if let Some(base) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        for rel in [
            "kotlin/kotlinc/bin/kotlinc.bat",
            "Kotlin/kotlinc/bin/kotlinc.bat",
            "kotlin/kotlinc/bin/kotlinc",
        ] {
            let candidate = base.join(rel);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err(
        "kotlinc not found. Install the Kotlin compiler, put it on PATH, or set RUNE_KOTLINC.".into(),
    )
}

/// SDK `d8`/R8 currently parses Kotlin metadata up to 2.4.0. Kotlin 2.5+ floods the build
/// with rewrite warnings and can leave metadata malformed. Fail fast instead.
fn ensure_kotlinc_compatible(kotlinc: &Path) -> Result<(), String> {
    let mut cmd = command_path(kotlinc);
    cmd.arg("-version");
    let output = cmd
        .output()
        .map_err(|err| format!("failed to run {} -version: {err}", kotlinc.display()))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let Some((major, minor)) = parse_kotlinc_version(&text) else {
        eprintln!(
            "warning: could not parse kotlinc version from `{} -version`; continuing.\n{text}",
            kotlinc.display()
        );
        return Ok(());
    };
    if major > 2 || (major == 2 && minor >= 5) {
        return Err(format!(
            "kotlinc {major}.{minor} emits Kotlin metadata that Android SDK d8/R8 (max 2.4.0) cannot parse.\n\
             Install Kotlin 2.4.x and set RUNE_KOTLINC to that kotlinc, or put 2.4.x earlier on PATH.\n\
             See https://developer.android.com/build/kotlin-support"
        ));
    }
    Ok(())
}

/// Pulls the first Kotlin-like `major.minor` from `kotlinc -version` output.
fn parse_kotlinc_version(text: &str) -> Option<(u32, u32)> {
    for word in text.split_whitespace() {
        let digits: String = word
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let mut parts = digits.split('.');
        let Some(major_s) = parts.next() else {
            continue;
        };
        let Some(minor_s) = parts.next() else {
            continue;
        };
        let Ok(major) = major_s.parse::<u32>() else {
            continue;
        };
        let Ok(minor) = minor_s.parse::<u32>() else {
            continue;
        };
        // Skip JRE tokens like 17.0.19; Kotlin releases are 1.x / 2.x.
        if major == 1 || major == 2 {
            return Some((major, minor));
        }
    }
    None
}

fn kotlin_stdlib() -> Option<PathBuf> {
    let kotlinc = resolve_kotlinc().ok()?;
    let home = kotlinc.parent()?.parent()?;
    for rel in ["lib/kotlin-stdlib.jar", "libexec/lib/kotlin-stdlib.jar"] {
        let p = home.join(rel);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Windows `CreateProcess` does not run `kotlinc.bat` when the program name is `kotlinc`.
fn script_or_program(name: &str) -> Result<Command, String> {
    let path = which(name).ok_or_else(|| format!("{name} not on PATH"))?;
    Ok(command_path(&path))
}

fn command_path(path: &Path) -> Command {
    let path = windows_runnable(path);
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if cfg!(windows) && (ext.eq_ignore_ascii_case("bat") || ext.eq_ignore_ascii_case("cmd")) {
        let mut cmd = Command::new("cmd");
        cmd.arg("/D").arg("/C").arg(&path);
        cmd
    } else {
        Command::new(path)
    }
}

/// `where kotlinc` returns the extensionless Unix script first. Prefer the sibling `.bat`/`.cmd`.
fn windows_runnable(path: &Path) -> PathBuf {
    #[cfg(not(windows))]
    {
        return path.to_path_buf();
    }
    #[cfg(windows)]
    {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext.eq_ignore_ascii_case("exe")
            || ext.eq_ignore_ascii_case("bat")
            || ext.eq_ignore_ascii_case("cmd")
            || ext.eq_ignore_ascii_case("com")
        {
            return path.to_path_buf();
        }
        let stem = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if let Some(parent) = path.parent() {
            for candidate in [format!("{stem}.bat"), format!("{stem}.cmd")] {
                let sibling = parent.join(candidate);
                if sibling.is_file() {
                    return sibling;
                }
            }
        }
        path.to_path_buf()
    }
}

fn which(bin: &str) -> Option<PathBuf> {
    let output = Command::new(if cfg!(windows) { "where" } else { "which" })
        .arg(bin)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&output.stdout);
    let path = line.lines().next()?.trim();
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

fn zip_add(apk: &Path, cwd: &Path, members: &[PathBuf]) -> Result<(), String> {
    // Prefer system zip; fall back to PowerShell Compress-Archive is lossy for APK.
    // Use jar from the JDK if zip is missing.
    if which("zip").is_some() {
        let mut cmd = script_or_program("zip")?;
        cmd.arg("-q").arg("-r").arg(apk).current_dir(cwd);
        for m in members {
            cmd.arg(m);
        }
        return run_cmd(&mut cmd);
    }
    if which("jar").is_some() {
        let mut cmd = script_or_program("jar")?;
        cmd.arg("uf").arg(apk).current_dir(cwd);
        for m in members {
            cmd.arg(m);
        }
        return run_cmd(&mut cmd);
    }
    Err("need `zip` or `jar` on PATH to pack the APK".into())
}

fn run_cmd(cmd: &mut Command) -> Result<(), String> {
    let status = cmd.status().map_err(|err| format!("failed to spawn {:?}: {err}", cmd))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("command failed with status {status}: {:?}", cmd))
    }
}

fn io_err(err: std::io::Error) -> String {
    err.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kotlin_names_from_contents_json() {
        let body = r#"[
          {"name":"RuneActivity.kt","type":"file"},
          {"name":"README.md","type":"file"},
          {"name":"RuneCredentials.kt","type":"file"},
          {"name":"nested","type":"dir"}
        ]"#;
        assert_eq!(
            kotlin_names_from_contents_json(body),
            vec![
                "RuneActivity.kt".to_string(),
                "RuneCredentials.kt".to_string(),
            ]
        );
    }

    #[test]
    fn fallback_list_includes_post_pin_host_files() {
        for required in [
            "RuneCredentials.kt",
            "RuneMediaPlayer.kt",
            "RuneSpellChecker.kt",
            "RuneView.kt",
        ] {
            assert!(
                FALLBACK_KOTLIN_FILES.contains(&required),
                "missing {required} in FALLBACK_KOTLIN_FILES"
            );
        }
    }

    #[test]
    fn parses_kotlinc_version_from_typical_output() {
        assert_eq!(
            parse_kotlinc_version("info: kotlinc-jvm 2.5.0 (JRE 17.0.19+10-LTS)"),
            Some((2, 5))
        );
        assert_eq!(
            parse_kotlinc_version("info: kotlinc-jvm 2.4.21 (JRE 17.0.12+7)"),
            Some((2, 4))
        );
        assert_eq!(
            parse_kotlinc_version("info: kotlinc-jvm 1.9.24 (JRE 11.0.2+9)"),
            Some((1, 9))
        );
        assert_eq!(parse_kotlinc_version("not a version line"), None);
    }
}
