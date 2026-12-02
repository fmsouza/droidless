# hello-cargo

A pure-Rust app with no Java or Kotlin: a `cdylib` that uses
[android-activity](https://github.com/rust-mobile/android-activity) with its `native-activity`
feature, whose `android_main` polls its events until Android destroys the activity. It is
described only by its overlay, `hello-cargo.overlay.yml` (`source: .`), so droidless builds it in
a work copy and never writes here.

`droidless prepare --config hello-cargo.overlay.yml` reads the package with `cargo metadata` and
writes droidless's Gradle shell into the prepare stage: one `NativeActivity` that loads
`libhello_cargo.so`, labelled "Hello droidless", with Gradle 9.6.0 and the Android Gradle plugin
9.5.3 as `samples/hello-gradle`. `droidless build` then runs
`cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -P 24 -o <shell>/app/src/main/jniLibs build
--release --locked` and the shell's Gradle wrapper with droidless's init script.

Made on 2026-12-02 by hand (no generator), then `cargo generate-lockfile` (Rust 1.100.1):

- `android-activity` 0.6.1, the latest 0.6 release on crates.io that day; `Cargo.lock` has 54
  packages.
- `Cargo.toml` sets `rust-version = "1.85"`, the highest `rust-version` among the locked crates
  (`android-activity`, `jni`, `hashbrown` and others) and edition 2024's floor, so the lockfile
  was resolved for Rust 1.85 and later. It has no `rust-toolchain.toml`: it builds with your own
  Rust.
- The package, `io.github.fmsouza.droidless.sample`, is the test app's.

Building it needs cargo-ndk (`cargo install cargo-ndk --locked`), the Rust targets of the three
ABIs (`rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`) and
the pinned NDK in the SDK (`droidless setup --download`).

`Cargo.lock` is committed; `target/` is not.
