# hello-expo

An Expo app without `android/`. `droidless prepare` installs its packages with `npm ci`, then runs `expo prebuild --platform android --no-install --clean`, which generates `android/` (Continuous Native Generation); `droidless build` then builds that Gradle project. The generated `android/` is ignored by the sample's `.gitignore` and is regenerated on every prepare.

Made on 2026-12-02 with `npx create-expo-app@5.0.0 hello-expo --template blank --no-install --no-agents-md`, then `npm install`:

- Expo SDK 58: `expo` 58.1.0, React Native 0.88.1, React 19.3.0.
- `ndkVersion` 27.1.12297006: Expo's Gradle plugin applies React Native's version catalog (`react-native/gradle/libs.versions.toml`); no CMake version is named, so the Android Gradle plugin's default is used.
- The package, `io.github.fmsouza.droidless.sample`, is set in `app.json` (`expo.android.package`).
- `package.json`'s `overrides` pin `react-dom` and `react-server-dom-webpack` to 19.3.0, the version `expo`'s `bundledNativeModules.json` names. Without them `npm install` fails that day: those optional peers of `expo` and `expo-router` resolve to 19.3.1, which asks for `react@^19.3.1`, while the template pins `react@19.3.0` (React Native requires `react` to match its renderer exactly).

The lockfile is committed; `node_modules` is not.
