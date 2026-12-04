# Overlays: describing an app that is not yours to edit (`--config`)

`droidless.yml` lives in the app. An **overlay** is the same file kept somewhere else, plus where
the app is. Use one when the app belongs to someone else, when you do not want droidless's file in
its repository, or when you keep every app's release settings in one directory of your own.

```yaml
# ~/releases/shop/shop.overlay.yml
type: react-native
source: ~/code/shop
dir: mobile
package: com.example.shop
env:
  FLAVOR: "store"
prepare:
  run:
    - npm run codegen
release:
  track: internal
```

```bash
droidless prepare --config ~/releases/shop/shop.overlay.yml
droidless run --config ~/releases/shop/shop.overlay.yml --to check
droidless store pull --config ~/releases/shop/shop.overlay.yml
```

`--config <file>` is a global option, like `--project`, and every command that reads a project reads
the overlay instead: [`prepare`, `build`, `check`, `run`, `inspect`, `clean`](build.md),
[`setup`](setup.md), [`sign`](signing.md), [`upload`, `next-build` and the release
commands](release.md), [`store`](listing.md) and [`provision`](provision.md). It conflicts with
`--project` (`[usage]`, exit 64), and `run <dir>` with `--config` is `[usage] run's <dir> and
--config both name the project — pass only one of them`.

The samples that use one are [`samples/hello-tauri`](tauri.md#the-sample) and
[`samples/hello-cargo`](cargo.md#the-sample).

## The keys

An overlay holds every key of [`droidless.yml`](config.md#what-droidlessyml-gives-the-commands)
and two more:

| Key | Meaning |
|---|---|
| `type` | Required: `gradle`, `react-native`, `tauri` or `cargo`. An overlay with none is `[config] <file> names no type — add type: gradle, react-native, tauri or cargo`. |
| `source` | Required: the app's directory. Relative to the overlay file's directory, or `~/…` for your home. It must exist: `[config] source in <file> is <path>, which is not a directory — fix source`. |
| `dir` | The project inside `source`; default `.`. A relative path that stays inside `source`: `[config] dir in <file> must be a relative path inside the project — fix dir`. Use it for a monorepo. |

Unknown keys are refused, as in `droidless.yml`. `source` or `dir` in a `droidless.yml` is `[config]
source and dir belong to an overlay — remove them from droidless.yml, or pass the file with --config`
(exit 10).

With `--config`, a `droidless.yml` in the project (`<source>/<dir>`) is not read, and `prepare` says
so: `<source>/<dir>/droidless.yml is not read: <overlay> describes the app.`

### Paths and the home directory

A relative `source` is relative to the overlay file, not to the directory you run droidless in. A
`source` that starts with `~/` (or is `~`) is your home directory: `HOME`, and `USERPROFILE` on
Windows, where the store and release commands read `--config` too. A `source` without `~` needs
neither variable, so an overlay loads where no home is set, in a container for instance. With `~`
and no home, it is `[config] HOME is not set — set HOME`.

### The file's name

The overlay's file name without its last extension names its work copy: `shop.overlay.yml` is
`shop.overlay`. It must be 1 to 64 letters, digits, `.`, `_` and `-`:

```text
[config] the overlay's file name my app.yml cannot name a work copy — rename it with letters, digits, ., _ and -
```

(exit 10). Two overlays with the same file name share a work copy, which the next section refuses
when they point at different apps.

## `env:` and `prepare.run`

`env:` and `prepare.run` are keys of `droidless.yml` too; they are described here because an
overlay is where they are most useful.

```yaml
env:
  FLAVOR: "store"            # always a string: quote true, false and numbers
prepare:
  run:
    - ./scripts/make-config.sh
    - npm run codegen
```

- **`env:`** is a map of plain variables. **Values never print**: `inspect` lists the names, a dry
  run lists each step's program and arguments, and an error never quotes a value.
- **`prepare.run`** is a list of shell commands, each run with `sh -c` in the project, after the
  JavaScript install and before `expo prebuild`, `tauri android init`, or (for `cargo`) `cargo
  metadata`. A failing command is `[prepare] prepare.run: <command> failed with exit <n> — read its
  output above, fix it, then run droidless run --from prepare` (exit 19). It needs `sh`, so it runs
  natively on Linux and macOS and in a container with `--docker`.
- **Neither is a way to give a build a secret.** droidless gives the tools it runs no secret, and
  `env:` refuses the names that would carry one.

`env:` refuses, with exit 10:

```text
[config] env in <file> names 1ST, which is not a variable name — use letters, digits and _, not starting with a digit
[config] env in <file> names JAVA_HOME, which droidless sets itself — remove it
[config] env in <file> names MAPS_API_KEY, which looks like a secret; droidless gives a build no secret — remove it
```

- A name is `[A-Za-z_][A-Za-z0-9_]*`.
- The names droidless sets are refused, without regard to case: `ANDROID_HOME`, `ANDROID_SDK_ROOT`,
  `ANDROID_NDK_HOME`, `NDK_HOME`, `JAVA_HOME`, `GRADLE_USER_HOME`, `PATH`, `HOME`, `CI`,
  `CARGO_HOME`, `RUSTUP_HOME`, `COREPACK_HOME`, `npm_config_cache` and anything that starts with
  `DROIDLESS_`.
- A name looks like a secret when one of its words, split on `_` and `-`, is `SECRET`, `PASSWORD`,
  `PASSWD`, `PASSPHRASE`, `TOKEN`, `COOKIE`, `KEY`, `KEYSTORE`, `CREDENTIAL`, `CREDENTIALS`,
  `PRIVATE` or `AUTH`. Whole words only: `KEYBOARD_LAYOUT` passes, `MAPS_API_KEY` does not. This is
  broader than the rest of droidless on purpose: a false alarm costs a rename, a miss puts a secret
  in every tool. `--docker` also refuses a name the `docker` program itself reads (`DOCKER_HOST`
  and the like): `[config] env names DOCKER_HOST, which the docker CLI reads — remove it from env,
  or leave out --docker`.

Where `env:` goes: the steps of `prepare` (the JavaScript install, each `prepare.run` command,
`expo prebuild`, `tauri android init`, `cargo metadata`), the Tauri CLI's `tauri android build`,
`cargo ndk`, and the Gradle wrapper of a `gradle`, `react-native` or `cargo` build; see
[React Native](react-native.md#no-secrets-and-what-a-build-script-reads) for why that matters.
droidless's own variables win over a name `env:` could collide with (it refuses those). In Docker the
container gets exactly these variables and droidless's own, never yours, each as `-e NAME` with its
value in the `docker` program's environment.

## The work copy

droidless never writes under `source`. It builds in a **work copy**, `<cache>/work/<name>`
(`~/.cache/droidless/work/<name>` on Linux and macOS; see [the cache](config.md)), and the project
is `<work>/<dir>`. `.droidless/build/` of an overlay's project is therefore in the work copy too.

`prepare` syncs the work copy from the source, and says what it did:

```text
Synced 212 files from /Users/me/code/shop into /Users/me/.cache/droidless/work/shop.overlay (3 removed).
```

The rules:

- **What is copied is what git tracks.** `git -C <source> ls-files` lists the files, and each is
  copied with its working-tree content, so an edit you have not committed is built. A file that is
  untracked (a new file you have not staged, or one `.gitignore` hides, such as a
  `google-services.json` kept out of git) is **not** copied: stage it, or have `prepare.run` make
  it. Nothing is read from outside the files git lists.
- **The source must be in a git checkout.** Otherwise `[prepare] <source> is not in a git checkout;
  droidless copies an overlay's tracked files — commit the app to git, or build it in place with
  droidless.yml` (exit 19).
- **A file is copied when it is absent, or its size, SHA-256 or executable bit differs.** The mode
  is `0755` when the source file is executable, else `0644`.
- **A file tracked but deleted from your working tree is skipped** with a line saying so, not an
  error: `<path> is tracked by git but deleted from <source>; droidless skipped it.`
- **A file that was synced last time and is no longer tracked is removed**, so a file you delete
  from the source disappears from the work copy on the next `prepare`.
- **Everything else in the work copy is kept**: `node_modules`, Cargo's `target/`, an Expo
  project's generated `android/`, Tauri's `src-tauri/gen/android`, `.droidless/build`. That is what
  makes the second `prepare` quick. So when the source starts to commit what was generated (an Expo
  app's `android/`, or `src-tauri/gen/android`), remove `<work>` once: the generated files the sync
  does not replace would stay beside the committed ones.
- **A tracked symlink to a file inside the source is copied as a file** holding the target's bytes
  (every link followed, executable bit from the target), so a repository whose `CLAUDE.md` links to
  `AGENTS.md` syncs. The copy is recorded in `.droidless/synced` like any file, so it is updated
  when the target changes and removed when the link is untracked. **A symlink that dangles, leads
  outside the source or to a directory, and a submodule, are refused**, because droidless copies
  files only: `[prepare] <path> in <source> is a symlink to a file outside the source; droidless
  copies files only — replace it with a file, or build in place` (exit 19; the cause reads "a
  symlink whose target does not exist", "a symlink to a directory, not a file" or "a symlink (or a
  submodule)" in the other cases). The work copy never holds a link, and the sync never follows
  one in it: it removes the link and copies the file afresh.
- **One work copy, one source.** The first sync records the canonical source in
  `<work>/.droidless/source`. Another overlay of the same file name pointing elsewhere is `[prepare]
  the work copy <work> was synced from <a>, not <b> — rename one overlay file, or remove <work>`
  (exit 19).
- **What was synced is recorded** in `<work>/.droidless/synced`, one path per line. Every tool
  droidless runs, and a container, can write that file, so each path in it is checked before droidless
  removes anything: a path that is absolute, holds `..` or leaves the work copy is `[prepare]
  <work>/.droidless/synced names <path>, outside the work copy — remove <work>` (exit 19).

`--dry-run` lists the sync (`Would sync from <source> into <work>.`) and the steps, and changes
nothing.

### One run at a time

`prepare`, `build` and `clean` of an overlay hold `<work>/.droidless/lock` while they run. Two runs of one
overlay at once would share the work copy, so the second is:

```text
[prepare] another droidless is using /Users/me/.cache/droidless/work/shop.overlay — wait for it, or remove /Users/me/.cache/droidless/work/shop.overlay/.droidless/lock
```

(exit 19). droidless removes the lock when the command ends in any way, and when it gets `SIGINT`
(Ctrl-C), `SIGTERM` or `SIGHUP`. **Only `SIGKILL`, or a power loss, leaves it**; the error says to
remove the file, and that is all it takes once no droidless is running.

A dry run takes no lock.

### Building

`build` of an overlay needs its work copy, and a finished `prepare` of the same type and mode (the
[type's page](build.md#prepare) says why): `[build] <project> does not exist yet; droidless prepare
makes the work copy — run droidless prepare --config <file>` (exit 12), or `[build] droidless
prepare has not finished for this <type> project — run droidless run --config <file> --from
prepare`. `run` does both stages in order. The hints of prepare, build and run that say to run
droidless again name `--config <file>`, and `--docker` when the command had it: followed in the
source without them, droidless would take the source for a project of its own. Other hints, and
the global `--project` and `--app`, are not repeated, so add them yourself.

[`clean`](build.md#clean) removes the project's `.droidless/build/` in the work copy. `clean --all`
empties droidless's cache, work copies included; they are made again by the next `prepare`.

## `play/` beside the overlay

The listing is not synced and not built: `play/` is the **overlay's own directory's** `play/`.
`store`, `release`, `provision`, `testing` and `upload`'s release notes read `<overlay's
directory>/play`, so a repository of overlays can keep each app's listing next to its overlay:

```text
releases/
  shop/
    shop.overlay.yml
    play/
      app.yml
      listings/…
```

Keep **each overlay in its own directory**. Two overlays in one directory share one `play/`, and
`store push` for one would send the other's listing. `store pull --config <overlay>` writes into that
`play/`, never into the source. The app is the overlay's `package:`, else `play/app.yml`'s, as for a
project ([which app](listing.md#which-app)).

## What is checked, and the exit codes

| Code | When |
|---|---|
| 10 | `config`: the overlay cannot be read or is not valid; a file name that cannot name a work copy; `source` is not a directory; `env:` names what it may not; `source` or `dir` in a `droidless.yml`. |
| 12 | `build`: the work copy or the prepare is missing, or ran in the other mode. |
| 19 | `prepare`: not in a git checkout; a symlink or submodule; another source; another droidless holds the work copy; a step failed. |
| 64 | `usage`: `--config` with `--project`, or with `run <dir>`. |
