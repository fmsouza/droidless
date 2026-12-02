# hello-tauri

A Tauri v2 app with a vanilla frontend and no bundler, described only by its overlay,
`hello-tauri.overlay.yml` (`source: .`), so droidless builds it in a work copy and never writes
here. `droidless prepare --config hello-tauri.overlay.yml` installs its packages with `npm ci`,
then runs `tauri android init --ci --skip-targets-install` from `node_modules`, which generates
`src-tauri/gen/android` in the work copy; `droidless build` then runs
`tauri android build --aab --ci`, whose Gradle applies droidless's init script through
droidless's own Gradle home.

Made on 2026-12-02 with `npm create tauri-app@latest -- hello-tauri --template vanilla --manager
npm --identifier io.github.fmsouza.droidless.sample --yes` (create-tauri-app 4.7.5), then
`npm install` and `cargo generate-lockfile --manifest-path src-tauri/Cargo.toml` (Rust 1.100.1):

- `@tauri-apps/cli` 2.13.0 (in `devDependencies`), `tauri` 2.13.0, `tauri-build` 2.8.0,
  `tauri-plugin-opener` 2.7.3.
- The identifier, `io.github.fmsouza.droidless.sample`, is the test app's package.
- The template's README was replaced by this one.

Building it needs Node.js, the four Rust targets
(`rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android
x86_64-linux-android`) and the pinned NDK in the SDK (`droidless setup --download`).

`package-lock.json` and `src-tauri/Cargo.lock` are committed; `node_modules`, `src-tauri/target`
and `src-tauri/gen` are not.
