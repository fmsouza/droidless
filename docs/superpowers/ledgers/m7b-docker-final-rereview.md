# M7b final fix wave re-review (c53cf67..8a3dddb)

Branch `m7/build-sign`, 11 commits and 20 files. Inputs:

- The final review: `docs/superpowers/ledgers/m7b-docker-final-review.md`. Its findings are the
  subject here.
- The fixer's report: `.superpowers/sdd/2026-12-01-m7b-docker/final-fix-report.md`. That directory
  is not committed.
- The review package: `review-c53cf67..8a3dddb.diff`, in the same directory.

The controller's ruling for this wave: the sign container's `docker run` gets `--pull never`, and
a `droidless.yml` `image:` that names `droidless:<tag>`, other than `droidless` or
`droidless:latest`, is refused with exit 10.

I read the whole diff in one pass. I also read the code around it:

- Every `Docker::require` caller (`build.rs`, `run.rs`, `sign.rs`, `setup/docker.rs`, `clean.rs`)
  and what each does between that call and its first container.
- `in_docker` in `build.rs`, `pack_state`, `own_image`, `build_container_command`,
  `sign_in_docker` and `sign_image`.
- `droidless_core::quoted`, `Error`'s `Display`, `image_base` and the two base pins in
  `versions.env`.
- `Home::seams` in `home_test.rs`, for the platform the tests run on.

I ran no tests and no `docker`. The fixer's gate run (nextest 2440 passed, clippy, rustdoc,
lanekeep) is in the report, with RED evidence for each code finding. Reading the code answered
every doubt I had.

## Finding verdicts

- **I1, D12's binfmt error unreachable on Linux arm64.** ADDRESSED.
  - `Docker::require_amd64` (`crates/droidless-sdk/src/docker.rs:276`) returns at once unless the
    host is Linux and not x86-64. The host is `context.seams.platform`, so it goes through the
    seam. `require_amd64_runs_nothing_when_the_host_is_not_linux_arm64` covers macOS arm64 and
    Linux x86-64: no command runs.
  - `Context::require_amd64` (`crates/droidless-cli/src/context.rs:279`) caches a pass in a
    `OnceCell`, so `run --docker` probes once.
  - It runs right after `Docker::require` in every place that goes on to an image or a container:
    - `setup --docker` in all four forms (`setup/docker.rs:68`, `:109`, `:241`, `:423`).
    - `build_stage` (`build.rs:360`) and `planned_in_docker` (`:316`).
    - `sign_stage` (`sign.rs:53`) and `run`'s planned sign (`run.rs:170`).
    - `run` reaches its containers only through `build_stage` and `sign_stage`.
    - `clean` runs no container, only `image rm` and `volume rm`, so it needs no probe.
  - It maps exec format errors in one place. `cannot_exec_amd64` (`docker.rs:303`) needs a
    non-zero status and `exec format error` in stderr, in any case. `cannot_run_amd64()` is D12's
    error and the only copy. `build_container_failed` keeps the late probe with `--pull never`,
    for a project `image:`.
  - After a reboot, `build`, `sign`, `run` and `setup --download/--sdk/--image-only` all probe
    with `--pull missing`. That pull comes before the pack read, so the binfmt error comes first
    and never a refill. The report of `setup --docker` alone probes with `--pull never`. That is
    correct only while the base is in the image store (new Minor 1).
  - Pulling, as the brief asked:
    - Real runs pull only the digest-pinned public `eclipse-temurin` base. The image build pulls
      that same base next, so the probe only makes the pull earlier.
    - A Docker Hub pull accepts no terms, and it is not one of Google's SDK licences.
    - It needs no credential beyond what the daemon already has. `Docker::command`'s `Only`
      policy is unchanged.
    - The user sees one line before the pull. The timeout is 600 s. A pull that fails or times
      out says nothing, and the next step fails on its own, so offline users are not blocked.
    - I judge this acceptable. The one extra cost is on Linux arm64 with a project `image:`,
      which pulls a base it does not need. The fixer reports this.
  - Dry runs pull nothing: `pull_unless(dry)` is `Pull::Never` under `--dry-run`, and
    `planned_in_docker`, `run`'s planned sign and the `setup --docker` report all pass
    `Pull::Never`. A `--pull never` probe can still run `true` in the base when the base is
    there. That is a no-network container and breaks no promise in the docs: `build.md:314` and
    `docker.md:114` promise "builds and pulls nothing".
  - Tests:
    - Five `require_amd64_*` unit tests.
    - Eight CLI tests, one for each entry. Each expects exactly `["version", "run"]` before the
      error.
    - `run_docker_builds_when_the_platform_is_linux_arm64` pins one probe for the whole run.
  - Still open: the fixer could not check here whether a real Docker daemon on Linux arm64 prints
    `exec format error` for the probe. The fixer has added this to the owner's acceptance list,
    which is right.
- **N1, Docker's stderr and serde's text quoted raw into pack errors.** ADDRESSED for the defect
  as stated.
  - `failed` (`crates/droidless-sdk/src/pack.rs:491`) and the manifest's serde message
    (`pack.rs:128`) both go through `quoted(…, 200)`.
  - `pack_exists_keeps_one_dash_in_its_error_when_docker_stderr_holds_one` and
    `read_pack_keeps_one_dash_in_its_error_when_the_manifest_error_quotes_one` were seen red.
  - One gap remains, in `quoted` itself (out of scope, below): a first line that starts with
    `— ` still gives two dashes.
- **N2, `signing.md:306` "asks nothing".** ADDRESSED.
  - The row now says it asks no question of its own, that it may ask the vault's passphrase once
    when `enroll` reads the stored key, and that it exits 23 under `--no-input`. It also says the
    dry run needs a JDK for `keytool`.
- **N3, the `unix://` check's limit.** ADDRESSED.
  - All three pages now carry the clause: `docker.md` step 1, `security.md`, and `signing.md`.
    Each says that droidless checks only that the endpoint is `unix://`, and that a socket which
    forwards to another machine sends the key there.
- **N4, `jdk:` other than 17 or 21 blocked `sign --docker`.** ADDRESSED.
  - `jdk_major` (`crates/droidless-cli/src/commands/sign.rs:227`) gives 21 for any `jdk:`
    above 17, and 17 otherwise. `sign_docker_signs_with_droidless_s_jdk_21_image_when_droidless_yml_says_jdk_25`
    covers it.
  - The signing checks are unchanged:
    - The algorithm comes from `keytool -list -v`'s English text, which is the same in Temurin 17
      and 21. droidless passes `-sigalg` itself.
    - The host checks the `droidless-sigalg:` line against the printed certificate, and the
      signer against the certificate. Neither check depends on the JDK.
    - JDK 17 reads PKCS#12 stores written by newer JDKs.
  - `docker.md`'s new sentence matches the code.
  - Two loose ends are Minor (new Minor 3): `sign_image`'s doc comment is now stale, and the
    probe picks its base by another rule than the sign container's image.
- **N5, a project image with an `ENTRYPOINT`.** ADDRESSED, by the docs option the review allowed.
  - `docker.md`'s "Your own image" says that such an image needs `cat` and a shell, and an
    `ENTRYPOINT` that runs `exec "$@"` or none.
  - The fixer explains why there is no `--entrypoint` change, and the reason is sound.
- **N6, a pulled image could hold droidless's own tag.** ADDRESSED for the parts the controller
  ruled. The build container's half is left open; see the N6 ruling below.
  - The sign container is `run --rm -i --pull never …` (`crates/droidless-build/src/container.rs:324`),
    and the flag comes before the image. Two tests pin this:
    `sign_container_runs_only_an_image_that_is_here_when_given_a_key`, and the full argument
    list in `sign_container_has_no_network_and_a_read_only_root_when_given_a_key`.
  - The sign image is always `ensure_image(None, …)` (`sign.rs:188`) or `own_image` for the dry
    run. Both check the image's recipe label.
  - The name refusal (`docker.rs:159`, `hub_repository` at `:397`) holds against every bypass I
    tried:
    - `docker.io/library/droidless:x`, `index.docker.io/…`, `docker.io/droidless:1`,
      `library/droidless:1` and `droidless@sha256:…` are refused, and so is `droidless:1@sha256:…`,
      because the digest is split off first.
    - Upper case, and a leading or trailing space, fail `is_image_name` first. That is exit 10,
      "not a docker image name".
    - `localhost/droidless:x`, `localhost:5000/droidless` and `ghcr.io/me/droidless` are allowed.
      That is right for Docker: each is a different reference from `docker.io/library/droidless`,
      so it can never replace droidless's tag in the store. Port-qualified registries are parsed
      right: a "tag" that holds `/` is not taken as a tag.
    - `droidless:a:b` gives `droidless:a` as its repository and is allowed, but Docker refuses
      such a reference, so it is no bypass.
    - `registry-1.docker.io/…` is refused, though Docker does not treat it as Hub. That is
      stricter than needed and harmless.
  - The error has one " — ". The name in it has passed `is_image_name`, so it is ASCII and holds
    no dash.
- **N7, exit 127 reported as Gradle's failure.** ADDRESSED.
  - `NOT_FOUND` (`container.rs:143`) maps to `[run]`, exit 2, with one " — ". `docker.md` has
    the file-sharing paragraph.
  - The fix text speaks of a virtual machine even on Linux. There, 127 means an image with no
    `/bin/sh` for the wrapper's shebang. This is Minor and can wait. `docker.md` now says that a
    project image needs a shell.
- **N8, `docker.md:137` "exits 0 whatever it finds".** ADDRESSED.
  - It now says "of the image and the pack". The new binfmt exit 2 is about Docker, not about
    the image or the pack, so the sentence still holds.
- **N9, the Windows refusal is untested on `sign --docker` and `setup --docker`.** ADDRESSED.
  - Two tests now cover it. Each expects exit 2, the WSL text, and that nothing ran. The fixer
    proved both red by disabling the check.
  - The sign test uses a `droidless.yml` that is not YAML, which proves the refusal comes before
    the file is read.
- **M4-2 and Task 5 M1**, folded into I1. ADDRESSED.
  - The sign container now shares the early check.
  - `systems.md` now says what the code does: the check runs first on every command, it pulls
    the base the first time, and it pulls nothing under `--dry-run` or in the report.

## Golden rule 8: every new `Error` in the range

| Where | " — " count |
|---|---|
| `cannot_run_amd64` (`docker.rs`) | 1 |
| `image_for`'s refusal (`docker.rs:159`) | 1; the name is ASCII and passed `is_image_name` |
| `build_container_failed`, 127 (`container.rs:143`) | 1 |
| `pack.rs` `failed`, the manifest's serde message | 1, unless the quoted text starts with "— " (out of scope below) |

Every changed doc quotes errors that match the code word for word. I checked the binfmt line in
`systems.md`, the refusal in `docker.md`, and the 127 text in `docker.md`.

## Tests

- All new tests are Windows-safe:
  - `Home::seams` fixes the platform to Linux x86-64 (`home_test.rs:344`), and the arm64 and
    Windows tests set it through the seam.
  - Paths go through `display()` or `shown()`.
  - The `.exists()` calls are in tests.
- No test runs `docker`. Every new test scripts `ScriptedProcessRunner`. The only test that
  runs Docker is still the ignored one in `container_test.rs`, which is unchanged.
- `sign_container_runs_as_the_user_when_on_linux` moved from arm64 to x86-64, to stay out of
  the probe. Coverage of a successful arm64 sign is kept by
  `run_docker_builds_when_the_platform_is_linux_arm64`, which signs.
- `containers()` in `run_test.rs` now uses `filter_map` and skips the probe, whose image is not
  `droidless:`. The exact list `["cat", "./gradlew", "sh"]` still pins every other container.

## New findings in the fix diff

No Critical or Important finding.

- **Minor 1. The `setup --docker` report's probe depends on the base being in the store.**
  - `setup/docker.rs:109` probes with `Pull::Never` and the base.
  - Every real `--docker` command on arm64 pulls the base through its own probe, so it is
    normally there. But a base removed since (`docker rmi`, a prune) makes the probe say nothing.
    The report then reads the pack with droidless's image, which is there. A `cat` that fails
    with exit 1 still gives `run droidless setup --docker --download again`.
  - Fix, later: when `image.present`, probe the report with droidless's own tag, which is
    amd64 and here. Or map `exec format error` in `pack_state`'s stderr through
    `cannot_exec_amd64`'s test.
  - Can wait.
- **Minor 2. The early probe changes the order of some refusals on Linux arm64.**
  - It runs right after `Docker::require`, as the review asked. So:
    - `sign --docker` now runs and may pull a container before `require_local_daemon` refuses a
      `tcp://` or `ssh://` daemon with exit 14 (`sign.rs:53` vs `:187`). No secret is involved;
      the probe sends nothing. The review's promise that "the daemon must be `unix://` before the
      image is even chosen" still holds, because the probe uses the public base, not the sign
      image.
    - `build --docker` with an unsupported `jdk:` (exit 10) or no `gradlew` now fails only after
      a possible pull of the 17 base.
  - Can wait. Moving the probe after the cheap local refusals would fix it, but the probe must
    still come before `own_image`, `build_image` and the pack read.
- **Minor 3. N4 loose ends.**
  - `sign_image`'s doc comment (`sign.rs:240`) still says it fails "in the `config` stage when
    `jdk:` has no droidless image". `jdk_major` can no longer produce such a `jdk:`.
  - `Context::require_amd64` picks its base by `image_base(jdk).or_else(default)`, so `jdk: 25`
    or `jdk: 19` probes with the 17 base. The sign container then uses 21. On Linux arm64 that is
    one extra base pulled for `sign --docker`.
  - Can wait.
- **Minor 4. N7's fix text on Linux.** The 127 text names "its virtual machine", and on Linux
  there is none. See N7 above. Can wait.

## Out of scope

- **`droidless_core::quoted` lets a leading "— " through** (`crates/droidless-core/src/error.rs:163`).
  - It folds only " — ", with a space on each side, and strips a trailing " —". A text that
    starts with "— " (or is "—" alone) comes back as it is.
  - Every caller that writes `…: {quoted}` then has a second " — ". The new `pack.rs:495` does
    this: a first stderr line "— x" gives `[run] docker could not read the SDK pack (exit 2): — x
    — check that Docker is running, then run it again`.
  - With a project `image:` that stderr can come from the image, which is N1's own threat.
  - The cause is in `quoted`, outside this diff, and it touches every caller, so I report it here
    and not as a reopened N1.
  - Fix: in `quoted`, also strip a leading "—" before the first space, or fold "— " at the start.
    Add a case to `quoted_folds_whitespace_and_dashes_when_googles_text_has_them`. It is one line
    and worth doing with the merge.
- **Podman's `docker` shim** tags a local build as `localhost/droidless:<tag>`. There a project's
  `image: localhost/droidless:<tag>` would name droidless's own image. The plan lists Podman as
  "Not checked", and it needs a hostile registry on `localhost`. Note it if Podman is ever
  supported.

## N6: the build container runs droidless's own image without `--pull never`

**Not load-bearing. It can wait.** It is cheap hardening for a later change.

- `build_container_command` (`container.rs:61`, the `docker run` from `:72`) passes no `--pull`, so Docker uses
  `missing`. The build container runs droidless's own image only after `in_docker` has just
  checked it (`own_image`, recipe label) or just built it. The pack read before it already uses
  `Pull::Never` for droidless's own image.
- A pull can only happen if the image disappears in the seconds between that check and the
  `docker run`. It would then fetch `docker.io/library/droidless:<tag>`.
  - Only Docker publishes under `library/`, and no `library/droidless` exists. Serving one needs a
    hostile registry mirror, which is daemon configuration, so root-equivalent. That is outside
    what droidless defends against (`security.md`, "who droidless does not defend against").
  - A project can no longer reach that name through `image:`, because of this wave's refusal.
- Even then, the build container holds no secret. A substitute image could do no more than the
  project's own `gradlew` already does there. The only path to the key would be the substitute
  staying in the store and being trusted by a later `sign --docker` through its copyable recipe
  label. That needs both the race and the hostile mirror.
- Recommendation for a later change: give `BuildContainer` a flag for droidless's own image, and
  pass `--pull never` when it is set. The sign container's guarantee does not depend on it.

## Verdict

**Fix round: all findings addressed, no new Critical or Important breakage.**

- I1, N1–N5, N7–N9, M4-2 and Task 5 M1 are addressed.
- N6 is addressed as the controller ruled. Its build-container half is judged not load-bearing.
- Four new Minors, all can wait.
- One out-of-scope gap in `quoted` is worth fixing with the merge.
- The real-Docker behaviour of the arm64 probe stays on the owner's acceptance list.
