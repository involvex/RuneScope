#![forbid(unsafe_code)]

fn main() {
    // Package is `app`; cdylib/lib stem is `runescope` for Android `dev.rune.lib_name`.
    runescope::desktop_app().run();
}
