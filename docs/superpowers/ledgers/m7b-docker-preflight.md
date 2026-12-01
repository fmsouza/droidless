# Pre-flight conflict scan: plan 7b (Docker), tasks 1 to 5

Plan: `docs/superpowers/plans/2026-12-01-m7b-docker.md` (255 lines: Decisions D1–D13, Global
Constraints, Review Focus, Tasks 1–5). M7a's decisions are cited as "M7a Dn" from
`docs/superpowers/plans/2026-12-01-m7a-build-sign.md`, and its Global Constraints hold. Spec:
`docs/superpowers/specs/2026-11-30-droidless-design.md`, binding, in particular "Build, check,
sign, upload" (L561–636: the stages, "The Android SDK is a sidecar", "Where a build runs"),
"Output, errors, exit codes" (L313–344) and the anti-goals (L53–66). The spec has no section
titled "Docker"; its Docker text is "Where a build runs" (L614–624), the command table (L232,
L236–237) and the `droidless.yml` example (L359). Branch `m7/build-sign` at `1e6759f`, read
2026-12-01, the code as M7a's final fix wave left it. Nothing in the plan or the code was changed.

Checked against the code (every function, type, signature, path and helper the plan says it takes
from M7a or M1–M5):
`crates/droidless-core/src/{process,os,versions,fs}.rs`; `crates/droidless-sys/src/{lib,unix}.rs`,
`cleanup/unix.rs`; `crates/droidless-sdk/src/{lib,places,build_host,install,needs,sdk,jdk}.rs` and
`Cargo.toml`; `crates/droidless-build/src/{lib,stages,gradle}.rs` and `Cargo.toml`;
`crates/droidless-sign/src/{lib,key,jarsigner,keytool,keystore}.rs`, `support_test.rs` and
`Cargo.toml`; `crates/droidless-artifact/src/{certificate,extract}.rs`;
`crates/droidless-manifest/src/project.rs`; `crates/droidless-cli/src/{context,cli,registry,home_test}.rs`,
`cli_test.rs`, `commands/{setup,build,sign,run,clean,signing}.rs`;
`crates/droidless-testkit/src/{process,trees,bundle}.rs`; `.github/workflows/ci.yml`; `lanekeep.json`,
`lanekeep/rules/{test-naming,secret-fields,approved-dependencies}.rule.ts`; `committed.toml`; the
workspace `Cargo.toml`; `versions.env`; `AGENTS.md`; `docs/superpowers/program.md`; the M7a ledgers
`m7a-build-sign.md`, `m7a-build-sign-final-review.md`, `m7a-build-sign-final-rereview.md`, and
`m7b-docker.md`.

Checked mechanically over the plan text:
- every test name (27) against lanekeep `test-naming` (shape, at most 90 characters, banned whole
  conditions): **all 27 pass**, the longest 87 characters
  (`run_docker_builds_and_signs_in_containers_and_uploads_from_the_host_when_given_no_range`); the
  nine names this scan proposes also pass;
- every commit subject (5, and the 2 this scan proposes) through `committed --commit-file -`: all
  pass, the longest 62 characters; a malformed subject was refused, so the tool was live;
- every error the plan writes out (6) against golden rule 8: each has exactly one ` — `;
- every option the plan adds (`--docker`, `--image-only`) against `cli_test.rs`'s forbidden words:
  none forbidden;
- `lanekeep check --format agent` on `1e6759f`: no violations (the baseline the tasks start from);
- the action pins the `image` job would reuse, with `gh api repos/<owner>/<repo>/tags`:
  `actions/checkout` v7.0.1 `3d3c42e5…`, `Swatinem/rust-cache` v2.9.3 `d1527c8f…`,
  `actions/setup-java` v6.3.0 `d1374f8a…` match `ci.yml`. No new action is needed; if
  `docker/setup-buildx-action` is wanted, its v4.4.1 is `f87e5991a6d7451dcb8d9637bfbc97413f497069`.

Checked against the owner's rules: no licence accepted for the owner (D6, D7, Task 2's tests, F3);
no sign-in anywhere (D1's digest read is anonymous); no real `sdkmanager` or real
`setup --docker --download` outside the owner's F3; no test reaches the network or a real
`docker` outside `#[ignore]` (section 8).

Not checked: anything that needs the network, a running Docker or another machine (section 7).

## 1. Pairs of tasks that share a file or an interface

| Pair | Shared | Agree? |
|---|---|---|
| 1 ↔ 2 | `SetupArgs` in `cli.rs`, `commands/setup.rs`: Task 1 adds `--docker --image-only` (L88–89, CI needs it), Task 2 lists `cli.rs (SetupArgs.docker, image_only)` (L119–120) | No: both claim the fields; Task 1's Files omit `cli.rs` (finding 5) |
| 1 ↔ 2 | `Docker`, `ensure_image`, `Docker::command` used by `read_pack`, `fill_pack`, `copy_into_pack` | Yes; `read_pack` must not create the volume or build the image (finding 10) |
| 1 ↔ 3 | `Docker`, `image_tag`, `ensure_image`'s tag as `BuildContainer.image` | Yes; the tag goes stale at version 0.0.0 (finding 12) |
| 1 ↔ 4 | `ensure_image` for the sign container; `clean --all` removes `droidless:*-jdk*` | No: D10's `image:` reaches the sign container (finding 3); `docker image rm` takes no wildcard (finding 11) |
| 1 ↔ 5 | D3's promise, the CI job, F1–F2 | Yes |
| 2 ↔ 3 | `PACK_VOLUME`, `PACK_PATH`, `require_pack(…, &Needs)` before the build container | Yes; `missing` takes an `Installed` the manifest must be turned into (finding 13) |
| 2 ↔ 4 | `clean --all` asks again "when a pack exists" | No function says whether a pack exists without creating it (finding 10) |
| 3 ↔ 4 | `crates/droidless-build/src/container.rs` and `container_test.rs`; `BuildStageArgs`/`SignArgs` literals in `run.rs:110`, `run.rs:124` | Task 3 omits `run.rs`, whose literal stops compiling (finding 6) |
| 3 ↔ M7a | `build_stage` (`build.rs:136`), `require_native_build_host` (`build.rs:140`), `build_tools` (`build.rs:108`), `check_local_properties` (`sdk.rs:135`) | Mostly: the Docker branch must come before `build.rs:140`; `check_local_properties` needs a host `Sdk` the Docker path lacks (finding 18) |
| 4 ↔ M7a | `sign_stage` (`sign.rs:31`), `resolve_upload_key` (`key.rs:43`), `sigalg` (`jarsigner.rs:29`), `Certificate::from_pem` (`certificate.rs:66`), `run_tool`/`failed` (`lib.rs:54`, `lib.rs:78`) | No: no `keyAlgorithm` reaches `UploadKey` (finding 1); the withholding is crate-private (finding 2) |
| 4 ↔ M7a | `run.rs` `pipeline` (`:42`), its D11 refusals (`:45–55`), `planned` (`:144`, `:155`, `:173`) | Partly: Task 4 covers the real run, not `planned` (finding 15) |
| 2 ↔ M7a | `setup.rs` `download` (`:187`), `tools_download` (`install.rs:43`), `fetch` (`install.rs:111`), `extract_zip` (`extract.rs:49`), `Licences` (`install.rs:196`), `accept_licence` (`context.rs:200`), `licence_needed` | Yes, with the platform and order of finding 27 and the `pack-tools` reuse of finding 13 |
| 0 (proposed) ↔ 4 | `crates/droidless-sign/src/lib.rs` `tool` (C2's scrub) and the exports of finding 2 | Yes if 0 lands first |
| 4 ↔ 5 | `docs/security.md`, `docs/docker.md`: what each container gets, C3's line | Yes |

## 2. Each task against itself

| Task | Agrees with itself? |
|---|---|
| 1 | Mostly. Files omit `cli.rs` for `--docker --image-only` (finding 5); `Docker { runner }` built from `&dyn ProcessRunner` needs a lifetime (note 24); `image_base`'s test belongs in `versions_test.rs` (note 25); the CI job proves one of the two pinned bases (finding 17). |
| 2 | No. `fill_pack` returns one `Command` while D6 runs two containers; `created_at` has no `Clock`; `PackSource` is never defined; `PackManifest` derives no `Debug`; a second fill trips `extract_zip`'s "dest must not exist"; `read_pack`'s `docker run -v droidless-sdk:…` creates the volume, so `setup --docker` alone changes something (findings 10, 13). |
| 3 | No. `run.rs:110` builds a `BuildStageArgs` literal Task 3 does not list (finding 6); no seam gives the group id, and the Linux/macOS tests test an `Option` rather than the platform (finding 7); `/gradle` is not writable under `--user` (finding 8); M7a's `check_local_properties` cannot serve D9 (finding 18). |
| 4 | No. The sigalg source does not exist (finding 1); the M7a withholding and read-back checks are private (finding 2); D10's `image:` gets the key (finding 3); no `--user` on Linux (finding 9); the dry-run paths still need a host JDK (finding 15); the Docker test's helper is `pub(crate)` in another crate (finding 16); `clean --all` fails without Docker (finding 11). |
| 5 | Mostly. `docs/systems.md`, which the spec names (L623–624), does not exist and is not in Files; `docs/setup.md:232–233` says "`--docker` is for a later milestone" (note 29). |

## 3. Conflicts (task against task, Global Constraints, spec, or code)

Findings 1, 3, 5, 6, 12, 18 and 33. In short: Task 4's sigalg source against `UploadKey` and against
the M7a ledger's own ruling (`m7a-build-sign.md` L11); D10's "the user's own image" against the
anti-goal of a secret leaving droidless's control; Tasks 1 and 2 against each other on `SetupArgs`;
Task 3's new field against `run.rs`; D10's tag against the workspace version `0.0.0`; D9 against
M7a's `check_local_properties`; D10 against the spec's example `image: droidless:latest`.

## 4. What a reviewer would treat as a defect

Findings 1, 2, 3, 8, 10 and 11: a parameter that cannot be filled for an environment key (1), a
failed container's output quoted without the M7a withholding (2), a repository-chosen image given
the upload key (3), every Linux Docker build failing on `GRADLE_USER_HOME` (8), `setup --docker`
creating a volume while "changing nothing" (10), `clean --all` exiting 2 on every machine without
Docker (11).

## 5. Spot-check of what the plan consumes from the code

Present and matching:
- `Command::{new, arg, env, env_policy, streams, scrub, timeout, secret_env, stdin_bytes,
  stdin_secret}` (`process.rs:92–169`). **`stdin_secret` exists** (`:166`) beside M7a's
  `secret_env` (`:151`) and `stdin_bytes` (`:159`); D11's stdin is `stdin_secret`, D6's `y\n` × 64 is
  `stdin_bytes`, as on the host (`install.rs:224–226`).
- `EnvPolicy::Only(Vec<String>)` (`process.rs:22`): only the named parent variables (a trailing
  `*` is a prefix), still minus every `DROIDLESS_*` and scrubbed name, plus
  `DROIDLESS_NO_SECRET_STORE=1` (`:345–355`). So the `docker` CLI child never sees a custom
  `signing.uploadKey` name such as `MY_KEY` (C2 does not reach M7b's children).
- `Streams::{Captured, Inherited, Null, Stderr}` (`process.rs:31–42`); `run` takes `Captured`,
  `Inherited` and `Stderr`; stdin bytes switch stdin to a pipe whatever the streams (`:407–411`); an
  `Inherited` child skips `pre_spawn`, so `docker run -t` stays in the terminal's foreground group
  (`:415–420`).
- `ProcessRunner`, `SystemProcessRunner`, `child_env`; the signal cleanup sends SIGTERM to watched
  groups (`cleanup/unix.rs:60`), a timeout SIGKILLs (`unix.rs:140`).
- `Platform { os: Os, arch: Arch }` and `Arch::{X86_64, Aarch64}` (`os.rs:26–36`); `SdkPins` and
  `sdk_pins()` (`versions.rs:48`, `:71`).
- `Seams.platform` and `Seams.sdk_pins` (`context.rs:59–61`, real `:93–94`); `Seams.user_id`
  (`:45`, real `droidless_sys::user_id()` `:86`). `Home::seams()` gives Linux x86-64 and
  `tools_pins` (`home_test.rs:305–309`); `Home::with_runner` (`:98`), `with_env` (`:104`),
  `with_tools` (`:117`), `run_seams` (`:329`).
- testkit: `ScriptedProcessRunner::{new, then, then_doing, ran, killed}` (`process.rs:41–83`),
  `tools_zip()` and `tools_pins()` (`trees.rs:49`, `:65`), `fake_sdk`, `x509_certificate`,
  `BundleFixture::signed`.
- `require_native_build_host(Platform)` (`build_host.rs:8`), refusing Windows and Linux aarch64;
  `run` refuses Windows whatever the range and Linux aarch64 only when the range builds
  (`run.rs:45–55`); `build`, `sign`, `run`, `setup`, `clean` are `MayAsk`
  (`registry.rs:73,75,77,79,91`).
- `BuildDir` refuses a symlinked `.droidless` or `.droidless/build` (`stages.rs:153–163`);
  `begin` removes the stage, its `.partial` and every later stage (`:174–196`); `input` checks the
  predecessor's SHA-256 (`:241–288`).
- droidless-sign withholds a failed tool's output when a password could show through it, or is
  shorter than 16 bytes (`lib.rs:78–131`).
- `resolve_upload_key` ignores `DROIDLESS_UPLOAD_KEY_PASSWORD` for an entry carrying
  `certificateSha256` (`key.rs:64–83`).
- `sigalg(&KeyAlgorithm)` is public (`jarsigner.rs:29`); `Certificate::from_pem` reads the first
  PEM block out of surrounding text (`certificate.rs:66–83`), so `jarsigner`'s own lines on the
  same stdout do not disturb it.
- `ProjectFile.jdk: Option<u32>` and `image: Option<String>` (`project.rs:24–25`); `Needs`,
  `Installed`, `missing` (`needs.rs:8`, `:20`, `:141`); `local_properties_sdk` (`sdk.rs:115`);
  `Licences::{AtTerminal, AcceptedByFlag}` (`install.rs:196`).
- `BuildStageArgs`, `SignArgs`, `RunArgs`, `SetupArgs`, `CleanArgs` (`cli.rs:1251`, `:1275`,
  `:1305`, `:1082`, `:1294`); `--docker` is not yet anywhere.

Missing or different:
- `UploadKey` (`key.rs:20–29`) has no algorithm and no store fields; `resolve_upload_key` drops the
  `Entry` after reading `alias` (`key.rs:84–87`); the `keyAlgorithm` field is written by
  `signing upload-key create/import` as `rsa`/`ec`/an OID through the private
  `commands/signing.rs:713` `algorithm`, which nothing reads back (finding 1).
- `run_tool`, `failed` and `tool` are `pub(crate)` (`lib.rs:39`, `:54`, `:78`); `sign_and_check`
  is private (`jarsigner.rs:92`) (finding 2).
- No `droidless_sys::group_id` and no `Seams.group_id` (finding 7).
- `real_java_home` is `pub(crate)` in `crates/droidless-sign/src/support_test.rs:94` (finding 16).
- `tools_download` refuses the host itself (`install.rs:43–44` calls `require_native_build_host`)
  (note 27); `extract_zip`'s destination must not exist (`extract.rs:41`, `:64–68`) (finding 13).
- `check_local_properties(project, &Sdk)` needs a host SDK and its fix says `pass --sdk <a>`
  (`sdk.rs:135`) (finding 18).
- The workspace version is `0.0.0` (`Cargo.toml:6`) (finding 12).
- `droidless-sdk` has no `serde`/`serde_json`, `droidless-build` no `droidless-sign`
  (`Cargo.toml`s) (note 29).
- `docs/systems.md` does not exist (note 29).

## 6. C1, C2 and C3

| Item | Placement |
|---|---|
| C1 `upload` registered `Never` (`registry.rs:76`) | **New Task 0, part 0.1** (finding 19) |
| C2 a custom `signing.uploadKey` name reaches `keytool`, `jarsigner`, `sdkmanager`, `java_home` (`lib.rs:39–50`, `install.rs:214–218`, `jdk.rs:127–130`, all `EnvPolicy::Tool` with no scrub) | **New Task 0, part 0.2** (finding 20); M7b's own `docker` children are immune through `EnvPolicy::Only` |
| C3 a committed `.droidless/build/check/` signed by `sign` | **Code fix ruled out** for M7b (note 37); **D11's mount hardened in Task 4** (finding 14), because D11 makes it slightly worse; a line in Task 5's `docs/security.md` and `docs/docker.md` |

## 7. Steps this environment cannot supply

- **E1.** The `linux/amd64` digests of `eclipse-temurin:17-jdk-noble` and `:21-jdk-noble` (D1):
  Task 1's implementer, an anonymous Docker Hub read (`docker buildx imagetools inspect` or
  `skopeo inspect --raw`; both are on this machine), no sign-in.
- **E2.** Whether the Ubuntu noble base holds a file or directory D3(b) bans (a `platforms`
  directory somewhere, for one): only CI's `image` job tells. If it does, the scan is narrowed by
  path, never by dropping a name.
- **E3.** Whether colima's default mounts make `<cache>`, the project and `.droidless/build/sign.partial`
  writable in a container, and whether its VM emulates amd64 out of the box: the owner's F3–F5.
- **E4.** A Linux host's `--user` mapping, rootless Docker and Podman (F's "Not checked", plan
  L241): no runner in the plan runs Docker builds on Linux.
- **E5.** Whether AGP writes into the read-only pack (D5): F4.
- **E6.** Any real `sdkmanager` in a container and any `setup --docker --download`: only the owner,
  F3.
- **E7.** Docker Hub's anonymous pull limits on GitHub's runners: a flaky `image` job, not a
  decision.

## 8. Owner-only actions, and CI's `image` job

Nothing in the plan makes an implementer or CI accept a licence, sign in, run `sdkmanager` or run
`setup --docker --download` for real: D6–D7's tests use the scripted runner, `ScriptedTransport`,
`tools_zip()` and `Home`'s pins (Global Constraints L45–51); F3 is the owner's. The Docker test
(`#[ignore]`, `DROIDLESS_TEST_DOCKER=1`) makes a throwaway key with the real `keytool` and needs no
SDK. D1's digest read is anonymous.

**The `image` job can run on GitHub's `ubuntu-24.04` with no owner decision.** It builds
`eclipse-temurin:<n>-jdk-noble` plus a Dockerfile with nothing in it, and scans it. My reading of
the terms:
- An anonymous pull from Docker Hub is a read under Docker's service terms and accepts no
  agreement for the owner; the owner already allows Docker Hub reads without sign-in.
- The image's contents are open source: the Temurin JDK is GPLv2 with the Classpath Exception, the
  Dockerfiles are Apache-2.0, and the Ubuntu packages carry their own free licences. None asks for
  acceptance; their duties bind redistribution, and M7 publishes no image (D2).
- Nothing of Google's is involved: the job never touches the runner's preinstalled Android SDK, so
  D33's question does not arise. This holds only if `--image-only` returns before `setup`'s native
  report (finding 5). `EnvPolicy::Only` keeps `ANDROID_HOME` from the `docker` CLI, and
  `docker build -` sends no build context.

The job may join `ci`'s `needs`, as the plan says.

## Proposed rulings

Severity counts: **3 blocking, 18 should fix, 21 notes.**

1. **Blocking.** Task 4 (L192 "sigalg from M7a's droidless_sign::sigalg"; L195–196 "reads the
   key's algorithm from the store entry's `keyAlgorithm` field").
   - **The code:** `UploadKey` (`key.rs:20–29`) carries no algorithm and no fields, and
     `resolve_upload_key` drops the store `Entry` (`key.rs:84–87`).
   - **Keys with no field at all:** a key from `DROIDLESS_UPLOAD_KEYSTORE(_FILE)` (CI's path,
     `ci.yml`'s `sample` job), and a raw keystore put in with `secrets import`.
   - **No way back:** the `rsa`/`ec` strings are written by a private function in the cli
     (`signing.rs:713`) that nothing parses back.
   - **Already ruled, not applied:** the M7a ledger ruled on this (`m7a-build-sign.md` L11: the
     script reads the algorithm itself "when the host passes none"), but the plan was not updated.

   **Ruling:** the sign script always chooses the sigalg itself.
   - It runs `keytool -list -v -J-Duser.language=en -alias "$1"` on `/tmp/k.p12` and maps an `RSA`
     public key to `SHA256withRSA` and `EC` to `SHA256withECDSA`.
   - Any other algorithm exits 3, which the host maps to `sigalg`'s own `[sign]` text.
   - It prints the choice on a marked line (`droidless-sigalg: …`), and the host checks it equals
     `sigalg(&Certificate::from_pem(stdout)?.key_algorithm)`.
   - `sign_container_command` drops its `sigalg` parameter, and Task 4's text drops the
     `keyAlgorithm` field.
   - Tests: `sign_container_picks_ecdsa_when_the_upload_key_is_an_ec_key` (scripted) and the RSA
     case in the Docker test.

   — The script is the one place that sees every key kind, and the host has no JDK. — Cost: one
   `case` in `SIGN_SCRIPT` and one test. If the controller prefers it, two container runs (print
   the certificate, then sign) avoid shell text parsing at one more container start.
2. **Blocking (security).** Task 4 builds the sign container in `droidless-build`, while the M7a
   fix wave's guarantee lives in `droidless-sign`:
   - **The guarantee:** a failed tool's output is withheld when a password could show through it
     (`lib.rs:78–131`).
   - **Where it lives:** in `pub(crate)` `run_tool`/`failed` (`lib.rs:54`, `:78`).
   - **The host-side checks:** the signed-input refusal and the read-back of the signer
     (`jarsigner.rs:51–92`) are private too.
   - **The risk:** an implementer must write new quoting of the container's captured stdout and
     stderr, where `jarsigner` prints its errors, or skip the checks.

   **Ruling:** `droidless-sign` exports two functions.
   - `tool_failed(name, &Output, passwords, fix) -> Error`: today's `failed`.
   - `check_signed(output, &Certificate) -> Result<Signed>`: the read-back half of
     `sign_and_check`, deleting `output` on failure.

   Task 4 refuses a signed input with `read_bundle` before the container, maps every non-zero
   container exit through `tool_failed` with the key's passwords, and then calls `check_signed`.
   Files add `crates/droidless-sign/src/{lib,jarsigner}.rs` and `crates/droidless-build/Cargo.toml`
   (`droidless-sign`, within M7a GC's ceiling). Test:
   `sign_container_failure_withholds_its_output_when_it_could_show_the_password`.

   — The anti-goal "a secret … in an error" and M7a's fix hold in both paths. — Cost: two exports,
   one test.
3. **Blocking (security).** D10 (L38) lets `droidless.yml`'s `image:` name "the user's own image",
   and D11 (L39) runs the sign container from `<image>`.
   - **Who chooses the image:** `droidless.yml` is the repository's file, so a cloned repository
     chooses the image that receives the keystore and both passwords on stdin and writes `/out`.
   - **Option injection:** the value is not validated, so an `image:` beginning with `-` injects a
     `docker run` option, for example a later `--network=host` that overrides `--network none`.
   - **Against native mode:** a native `sign` uses the user's own JDK, never one the repository
     names.

   **Ruling:**
   - The sign container always runs droidless's own image (`ensure_image(None, major, …)`).
   - `image:` serves only the build container, and must match
     `^[a-z0-9][a-z0-9._/:@-]*$` (no leading `-`), else
     `[config] image in droidless.yml is not a docker image name — fix image` (10).
   - Test: `sign_docker_uses_droidless_image_when_droidless_yml_names_another_image`.
   - `docs/docker.md` says so.

   — Spec anti-goals L54 and L62: the key never goes where droidless did not choose. — Cost: a user
   who wants a custom signing image cannot have one.
4. **Should fix (security).** D9's `EnvPolicy::Only` (L37) passes `DOCKER_HOST` and
   `DOCKER_CONTEXT`, and D11 sends the keystore to "the container". With a `tcp://` daemon it
   crosses the network in clear, and with `ssh://` it lands on another machine. The promise "never
   written to the host's disk" then says nothing. **Ruling:**
   - Before the sign container, `docker context inspect --format '{{.Endpoints.docker.Host}}'`
     (with `DOCKER_HOST` honoured by the CLI) must be `unix://…`.
   - Otherwise:
     `[sign] the docker daemon at <host> is not on this machine; droidless sends the upload key only to a local daemon — use a local docker context, or sign without --docker`
     (14).
   - Test: `sign_docker_is_exit_14_when_the_docker_daemon_is_not_on_this_machine`.

   — Docker Desktop and colima both use unix sockets. — Cost: one command and one test.
5. **Should fix.** Task 1 (L85–89) adds `setup --docker --image-only` for CI's job but lists no
   `cli.rs`; Task 2 (L119–120) claims `SetupArgs.docker` and `image_only`. **Ruling:**
   - Task 1 adds both fields: `--image-only` `requires = "docker"` and conflicts with `--download`
     and `--sdk`.
   - Task 1 also adds the `--image-only` branch at the top of `setup` (`setup.rs:33–39`), before
     `report`, which would otherwise run `java_home` and list the runner's preinstalled SDK.
   - Task 2 adds the rest. Test:
     `setup_docker_image_only_builds_the_image_and_stops_when_none_exists`.

   — CI's job needs the flag in Task 1. — Cost: none.
6. **Should fix.** Task 3 (L154–156) adds `BuildStageArgs.docker`, but `run.rs:110` builds a
   `BuildStageArgs` literal and `run.rs` is not in Task 3's Files, so the crate stops compiling.
   **Ruling:** Task 3 adds `run.rs` with `docker: false`, and Task 4 sets it from `RunArgs.docker`
   (`run.rs:124`'s `SignArgs` likewise). — Cost: none.
7. **Should fix.** Task 3 (L167–168, L175) takes "`uid:gid` from `droidless_sys::user_id` and a new
   `group_id` on Linux only".
   - **The seams:** `Seams` has `user_id` (`context.rs:45`) but no group id, so a test would read
     the real gid.
   - **The tests:** `build_container_runs_as_the_user_when_on_linux` and `…_when_on_macos` in
     `container_test.rs` can only test an `Option`; the platform decision has no test.

   **Ruling:**
   - `droidless_sys::group_id()` (`getgid`; 0 on Windows) and `Seams.group_id` (real: that call;
     `Home`: a fixed id).
   - `build.rs` decides `user` from `context.seams.platform.os == Os::Linux`.
   - Both tests move to `build_test.rs` through `run_seams` with Linux and macOS platforms.

   — Golden rule 7: no real process facts in tests. — Cost: one seam field.
8. **Should fix.** D2/D9 (L30, L37): the Dockerfile makes no `/gradle`, so a new named volume
   `droidless-gradle` is `root:root 0755`. Under D9's `--user <uid>:<gid>` on Linux, Gradle cannot
   write `GRADLE_USER_HOME`, and every Linux Docker build fails before AGP runs. Under rootless
   Docker or Podman, `--user` maps to a subordinate uid and leaves files the user cannot remove.
   **Ruling:**
   - The Dockerfile gains `RUN mkdir -m 1777 /gradle`. Docker copies an image directory's mode into
     a new named volume, and D3's word test is unaffected; D2 reads "nothing but the base and an
     empty `/gradle`".
   - `--user` is skipped when `docker info --format '{{.SecurityOptions}}'` names `rootless`.

   — Review Focus 5 exists for Linux hosts, which nothing in F checks (L241). — Cost: one
   Dockerfile line, one `docker info`.
9. **Should fix.** D11 (L39) has no `--user`. On a Linux host, `/out/app.aab` lands root-owned in
   `<project>/.droidless/build/sign/`, which Review Focus 5 names as a defect for the build
   container only. **Ruling:** the sign container takes the same `--user` rule as the build
   container (`--tmpfs /tmp:…,mode=1777` already lets that user write). — Cost: none.
10. **Should fix.** Task 2's `read_pack` (L128, `docker run … cat …`) and D5. **The problem:**
    `docker run -v droidless-sdk:…` creates the volume when it is absent. So:
    - `setup --docker` alone (L135, test L147 "without changing anything") creates an empty pack;
    - through `ensure_image` it also builds the image;
    - `require_pack` creates the pack it reports missing;
    - nothing answers Task 4's "when a pack exists".

    **Ruling:**
    - Task 2 produces `pack_exists(docker) -> Result<bool>` (`docker volume inspect droidless-sdk`;
      exit 1 means absent), which `read_pack`, `require_pack` and `clean --all` call first.
    - A volume with no `droidless-pack.json` (an interrupted fill) is
      `[run] the SDK pack has no manifest — run droidless setup --docker --download again` (2).
    - `setup --docker` alone never builds or pulls: with no image it reports the pack as present
      and unread.
    - The test asserts the only commands run are `docker version`, `docker image inspect` and
      `docker volume inspect`.

    — Cost: one function.
11. **Should fix.** D13 (L41) makes `clean --all` remove Docker objects, but on a machine with no
    Docker (every native user) `Docker::require` is exit 2, and `docker image rm` takes no wildcard
    (`droidless:*-jdk*`). **Ruling:**
    - `clean --all` asks `docker version` and, when it fails, skips images and volumes with a line
      saying so (JSON `docker: false`).
    - Images come from `docker image ls --filter reference='droidless:*' --format '{{.Repository}}:{{.Tag}}'`.
    - `--dry-run` lists them.
    - Test: `clean_all_removes_the_cache_and_skips_docker_when_docker_is_not_running`.

    — Cost: one branch, one test.
12. **Should fix.** D10's tag `droidless:<version>-jdk<major>` (L38) is built only when absent, and
    the workspace version is `0.0.0` (`Cargo.toml:6`). A Dockerfile or base-pin change is never
    built during development or acceptance, and any local image with that tag is trusted for D3's
    promise. **Ruling:**
    - The tag gains `-<12 hex of SHA-256(Dockerfile ‖ base pin)>`.
    - The Dockerfile takes `ARG RECIPE` into `LABEL io.github.fmsouza.droidless.recipe=${RECIPE}`,
      which `ensure_image` checks with `docker image inspect --format`.
    - D10 says the suffix narrows the spec's `droidless:<version>` (L617).

    — Cost: one hash.
13. **Should fix.** Task 2's own gaps (L124–133):
    - **One command, two containers:** `fill_pack -> Result<Command>` returns one command, though
      D6 runs two containers.
    - **No clock:** `created_at` has no `Clock` (golden rule 7) in `fill_pack` or `copy_into_pack`.
    - **Undefined and underived types:** `PackSource` is used but never defined; `PackManifest`
      derives no `Debug` (M7a GC).
    - **A second fill fails:** `<cache>/pack-tools` trips `extract_zip`'s "dest must not exist"
      (`extract.rs:41`, `:64–68`) on a second fill.
    - **Gate (a) always asked:** D6 downloads even when the pack has `cmdline-tools/latest`, where
      the host path skips gate (a) (`setup.rs:219`, `:274`).
    - **A relative path:** D7's `<path>` given relative becomes a named volume (`-v name:/from`),
      so Docker copies an empty volume.
    - **No conversion:** `missing` needs an `Installed` (`needs.rs:141`), which the manifest's ids
      must be turned into.

    **Ruling:**
    - `fill_pack` returns the install command, and `write_pack_manifest(docker, image, &PackManifest)`
      is a separate function.
    - `created_at` is passed in from `rfc3339(context.seams.clock.now())`.
    - `enum PackSource { Download, Copy }` with `Debug` on both types.
    - `<cache>/pack-tools` is removed before extraction.
    - Gate (a) and the download are skipped when the manifest lists the tools.
    - D7's path goes through `fs::canonicalize`.
    - `Installed::from_ids(&[String])`.

    — Cost: none.
14. **Should fix (C3).** D11 mounts `<project>/.droidless/build/check:/in:ro` (L39).
    - **The symlink gap:** `BuildDir` refuses a symlinked `.droidless` or `.droidless/build`
      (`stages.rs:153–163`), not a symlinked `check`, and Docker's bind mount follows a link to
      wherever it points.
    - **The race:** the container reads `/in/app.aab` after the host hashed it (`stages.rs:284`),
      so the bytes signed need not be the bytes hashed.

    **Ruling:**
    - The host copies the hashed input with `fs::copy` into `sign.partial/unsigned.aab` and
      re-hashes the copy.
    - Only `sign.partial` is mounted (at `/out`); the script reads `/out/unsigned.aab` and writes
      `/out/app.aab`.
    - The host removes `unsigned.aab` before `finish`. No `/in` mount.

    — The container then signs exactly what the stage chain vouches for, read through droidless's
    fs. — Cost: one copy of the bundle.
15. **Should fix.** `--dry-run` in Docker mode. `run`'s `planned` calls
    `require_native_build_host`, `build_tools` and `jdk()` for Build and Sign (`run.rs:155–190`);
    `build --dry-run` (`build.rs:136–198`) and `sign --dry-run` (`sign.rs:46–65`) need a host SDK or
    JDK. Docker mode has neither, so `--dry-run` fails where the run works, and no rule or test
    covers it. **Ruling:**
    - Tasks 3 and 4 give each dry-run a Docker arm: Docker found, image present or to be built, the
      pack's packages against the needs, the key located (never read).
    - Test: `run_docker_dry_run_needs_no_host_jdk_when_docker_and_a_pack_exist`.

    — Cost: three branches, one test.
16. **Should fix.** Task 4's Docker test (L209–212) uses "M7a Task 10's real-JDK tests"' helper.
    `real_java_home` is `pub(crate)` in `crates/droidless-sign/src/support_test.rs:94`, which
    `droidless-build` cannot reach, and nothing sets `DROIDLESS_TEST_DOCKER=1`, so the test never
    runs. **Ruling:**
    - `container_test.rs` gets its own helper reading `DROIDLESS_TEST_DOCKER` and `JAVA_HOME`
      through `Env::from_process`.
    - CI's `image` job adds `actions/setup-java@d1374f8ac74474200d16ef8ecee22c7ae7a51880 # v6.3.0`
      (Temurin 17) and runs
      `DROIDLESS_TEST_DOCKER=1 cargo nextest run -p droidless-build --locked --run-ignored only`.

    — A throwaway key and no SDK, so no owner decision. — Cost: two CI steps.
17. **Should fix.** D1 pins two bases (17, 21), but D3(b)'s job builds the default one (L110–111),
    so the promise is proven for half the images. **Ruling:** the job builds and scans both, the
    second through a scratch `--project` whose `droidless.yml` says `jdk: 21`. — Cost: one step.
18. **Should fix.** D9 (L37): "`local.properties` naming an SDK is refused as on the host".
    - **No function fits:** M7a's `check_local_properties(project, &Sdk)` (`sdk.rs:135`) compares
      with a host SDK the Docker path does not have.
    - **The wrong fix:** its fix says "pass --sdk <a>".
    - **Most users hit it:** Android Studio writes `sdk.dir` whenever it opens a project, so most
      Studio users meet this on their first `run --docker`.

    **Ruling:**
    - Task 3 adds a Docker refusal built on `local_properties_sdk` (`sdk.rs:115`):
      `[sdk] local.properties names the SDK <a>; the container uses the SDK pack — remove sdk.dir from local.properties (Android Studio writes it again when it opens the project)`
      (11).
    - The spec (L605–607) binds, so droidless does not overlay the file.
    - If the controller wants overlaying, mounting a container-only `local.properties` naming
      `/opt/android-sdk` would leave the user's file untouched; that is a spec question for the
      owner.

    — Cost: Studio users remove a line.
19. **Should fix (C1).** `registry.rs:76` `("upload", Prompts::Never)`. A locked vault ends in
    `[run] upload is registered as never prompting — report this as a bug` (`context.rs:579–588`).
    **Ruling:** a new Task 0 part 0.1.
    - `upload` becomes `MayAsk`.
    - Test: `upload_asks_for_the_vault_passphrase_when_the_vault_is_locked`.
    - Commit: `fix(cli): ask for the vault passphrase in upload` (48 characters, `committed` passes).

    — It is M5's command, unrelated to Docker; `build`, `sign`, `run` moved for the same reason
    (M7a final review, L84). — Cost: one task part.
20. **Should fix (C2).** The custom `signing.uploadKey` name and `<name>_PASSWORD` reach
    `keytool`/`jarsigner` (`lib.rs:39–50`), `sdkmanager` (`install.rs:214–218`) and `java_home`
    (`jdk.rs:127–130`), all `EnvPolicy::Tool` with no scrub. **Ruling:** a new Task 0 part 0.2.
    - `droidless_sign::tool` takes the scrub names; `UploadKey` gains `entry` and every
      create/import/certificate/sign path passes it.
    - `droidless_sdk::sdkmanager` and `require_jdk` take `scrub: &[String]` (on `Places`).
    - Test, asserted through `child_env` with `MY_KEY` set:
      `jdk_tools_never_see_a_custom_upload_key_name_when_it_is_exported`.
    - Commit: `fix(sign): keep a custom upload key name from the jdk tools` (59 characters,
      passes).
    - M7b's `docker` children need nothing: `EnvPolicy::Only` passes only D9's names
      (`process.rs:345–348`), which a Task 3 test asserts the same way.

    — Cost: one parameter through four public functions (`m7a-build-sign.md` L186).
21. **Should fix.** `ToolFlags` (`--sdk`, `--jdk`; `cli.rs:1365`) flattens into `BuildStageArgs`,
    `SignArgs` and `RunArgs`:
    - under `--docker`, `--jdk` means nothing;
    - on `setup`, `--sdk` means "copy into the pack" (D7) with `--docker` and "record `sdk.path`"
      (M7a D39) without it.

    **Ruling:** with clap `conflicts_with`:
    - `--docker` conflicts with `--jdk` everywhere, and with `--sdk` on `build`, `sign` and `run`;
    - `setup --docker --sdk` and `--docker --download` exclude each other;
    - `--image-only` excludes both.

    — Cost: attributes.
22. **Note.** D12 refuses Windows "as M7a D11", whose text names building, but a native `sign`
    works on Windows (M7a D11). **Ruling:** every `--docker` on Windows is
    `[run] --docker runs on Linux and macOS — run droidless in WSL, or leave out --docker` (2).
23. **Note.** The sign container is reached only through the `docker` CLI. A timeout SIGKILLs the
    CLI (`unix.rs:140`) and the container runs on, with the key in its tmpfs, until `jarsigner`
    ends. **Ruling:** the container is hardened and named so droidless can remove it.
    - Flags: `--name droidless-sign-<pid>-<16 hex>`, `--log-driver none`, `--cap-drop ALL`,
      `--security-opt no-new-privileges`, `--pids-limit 256`.
    - `docker rm -f <name>` after a failure or timeout.
24. **Note.** `Docker::require(runner: &dyn ProcessRunner, …) -> Result<Self>` (L97) cannot keep a
    borrowed runner without a lifetime. Use `Docker<'r>` or the `Arc<dyn ProcessRunner>` of
    `Seams`.
25. **Note.** `image_base(major)` lives in `versions.rs`, so its test goes in `versions_test.rs`
    (sibling rule). `KEYS` grows from `[&str; 16]` to 18 (`versions.rs:79`). It takes
    `Option<u32>` (absent → 17).
26. **Note.** D9's `Only` list lacks `XDG_RUNTIME_DIR`, which rootless Docker's default socket
    path needs. With finding 4, `DOCKER_CERT_PATH`/`DOCKER_TLS_VERIFY` and `SSH_AUTH_SOCK` serve
    only the build container; add them or say why not.
27. **Note.** `tools_download` refuses the host itself (`install.rs:43–44`).
    - `setup --docker --download` passes `Platform { os: Linux, arch: X86_64 }` (D6's "the
      containers' platform"), never `Seams.platform`.
    - It branches before the host-only steps: `setup.rs:190` (`require_native_build_host`),
      `:205` (`check_local_properties`) and `:206–211` (a host JDK).
    - Order: `licence_needed` (exit 23) comes before `docker version`, so the exit-23 test runs no
      `docker` at all.
28. **Note.** Review Focus 4 (L66–67) says a pack "from another droidless version" is refused, but
    D5 compares only packages. **Ruling:** packages decide; `droidless` in the manifest is reported,
    not compared, and D5 says so.
29. **Note.** Files to add:
    - Task 2: `crates/droidless-sdk/Cargo.toml` (`serde`, `serde_json`: approved, new edges with a
      comment each) and `lib.rs`.
    - Task 4: `crates/droidless-build/Cargo.toml` (finding 2).
    - Task 5:
      - `docs/systems.md`, named by the spec (L623–624) and missing, or the spec's pointer moved to
        `docs/docker.md`;
      - `docs/setup.md:232–233`, whose "`--docker` is for a later milestone" goes;
      - `docs/architecture.md`'s `droidless-sdk` row ("planned: SDK packs, the Docker image").
30. **Note.** `build`'s JSON holds `sdk`/`jdk` from the host (`build.rs:166–176`). In Docker mode
    they are `null`, plus `docker: {image, pack}`. Task 5 documents it.
31. **Note.** D6's `-t` needs droidless's stdin and stdout to be terminals, or `docker run -t` fails
    with "the input device is not a TTY". The terminal path checks both before choosing `-t`.
32. **Note.** A Linux aarch64 host with Docker Engine has no amd64 emulation by default, so D12 lets
    it through to an `exec format error`. Map it to a fix naming binfmt (installing it is the
    user's step).
33. **Note.** The spec's example `image: droidless:latest` (L359) contradicts D10's "names the
    user's own image". A user copying it pulls `docker.io/library/droidless:latest`, which does not
    exist. **Ruling:** `droidless` and `droidless:latest` mean droidless's own image, and the docs'
    example drops the line.
34. **Note.** Task 3's `:`/`,` refusal (L166–167) covers the project path only, though D6's
    `<cache>/pack-tools`, D7's `<path>` and D11's mounts are host paths too. Use
    `--mount type=bind,source=…,target=…[,readonly]`, where only `,` must be refused, for every
    host path.
35. **Note.** The build container mounts the project read-write with network, running the
    repository's code as a native build does. `docs/security.md` says Docker mode is not a sandbox
    for an untrusted repository, and that only the sign container is isolated.
36. **Note.** M7a final review M3-2's "re-check inside the image (droidless may be PID 1)" (L265)
    is ruled out for M7b: droidless never runs inside its own image (the containers run Gradle and
    the JDK tools). It applies to a user's own container, which M7a's fix covers.
37. **Note (C3).** A committed `.droidless/build/check/` is ruled out as a code fix for M7b.
    - **Nothing new for an attacker:** a repository the user builds already chooses the signed
      bundle through its Gradle code, so a committed `check/` adds nothing beyond it.
    - **What is new, and its fix:** D11's mount followed links; finding 14 removes that.
    - **The docs:** Task 5 adds to `docs/security.md` and `docs/docker.md`: "`sign` signs what
      `.droidless/build/check/` holds; never commit `.droidless/`; in CI, hand `check/` from the job
      that built it as an artifact, never from the checkout".
    - **A stronger fix:** the re-review's "refuse a stage directory that git tracks"
      (`m7a-build-sign-final-rereview.md` L239) needs a `git` child. It is left to the controller.
38. **Note.** `--yes` answers D13's second question (it is droidless's own), so `clean --all --yes`
    removes a pack whose licences the user accepted. That is the spec's `--yes`. `docs/docker.md`
    says so.
39. **Note.** `dockerfile_names_no_android_sdk_when_read` passes lanekeep (only whole conditions
    are banned) but its condition says nothing. Suggest `…_when_the_crate_dockerfile_is_scanned`.
40. **Note.** The other API commands registered `Never` (`apps list`, `tracks list`, `release …`)
    show C1's message with a locked vault too (`m7a-build-sign-final-rereview.md` L242–243). Not
    carried; the controller decides whether to widen part 0.1.
41. **Note.** The sign script's details:
    - `umask 077` before writing `/tmp/k.p12`;
    - `-e HOME=/tmp` (the read-only root has no writable home);
    - a password holding `\n` or `\r` cannot be sent line by line, so it is refused on the host with
      a `[sign]` error;
    - the timeout allows three emulated JVM starts on Apple silicon (300 s).
42. **Note.** M7a GC: "`--dry-run` when it changes anything". The plan gives no `--dry-run`
    behaviour for `setup --docker --image-only`, `--docker --download` or `--docker --sdk`. Each
    lists what it would build, download, copy or install, and runs only `docker version`,
    `docker image inspect` and `docker volume inspect`.
