# M7b (Docker) — final whole-branch review

Range `3ad5eca..c53cf67` on `m7/build-sign` (24 commits, Tasks 0–5 of
`docs/superpowers/plans/2026-12-01-m7b-docker.md`, as amended by
`docs/superpowers/ledgers/m7b-docker-preflight.md`). Reviewer: the final reviewer of the SDD
process (`docs/superpowers/agents/final-reviewer-contract.md`), reviewing in one pass by area:
licences, secrets, stage integration, platform, CI, the error contract, docs.

What was run: `cargo nextest run -p droidless-sdk -p droidless-build -p droidless-sign --locked`
(220 passed, 3 skipped) at `c53cf67`. No `docker` command was run; no pack was filled; no licence
was accepted. Everything else is from reading the code at HEAD and `git diff 3ad5eca..c53cf67`.

## Verdict

**With fixes.** No Critical finding. One Important finding (the binfmt guidance of D12 cannot be
reached on a Linux arm64 host that lacks amd64 emulation). Three minors must be fixed before the
merge, all small: rule 8 in `pack.rs`'s quoting of Docker's stderr (M2-5 with M3-2), the stale
`signing.md:306`, and one clause in the local-daemon promise (Task 5 M4). Everything the
controller listed for cross-task review holds: no path accepts a licence for the user, the key
reaches only the sign container and only on stdin, the credential never enters a container, and
`run --docker` chains the two containers correctly.

Counts: Critical 0, Important 1, Minor 9 new (3 of them, with the carried ones below, must-fix).

## Strengths

- **Licences.** Exactly two paths answer Google's prompts: `setup.rs:307` (native) and
  `setup/docker.rs:327` (Docker), both from `args.accept_licenses` only. `--yes` is consulted
  nowhere on that path (`interaction.rs:63–83`). The Docker path refuses `--json`, `--no-input`
  and a non-terminal stdin before any `docker` runs (`setup/docker.rs:229–231`, `setup.rs:369–377`);
  gate (a) goes through `Context::accept_licence`. `fill_pack` (`pack.rs:250–297`) is called only
  from `setup/docker.rs:337`; `build`, `sign`, `run` and `clean` only read the pack
  (`require_pack`, `require_pack_volume`, `pack_exists`). `clean --all` removes the pack only after
  its own question (`clean.rs:121–124`), as D13 and pre-flight 38 rule. CI's `image` job runs
  `setup --docker --image-only` and a sign test with `--network none`; it fills no pack.
- **Secrets.** Every `docker` child is built by `Docker::command` (`docker.rs:271–275`),
  `EnvPolicy::Only` over D9's nine names, and `child_env` still applies the scrub inside `Only`
  (`process.rs:345–348`). The build container gets four `-e` values, none secret
  (`container.rs:89–96`). The sign container gets the key only through `stdin_secret`
  (`container.rs:368`, `key_on_stdin` at `:375–397`, one buffer, wiped), its script holds no
  secret and no project value, and the keystore lives in a 16 MB `noexec` tmpfs
  (`container.rs:358–359`). In Docker mode `sign.rs` never calls `write_keystore`
  (`sign.rs:162–211`), so no keystore byte reaches the host's disk. The daemon must be `unix://`
  before the image is even chosen (`sign.rs:182`). The sign image is always `ensure_image(None, …)`
  (`sign.rs:183`). Failures go through `tool_failed`, which withholds output a password could show
  through. D8 holds: the version code (`build.rs:102`) and the upload stay on the host.
- **Task 0's scrub** reaches every JDK and SDK child: `tool()` in `droidless-sign/src/lib.rs`,
  `sdkmanager` (`install.rs:205–221`), `ask_java_home` (`jdk.rs:126–137`), and every `places(…)`
  caller passes `key_variables` (build, signing, inspect, setup ×2). `key_variables`
  (`signing.rs:571–580`) covers both the `droidless.yml` entry and `--entry`.
- **Stage integration.** `sign --docker` checks the input against the check stage's record
  (`BuildDir::input`, `stages.rs:241`), refuses a signed bundle, copies it into `sign.partial`,
  re-hashes the copy against the same `received` hash, and mounts only `sign.partial`
  (`sign.rs:186–209`, `container.rs:328–361`). `run --docker` runs prepare and check on the host
  and build and sign through the same stage functions as the commands (`run.rs:110–158`).
- **The proof.** The Dockerfile holds nothing but the base (`crates/droidless-sdk/docker/Dockerfile`);
  the scan script tests itself on a spoiled image before it trusts a pass, and `scan` exits the
  script on a `docker` failure rather than passing (`scripts/check-image-sdk-free.sh:22–64`).
- **Tests** check what matters: the sign container tests assert no secret outside stdin with an
  8-byte window over the keystore, raw and base64, proven red; the build test asserts no
  credential in args or env; the exit-23 Docker test asserts no `docker` ran at all.

## Issues

### Critical

None.

### Important

**I1. On Linux arm64 without amd64 emulation, D12's binfmt error is unreachable with droidless's
own image.**

- Where: `crates/droidless-build/src/container.rs:140–149` (the only mapping, after Gradle's
  container), `crates/droidless-sdk/src/docker.rs:209–240` (`build_image`), and
  `crates/droidless-sdk/src/pack.rs:102–133` (`pack_state`); the Dockerfile's
  `RUN mkdir -m 1777 /gradle` (D2, pre-flight 8).
- Scenario A, a fresh host (Docker Engine on Ubuntu arm64 installs no binfmt): `setup --docker
  --image-only`, `build --docker` and `run --docker` all start with `build_image`, whose `RUN`
  executes an amd64 `/bin/sh`. It fails with exec format error, and droidless says
  `[run] docker could not build the droidless image … (exit 1) — read docker's output above, then
  run it again`. Running it again fails the same way.
- Scenario B, the image is there but emulation is gone (`tonistiigi/binfmt --install` does not
  survive a reboot): `build --docker` reads the pack first with an amd64 `cat` container
  (`build.rs:291`). It fails before the Gradle container, so the probe never runs. Its exit is
  then either 1, which `pack_state` reads as `NoManifest` and answers with `run droidless setup
  --docker --download again` (wrong, and that fill fails too, as "sdkmanager failed", M2-4), or
  another code, which becomes `docker could not read the SDK pack`.
- `build_docker_is_exit_2_naming_binfmt_when_the_container_cannot_exec_amd64`
  (`build_test.rs:856`) scripts the pack read as successful, which cannot happen on such a host.
- Why it matters: D12 and pre-flight 32 promise this platform a `[run]` error that names binfmt,
  and `docs/systems.md` ("When a container fails with `exec format error`, droidless says so")
  tells arm64 users so. The first thing every such user runs never shows it.
- Fix direction: one check right after `Docker::require` for `--docker` on a Linux host that is
  not x86-64, before any image build or container: `docker run --rm --platform linux/amd64
  --network none <the pinned base> true`. It pulls the base, which the image build pulls anyway.
  Map an exec format error in its stderr to D12's binfmt error. Use it in `setup --docker` (every
  form), `build`, `sign` and `run`. Keep `build_container_failed`'s probe for a project `image:`.
  Test it with the platform seam, the probe's failure scripted as the first `run`. Narrow
  `systems.md` to what is then true, which also settles Task 5 M1 and M4-2.

### Minor

**N1 (must-fix; it is M2-5 and M3-2). Docker's stderr quoted raw into an error.**

- Where: `crates/droidless-sdk/src/pack.rs:483–492` (`failed`), and the same class at `:120–128`,
  where `serde_json`'s message can quote a string value of a foreign `droidless-pack.json`.
- A Docker or image stderr line holding ` — ` gives an error with two, breaking golden rule 8.
  With a project `image:` (`Pull::Missing`), the stderr comes from an image the repository chose.
  Control characters are already replaced by `Ui` (`output.rs:42–60`), so only rule 8 and length
  are at stake.
- Fix: pass `first` (and the serde message) through `droidless_core::quoted(…, 200)`, as
  `require_local_daemon` does. Add a test with a stderr line holding ` — `.

**N2 (must-fix). `docs/signing.md:306` says `--dry-run` "asks nothing".**

- For `signing enroll --dry-run` without `--upload-certificate`, `stored_upload_certificate`
  (`signing.rs:487–498`) locates the stored key and calls `exported_with`. That reads the key,
  which may ask a locked vault's passphrase or exit 23 under `--no-input`, and it runs `keytool`,
  so it needs a JDK.
- Fix: use the sentence Task 5 used on the other pages ("asks no question of its own; the one
  thing it may ask is the vault's passphrase …"), and say the enroll dry run needs a JDK when it
  reads the stored key.

**N3 (must-fix; it is Task 5 M4). The local-daemon promise overstates what a `unix://` check
proves.**

- Where: `docs/security.md:297–301`, `docs/docker.md:297–300`, `docs/signing.md:261–264`.
- `require_local_daemon` (`container.rs:250–285`) checks the scheme only. A unix socket that
  forwards to another machine (`ssh -L /tmp/d.sock:/var/run/docker.sock`, a `socat` relay) passes,
  and the key then crosses the network. That is the user's own setup, but the security page states
  the guarantee without its limit.
- Fix: one clause on each page: "droidless sees only the socket; a socket that forwards to another
  machine sends the key there."

**N4. `jdk:` other than 17 or 21 blocks `sign --docker`, and the fix it prints does not help
there.**

- Where: `crates/droidless-cli/src/commands/sign.rs:219–236`, the error text at
  `crates/droidless-core/src/versions.rs` (`image_base`).
- With `jdk: 25` and a project `image:`, `build --docker` works, but `sign --docker` (and so
  `run --docker`) is `[config] jdk: 25 has no droidless image — use 17 or 21, or name your own
  image:`. The sign container never uses `image:` (pre-flight 3), so the second half of the fix is
  wrong for sign. Natively `jdk:` is a minimum, so newer values are ordinary.
- Fix: for the sign container, pick droidless's image whatever `jdk:` says (17, or 21 when
  `jdk: >= 21`); signing needs only `keytool` and `jarsigner`. Or give sign its own fix text.

**N5. The pack read and the build assume a project `image:` has `cat` and no `ENTRYPOINT`.**

- Where: `pack.rs:106–117` (`cat` as the command), `container.rs:100–108` (`./gradlew` as the
  command).
- With an image whose `ENTRYPOINT` wraps its arguments, both commands become arguments to it. The
  read then fails as "manifest cannot be read" (`pack.rs:120–128`), whose fix says to fill the
  pack again. `scripts/check-image-sdk-free.sh` already passes `--entrypoint find`.
- Fix: pass `--entrypoint cat` for the read, and `--entrypoint ./gradlew` (or
  `--entrypoint ""`) for the build. Or say in `docker.md`'s "Your own image" that `image:` must
  have no `ENTRYPOINT`.

**N6. Defence in depth: nothing keeps a pulled image from holding droidless's own tag.**

- Where: `docker.rs:33` and `:139–153`; the sign container's `docker run`, `container.rs:332–362`;
  the build container's run of droidless's own image.
- `image: droidless:0.0.0-jdk17-<recipe>`, or `docker.io/library/droidless:…`, is a project
  image, and the pack read pulls it with `Pull::Missing`. Docker resolves that to Hub's
  `library/droidless`. No such repository exists, and only Docker can publish under `library/`,
  so this is not exploitable today without a hostile registry mirror. But the recipe label is
  public (the hash of a public Dockerfile and pin), so D10's trust rests on "only droidless makes
  `droidless:*` tags here".
- Fix: refuse an `image:` whose repository is `droidless` or `docker.io/library/droidless`, other
  than the two names that mean droidless's own. Pass `--pull never` to every `docker run` of
  droidless's own image, the sign container above all, so the image that receives the key is the
  one just inspected.

**N7. A project outside the directories Docker shares on macOS fails with a misleading error.**

- Where: `container.rs:150` (any status but 125 or 126 becomes `gradle_failed`); docs.
- colima shares only `$HOME` by default. Elsewhere the bind mount is an empty directory in the VM.
  The build container then exits 127 (no `./gradlew`) and is reported as Gradle failing (exit 12),
  and the sign container fails on a missing `/out/unsigned.aab` with the alias-and-passwords fix.
- Fix: map 127 like 126 (the container saw no `gradlew`; check that Docker shares the project's
  directory). Add one line to `docker.md` or `systems.md` about colima's and Docker Desktop's file
  sharing.

**N8. `docs/docker.md:137` says `setup --docker` "exits 0 whatever it finds".**

- It is exit 2 when Docker is not running or the pack cannot be read, and exit 10 for an
  unsupported `jdk:` (`setup/docker.rs:105–106`).
- Fix: "exits 0 whatever it finds of the image and the pack".

**N9. The Windows refusal is not tested on `sign --docker` or `setup --docker`, and comes late on
two `setup` forms.**

- Where: `setup/docker.rs:229–236` and `:415–417`.
- `setup --docker --download` runs the licence check and reads the project before
  `Docker::require`; `--sdk` checks the path first. Neither changes anything before the refusal,
  so this is ordering only. `sign.rs:49–53` refuses first but has no CLI test; `build` and `run`
  do.
- Fix: one test each for `sign --docker` and `setup --docker` on Windows.

## M4-4: does `--pids-limit 256` starve the JDK tools?

**Ruling: can wait.** The limit counts threads, but the risk is low and bounded.

- The sign container runs one JVM at a time (`keytool` twice, then `jarsigner` twice), plus `sh`
  and `sed`.
- Temurin 17 and 21 create GC and compiler threads on demand: `UseDynamicNumberOfGCThreads` and
  `UseDynamicNumberOfCompilerThreads` are on by default. A JVM that runs these tools starts with
  about 20 threads.
- The worst case is a host with very many cores whose JVM sees all of them, since the container
  sets no `--cpus`. Take 256 cores and 256 GB: up to about 36 compiler threads, and on a young GC
  about 64 G1 workers (capped by committed heap / 64 MB). That is about 120–160 at the peak, under
  256. `jarsigner` on a bundle of tens of MB, with a default initial heap of gigabytes, rarely
  collects at all.
- Docker Desktop and colima VMs have few CPUs. Under emulation, qemu-user adds about one thread
  per process.
- If it ever fails, the failure is loud and safe: `unable to create native thread` → non-zero
  exit → `tool_failed`, the partial removed, nothing signed.
- Cheap hardening, for a later change: `--cpus 2`, which makes the JVM's thread counts the same
  on any host (Docker discards it with a warning where cgroups cannot apply it). Or
  `export JAVA_TOOL_OPTIONS=-XX:ActiveProcessorCount=2` in the fixed script. Or a limit of 1024,
  which still stops a runaway.

## CI

- The `image` job (`.github/workflows/ci.yml:253–296`) is in the aggregator's `needs`.
  `actions/checkout`, `rust-cache`, `setup-java` and `install-action` are pinned to the same SHAs
  as the other jobs, with `persist-credentials: false` and workflow-level
  `permissions: contents: read`.
- It builds both bases with `setup --docker --image-only` (no report, so the runner's SDK is never
  listed), then runs the scan, which tests itself first.
- `DROIDLESS_TEST_DOCKER=1` is set only on its last step: `cargo nextest run -p droidless-build
  --locked --run-ignored only`. `droidless-build` holds exactly one ignored test
  (`container_test.rs:910`), and its helper asserts the variable is `"1"` (`:905`), so a
  wrongly set environment fails loudly instead of skipping.
- The step uses a throwaway key from Temurin 17's `keytool`, no pack, and a container with
  `--network none`. It accepts nothing and fills nothing.
- ⚠️ That step arrived in `70cea8a`; the last CI seen green on every job is `253d3b9`. The step
  has run once on colima, not yet on GitHub. Confirm it green on the current pushes before the
  merge.

## Triage of the deferred minors

| Minor | Ruling | Reason |
|---|---|---|
| M0-1 a wrong passphrase in `provision plan` becomes a blocker (`provision.rs:40`) | can wait | The plan still exits; the blocker names the credential, so it is misleading, not unsafe. |
| M0-2 `users.md:71`, `listing.md:511` "asks nothing" | resolved | Rewritten in `0f25196`; no "asks nothing" left in either. |
| M0-3 exit-23 tests accept any `[input]` refusal | can wait | Test precision; the code paths are right. |
| M0-4 `READS_THE_STORE` kept by hand (`registry_test.rs:160`) | can wait | A new command that forgets it fails at run time with the bug error, not silently. |
| M1-1 `find -xdev` misses a `VOLUME` | can wait | Neither the pinned base nor the Dockerfile declares one; the base is pinned by digest. |
| M1-2 a symlink named like a D3 directory is not reported | can wait | Same pinned base; worth adding `-type l` to the directory names later. |
| M1-3 names matched exactly | can wait | It covers the SDK's real layout; aliases such as `ndk-bundle` are later polish. |
| M1-4 the self-test exercises only the `find` half | can wait | The `Env` half is a plain `grep`; add a decoy `ENV ANDROID_HOME` later. |
| M1-5 D3(a)'s guard never seen red | can wait | A one-line negative test, not a defect. |
| M1-6 `setup.rs:29` doc line lacks `--docker` | resolved | `setup.rs:30–33` names every Docker form. |
| M1-7 a test name narrower than its test | can wait | Naming only. |
| M2-1 exit 23 with a full pack | resolved | Documented in `docker.md:182–187`. |
| M2-4 a fill failure always blamed on `sdkmanager` | can wait | Docker's own output is shown above it; fold into I1's mapping. |
| **M2-5** `pack.rs` `failed` can put a second " — " in an error | **must fix** | Golden rule 8; one `quoted` call (N1). |
| M2-7 no stdin-terminal, stdout-not test | can wait | `fill_pack`'s own test covers the `-t` choice. |
| M2-8 only `--yes` of the exit-23 triggers tested in the Docker path | can wait | One shared guard (`refuse_unanswerable_licences`), called first and unconditionally (`setup/docker.rs:229–231`), and tested natively for `--json` and no terminal. Two more Docker tests are cheap and recommended. |
| M2-9 `fill_pack` relies on its caller for half of pre-flight 31 | can wait | The caller only reaches it with a terminal stdin (or by flag); documented in its doc comment. |
| Read containers lack `--network none` | can wait | They run `cat` or `sh -c` in droidless's own image; a project image's read is no worse than its build. |
| No "Installed" line on exit 11 | can wait | The error names what did not land; the manifest holds what did. |
| **M3-2** Docker's stderr quoted unsanitised | **must fix** | With M2-5 (N1). Control characters are already replaced by `Ui`, so only rule 8 is at stake. |
| M3-5 container tests not run red first | can wait | Process; the tests are meaningful as written. |
| M3-6 `docker version` before cheap local refusals | can wait | Costs one call of at most 15 s. |
| M3-7 the Gradle volume can be unwritable with a project image (Linux `--user`) | can wait | Only a project image with no `/gradle` on first use; worth a `docker.md` line under "Your own image". |
| Pulling pack read has no time limit | can wait | Says what it does first; Ctrl-C ends it. |
| `has_image` treats any non-zero as absent | can wait | Dry run only; worst case it says "pulled first". |
| M4-1 a failed `keytool -list` is hidden in `$(…)` (`container.rs:195`) | can wait | It ends as exit 3 → `tool_failed`, nothing signed; only the message is vaguer. |
| M4-2 no exec-format mapping for the sign container | can wait | Folds into I1's early check. |
| M4-3 the `sign.partial` path is computed twice | can wait | Both derive from the same project directory; a shared helper later. |
| M4-4 `--pids-limit 256` counts JVM threads | can wait | See the ruling above. |
| M4-5 pack size is on-disk, not the download | resolved | `docker.md:347–348` says so. |
| M4-6 `clean --all` hides the Windows refusal | can wait | It says Docker is not running and removes the cache; harmless wording. |
| M4-7 signed-already text duplicated | can wait | Wording drift risk only. |
| M4-8 coverage gaps | can wait | See N9 for the two that matter most. |
| The leak check is vacuous below 8 bytes; URL-safe base64 not scanned; `sign_container` takes the first `docker run` | can wait | Test harness limits; the passwords used are longer, and no URL-safe encoding is produced. |
| Task 5 M1 `systems.md` exec format claim too wide | can wait | Rewrite it with I1's fix. |
| Task 5 M2 "names are scrubbed" for the build container | can wait | Accurate in effect (it gets no secret); wording. |
| Task 5 M3 `docker` is `null` natively vs `clean`'s `false` | can wait | Wording. |
| **Task 5 M4** the `unix://` check's limit is unsaid | **must fix** | A security page states a guarantee without its limit (N3). |
| Task 5 M5 the dry-run exemption from exit 23 is not in `docker.md` | can wait | It is the safer direction. |
| Task 5 M6 line wrap | can wait | Cosmetic. |
| Task 5 M7 exit table order in `signing.md` | can wait | Cosmetic. |
| **`signing.md:306`** "asks nothing" | **must fix (confirmed)** | `enroll --dry-run` reads the stored key (N2). |
| `cloud.md:105` "asks nothing" | **overturned** | It is about the "Make these changes?" question on a real run, not a dry run. Before that question `cloud bootstrap` reads only the store's entry list and the Cloud login from the environment. |
| `docker.md:354` "asks nothing" | **overturned** | It is `clean --all --dry-run`, which never reads a secret and never confirms (`clean.rs:79–95`). |

## Recommendations

- The sign container trusts the certificate it prints. The host holds the keystore bytes and the
  password, so a later milestone could compare the printed certificate with one recorded when the
  key was created or imported. That would make a wrong image unable to sign with another key
  unnoticed, before Play rejects the upload.
- When I1 adds its early check, give the build container, the sign container and the pack's
  containers one shared exec-format mapping, not three.

## Declined to judge

- The pack and Gradle volumes are shared across the users of one daemon on Linux. Anyone in the
  `docker` group is root-equivalent; that is outside the plan.
- A malicious repository can poison `droidless-gradle` (`init.d`) for later builds of other
  projects. It is the same as native `~/.gradle`, and D9 and pre-flight 35 document that Docker
  mode is no sandbox; the sign container never mounts that volume.
- `--user` under Docker Desktop for Linux and Podman's `docker` shim (`docker info` templates
  differ). The plan lists these as "Not checked".
- A path holding `"` or ` — ` in an error. Paths are displayed raw across M7a's errors too; this
  is the codebase's convention, not M7b's.
- TOCTOU between `BuildDir::input`'s hash check and `FileRecord::of` in `sign`. It needs a
  concurrent writer in the project and is the same as native.
- `sdkmanager`'s licence text going to a piped stdout while stdin is a terminal. It is inherited
  from M7a's native path (`Streams::Inherited`), not new here.
- Whether AGP writes into the read-only pack. It is acceptance F4's to record (D5).
- Real `docker` behaviour on the owner's Mac (F2–F7). It is owner-only.
