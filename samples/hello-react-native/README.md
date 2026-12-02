# hello-react-native

A bare React Native app with its `android/` committed. `droidless prepare` installs its packages with `npm ci` and runs no prebuild; `droidless build` builds `android/` with Gradle, whose React Native plugin runs Node to bundle the JavaScript. Its release build type signs with `signingConfigs.debug`, which names `android/app/debug.keystore`; that file is not committed, so a build that succeeds proves droidless switched Gradle's signing off.

Made on 2026-12-02 with `npx @react-native-community/cli@21.1.0 init HelloReactNative --package-name io.github.fmsouza.droidless.sample --skip-git-init --pm npm --install-pods false --directory hello-react-native` (which runs `npm install` for the lockfile):

- React Native 0.88.1, React 19.3.0; Gradle 9.4.1 through the template's wrapper.
- `ndkVersion` 27.1.12297006, `compileSdkVersion` 37, `buildToolsVersion` 37.0.0, `minSdkVersion` 24, `targetSdkVersion` 36, all in `android/build.gradle`'s `buildscript.ext`; no CMake version is named, so the Android Gradle plugin's default is used.
- The package, `io.github.fmsouza.droidless.sample`, is the template's `namespace` and `applicationId` in `android/app/build.gradle`.
- Removed after generating: `ios/`, the CocoaPods tooling (`Gemfile`, `Gemfile.lock`, `.bundle/`, `vendor/`), the template's `README.md` and `android/app/debug.keystore`.

The lockfile is committed; `node_modules` is not.
