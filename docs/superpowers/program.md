# The droidless program: goal, strategy and where it stands

This page is how an agent picks the work up again after a session ends or crashes. Read it
first, then the ledger of the milestone in progress. Trust the ledgers and `git log` over any
memory of a past session.

## The goal

Build droidless: one Rust command-line tool for the whole life of an Android app on Google Play,
from creating the app to submitting it, with every Play Store management feature controllable
from the command line. It recreates the xless concept, which does this for Apple's App Store,
for Android. The [design](specs/2026-11-30-droidless-design.md) says what it does and why; the
[roadmap](plans/2026-11-30-roadmap.md) splits it into milestones.

## The owner's standing instructions

- Do every milestone in order, with subagents, without stopping. Ask the owner only when nothing
  else works, and collect every owner input for one message at the very end.
- Each milestone is a pull request on [fmsouza/droidless](https://github.com/fmsouza/droidless),
  squash-merged into `main` once `ci` and `title` pass.
- Never sign in, type credentials or click in the Play Console or Google Cloud for the owner; never
  accept a licence or terms of service for them; never touch the real macOS Keychain from a test.
- Never commit the spike's captures or browser profile (`spikes/console/{captures,profile}`).
- No attribution lines in commits or pull requests; Conventional Commits.

## How the work runs

Each milestone has a plan in `plans/`, executed with the superpowers
`subagent-driven-development` skill:

1. A most-capable-model subagent writes or refreshes the plan from the spec, the roadmap and the
   code as it stands. The controller runs a pre-flight conflict scan and records a ruling for each
   conflict in the ledger, then applies the rulings to the plan text.
2. Per task: extract the brief (`task-brief PLAN N`), dispatch an implementer (it reads
   [the implementer contract](agents/implementer-contract.md)), package the diff
   (`review-package PLAN BASE HEAD`), dispatch a reviewer ([contract](agents/reviewer-contract.md)).
   Spec ❌ or any Critical/Important finding starts the fix loop: rounds 1–3 resume the same
   implementer, rounds 4–5 go to a stronger model, cap 5; each round ends with a scoped re-review
   ([contract](agents/re-reviewer-contract.md)). Minors go to the ledger as deferred.
3. After the last task: one whole-branch review on the most capable model
   ([contract](agents/final-reviewer-contract.md)), one fix wave, one scoped re-review. Its
   "later milestone" items are routed into the next plans.
4. Push, open the milestone's pull request, fix CI on the branch, squash-merge, and start the next
   milestone's branch from the new `main`.

The controller decides instead of asking (a "ruling"): every decision goes in the ledger as
`Ruling: <what> — <why> — <cost if wrong>`. Only an irreversible or security-sensitive action, an
outward side effect the owner has not authorised, or a plan too broken to guess stops the run.

The local gate is `just check`. Linux runs in Docker on colima (`rust:1.100-slim`, always
`--init`; add `--security-opt seccomp=unconfined -e CI=1` for kernel-keyring tests). Windows is
checked by `cargo clippy --target x86_64-pc-windows-msvc` until a crate depends on `ring`, and by
GitHub's Windows runner after that.

## Where it stands

| Milestone | Branch | Plan | Ledger | State |
|---|---|---|---|---|
| M0, the Console spike | `spike/console` (worktree `.worktrees/spike`, never pushed) | [plan](plans/2026-11-30-m0-console-spike.md) | none | Tasks 1–2 done; 3–7 need the owner's sign-in |
| M1, the foundation | `build/foundation` | [plan](plans/2026-11-30-m1-foundation.md) | [ledger](ledgers/m1-foundation.md) | merged into `main` ([#1](https://github.com/fmsouza/droidless/pull/1)) |
| M2a, secrets | `m2/secrets` | [plan](plans/2026-11-30-m2a-secrets.md) | [ledger](ledgers/m2a-secrets.md) | merged into `main` ([#2](https://github.com/fmsouza/droidless/pull/2)) |
| M2b, credentials | `m2/credentials` | [plan](plans/2026-11-30-m2b-credentials.md) | [ledger](ledgers/m2b-credentials.md) | merged into `main` ([#3](https://github.com/fmsouza/droidless/pull/3)) |
| M3, the Play API client | `m3/play-api` | [plan](plans/2026-12-01-m3-play-api.md) | [ledger](ledgers/m3-play-api.md) | merged into `main` ([#4](https://github.com/fmsouza/droidless/pull/4)); its acceptance run waits on the owner |
| M4, listing as files | `m4/listing` | [plan](plans/2026-12-01-m4-listing.md) | [ledger](ledgers/m4-listing.md) | merged into `main` ([#5](https://github.com/fmsouza/droidless/pull/5)); its acceptance run waits on the owner |
| M5, release | `m5/release` | [plan](plans/2026-12-01-m5-release.md) | [ledger](ledgers/m5-release.md) | merged into `main` ([#6](https://github.com/fmsouza/droidless/pull/6)); its acceptance run waits on the owner |
| M7, build and sign | `m7/build-sign` | [M7a](plans/2026-12-01-m7a-build-sign.md), [M7b](plans/2026-12-01-m7b-docker.md) | [M7a](ledgers/m7a-build-sign.md), [M7b](ledgers/m7b-docker.md) | merged into `main` ([#7](https://github.com/fmsouza/droidless/pull/7)): M7a (build and sign; the user docs are [setup](../setup.md), [build](../build.md) and [signing](../signing.md)) and M7b (Docker; [docker](../docker.md), [systems](../systems.md)); the acceptance runs wait on the owner |
| M8, other project types | `m8/project-types` | [plan](plans/2026-12-02-m8-project-types.md) | [ledger](ledgers/m8-project-types.md) | merged into `main` ([#8](https://github.com/fmsouza/droidless/pull/8)): overlays, React Native/Expo, Tauri, the Cargo shell, kit images, every type in Docker (the user docs are [overlays](../overlays.md), [react-native](../react-native.md), [tauri](../tauri.md) and [cargo](../cargo.md)); the [acceptance run](../acceptance-m8.md) waits on the owner |
| M9, monetization and operations | `m9/monetization` | [plan](plans/2026-12-02-m9-monetization.md) | [ledger](ledgers/m9-monetization.md) | merged into `main` ([#9](https://github.com/fmsouza/droidless/pull/9)): products, subscriptions, orders, vitals, reports, recovery, device tiers, notifications (the user docs are [monetization](../monetization.md), [orders](../orders.md), [vitals](../vitals.md), [reports](../reports.md), [recovery](../recovery.md) and [notifications](../notifications.md)); the [acceptance run](../acceptance-m9.md) waits on the owner |
| M10, distribution | `m10/distribution` | [plan](plans/2026-12-02-m10-distribution.md) | [ledger](ledgers/m10-distribution.md) | merged into `main` ([#10](https://github.com/fmsouza/droidless/pull/10)): release archives for five systems, `install.sh` and `install.ps1`, the package and nightly workflows, attestation (the user docs are [get-started](../get-started.md), [install](../install.md), [uninstall](../uninstall.md), [ci](../ci.md) and [maintainers](../maintainers.md)); the [acceptance run](../acceptance-m10.md) and the first release wait on the owner |
| M6, the Play Console steps | `m6/console` (worktree `.worktrees/m6`) | [design](specs/2026-12-03-m6-console-automation-design.md), [plan](plans/2026-12-03-m6-console.md) | [ledger](ledgers/m6-console.md) | in progress: Tasks 1–20 and 22 done, Task 21 skipped (the Console session on Windows moves to M6b); `live-check --web` passed on 2026-12-04 (19 rows, exit 0); the whole-branch review next; its [acceptance run](../acceptance-m6.md) waits on the owner. The owner's Hybrid choice (2026-12-03) is M0's go |

The milestone in progress is the last row whose state is not "complete". Its ledger's last lines
say what was dispatched last: a `dispatched` line with no `complete` line after it is the task to
resume. Look at `git log` on its branch for commits made after that line.

The whole-branch reviews and their re-reviews: M2a [review](ledgers/m2a-secrets-final-review.md),
[re-review](ledgers/m2a-secrets-final-rereview.md); M2b [review](ledgers/m2b-credentials-final-review.md),
[re-review](ledgers/m2b-credentials-final-rereview.md); M3 [review](ledgers/m3-play-api-final-review.md),
[re-review](ledgers/m3-play-api-final-rereview.md); M4 [review](ledgers/m4-listing-final-review.md), [re-review](ledgers/m4-listing-final-rereview.md); M5 [review](ledgers/m5-release-final-review.md), [re-review](ledgers/m5-release-final-rereview.md); M7a [review](ledgers/m7a-build-sign-final-review.md), [re-review](ledgers/m7a-build-sign-final-rereview.md); M7b [review](ledgers/m7b-docker-final-review.md), [re-review](ledgers/m7b-docker-final-rereview.md).
The pre-flight scans:
[M2a](ledgers/m2a-secrets-preflight.md), [M2b](ledgers/m2b-credentials-preflight.md),
[M3](ledgers/m3-play-api-preflight.md), [M4](ledgers/m4-listing-preflight.md), [M5](ledgers/m5-release-preflight.md),
[M7a](ledgers/m7a-build-sign-preflight.md), [M7b](ledgers/m7b-docker-preflight.md),
[M6](ledgers/m6-console-preflight.md).
Work on an issue between milestones: the web session's timeout and trace
([#25](https://github.com/fmsouza/droidless/issues/25)),
[design](specs/2026-12-15-web-session-timeout-design.md), [plan](plans/2026-12-15-web-session-timeout.md).
Every program-level ruling, the planning history and the full list of rulings per milestone are
in the [program log](program-log.md). Every ruling made on the owner's behalf, gathered from the log
and every ledger into one page, is in [rulings](rulings.md).

## Resuming after a crash

1. Read this page, `AGENTS.md`, and the ledger of the milestone in progress.
2. `git status` and `git log --oneline -15` on its branch. Uncommitted changes belong to a task
   that was running: compare them with that task's brief, and either let a fresh implementer
   finish them or `git stash` them and redispatch.
3. The scratch workspace `.superpowers/sdd/<plan>/` (git-ignored) holds briefs, reports, reviews
   and review packages; `progress.md` there is a link to the tracked ledger. If the workspace is
   gone, recreate it with the skill's `sdd-workspace` script and re-link the ledger; briefs are
   re-extracted from the plan.
4. Check for agents left running from the old session (`pgrep -fl droidless`, `pgrep -fl cargo`)
   and stop only those you can tie to droidless by PID and command line.
5. Continue the loop from the task the ledger names, and keep this page's "Where it stands" table
   current when a milestone changes state.

## Waiting on the owner

Collected here and sent as one message at the very end:

- M0 Tasks 3–7: sign in to the Console, captures, replay, the test app, the go/no-go for M6.
- A service account invited to the Play developer account; every acceptance run against the
  real account and a real Cloud project.
- The milestone 2 acceptance run (M2b plan, Task 22's last step), recorded in its own pull request as
  `docs/acceptance-m2.md`: import a real key; `api` POST/GET/DELETE of an edit on the test app;
  `session` asking once; `cloud bootstrap --dry-run` against a scratch project, with and without
  `x-goog-user-project`, and whether Resource Manager answers 403 for a project that does not exist;
  one workload identity run from a scratch GitHub repository, with the repository typed in other
  capitals than GitHub's to see whether STS accepts it.
- The milestone 3 acceptance run (M3 plan, Task 22), recorded by the owner in `docs/acceptance-m3.md`
  (the scope line, a `# | Criterion | Result` table, the steps, what was not checked), in its own pull
  request. On the test app only:
  - A1. CI green on the four runners, `gen-api-check` in `hygiene`, and `api-drift.yml` run once by
    hand (`workflow_dispatch`): no issue when nothing changed.
  - A2. `droidless apps list`: does it list the test app? (roadmap question 3; record what it lists.)
  - A3. `apps show`; `apps update --email <other>` then back; `--dry-run` first.
  - A4. `tracks list`, `tracks show internal`.
  - A5. `live-check --app <test app> --developer <id>`: every check ok, no `changed` field.
  - A6. Only with the owner's yes (a track cannot be deleted through the API):
    `tracks create <name> --dry-run`, then for real; confirm in Play Console that it is a closed
    testing track (roadmap question 1).
  - A7. `testers list --track internal`; `testers add --track internal <a Google Group>`, then
    `testers remove`; confirm in the Console; try one personal address and record Google's answer
    (roadmap question 2).
  - A8. A second bundle in a draft release on the internal track, with `droidless api`: open an
    edit; `api POST /upload/androidpublisher/v3/applications/<app>/edits/<id>/bundles --upload app.aab --resumable`;
    `api PUT …/edits/<id>/tracks/internal --input release.json` (`status: draft`); `api POST …:commit`.
    Record whether Google's session address was on `androidpublisher.googleapis.com` (Task 4's rule).
    Then `builds list`, `builds wait <code>`, `builds show <code>`, `builds download <code> --out x.apk`,
    `builds symbols upload <code> --file mapping.txt`. Record whether `builds download` through the
    `/download/` path returned the APK's bytes (not a JSON document), and whether `builds wait` saw
    `generatedapks.list` answer 404 while the bundle was processing.
  - A9. Edit closed by another change: open an edit with `api POST …/edits`, run
    `apps update --email …` (which commits), then `api POST …/edits/<first>:commit`; record Google's
    commit status, reason and message text (the commit-fix rule of Task 11 matches on it), and which
    status `edits.get` of the first edit answers (Task 11 counts 400, 404 and 410 as closed).
  - A10. `users list`; `users show <the service account>`; record the format Google returns for a
    user's `expirationTime` (`users update` compares it as text). Not run unless the owner gives a
    scratch address: `users invite`, `update`, `remove`, `grants set`, `grants remove` (an invitation
    emails a real person); with it, also run `users remove` with the address in other capitals and
    record whether Google finds the user (`remove` sends the address as typed).
  - A11. `reviews list` (expected empty). Not checked: `reviews reply` (no reviews), the in-review
    refusal of a commit (the test app is never in review), Windows against the real account (M10).
- The milestone 4 acceptance run (M4 plan, Task 16), recorded by the owner in `docs/acceptance-m4.md`
  (the scope line, a `# | Criterion | Result` table, the steps, what was not checked), in its own pull
  request. On the test app only, in a scratch checkout:
  - B1. CI green on the four runners. `live-check --app <test app> --developer <id>`: every check
    ok, including the listings and the icon (D29).
  - B2. `store pull --app <test app>` into an empty project: record the files, an image address's
    host, whether `play/media.lock` was written (settle question 1), and the host's answer to `=s0`
    (format, re-encoding, any redirect; if WebP, add `Accept: image/png, image/jpeg` to the fetch).
  - B3. `store push --dry-run`, then `store push`: nothing to send (the roadmap's "pull, then push
    sends nothing").
  - B4. In a second language: change the full description and two screenshots (new PNG files).
    `push --dry-run` shows exactly those (one text field, two positions); `push` sends them;
    `pull` gives them back with no diff in git. Record whether `play/media.lock` gained entries
    (settle question 1), the pixel size of a pulled screenshot against the uploaded one (D4) and the
    host's format again (pre-flight N1).
  - B5. Text limits (settle question 4): a 30-character title with a character outside the BMP
    through `push`; a 31-character title through `droidless api PUT …/listings/<lang>` in an edit
    (then delete the edit); record Google's answers.
  - B6. Image rules: one screenshot breaking a warning rule (a 3:1 ratio) through `push`; record
    Google's answer (whether D8's warnings should be errors).
  - B7. Data safety (settle question 3): export the form in Play Console,
    `store data-safety pull --from <export>`, then `store data-safety push`; record Google's answer
    and whether the export starts with a BOM.
  - B8. `push --prune --dry-run` against a locale that exists only on Play, if the test app has
    one; otherwise not checked.
  - B9. From M3's A10, only with a scratch address the owner gives: `users update --expires` twice
    (the second sends nothing, D26); `users remove` with the address in other capitals (D25).
  - B10. Any `429` seen during B2–B4 (D10); one reopens the rate limiter.
  - Not checked: the `[web]` parts (M6); a push that sends changes to review (the test app is never
    in review); the api-drift single comment (needs a real drift); Windows against the real account
    (M10), and `fs::rename`, `remove_tree` of directories and pull's swap on Windows until the first
    push runs GitHub's Windows leg.
- The milestone 5 acceptance run (M5 plan, Task 15), recorded by the owner in `docs/acceptance-m5.md`
  (the scope line, a `# | Criterion | Result` table, the steps, what was not checked), in its own pull
  request. The commands are in [releases](../release.md) and [provision](../provision.md). On the test
  app only:
  - C1. CI green on the four runners. `live-check --app <test app>`: every check ok, including the
    internal releases.
  - C2. `next-build --app <test app>`: record it against the highest code Play Console shows.
  - C3. A full internal release from an existing signed bundle you built:
    `upload <file.aab> --track internal` (with `play/release-notes/` in two languages). Record:
    whether the bundle went resumable (over 5 MiB), whether Play's `sha256` equalled the file's
    (D17), `release status --track internal` after it (D9's state), whether an earlier internal
    release was kept or retired (D10), and what `tracks list` calls the internal track (D31).
  - C4. The reading of that bundle against `bundletool dump manifest` and `bundletool dump config`
    (or Android Studio's APK Analyzer), run by you with your own tools: package, version code, SDK
    levels, `PAGE_ALIGNMENT_*`, the 16 KB result (D5); the signer's SHA-256 against the upload key
    certificate on the Console's app signing page (D23).
  - C5. `upload` of the same file again: `reused: true`, no upload (D17).
  - C6. Rollout on a closed track: `release promote --from internal --to alpha --status inProgress --fraction 0.2`,
    then `rollout set 0.5`, `halt`, `resume`, `complete`, with `release status --track alpha` after
    each. Record Google's answer to a staged rollout off production, the lifecycle states, and
    whether the earlier alpha release survived each write (D10). If it arises (a rejection of a
    release), also record whether Play accepts the same version code again after a rejection
    (`submit` sends it again, D22).
  - C7. `release notes --track alpha` with a 500-character note holding a character outside the
    BMP; record Google's answer.
  - C8. `release submit --dry-run --version-code <code from C3>`: the real gaps of the test app.
    Record each check's result against the Console's dashboard tasks; nothing is sent. Under
    `--version-code` only `bundle-version-code` of the bundle checks runs, so the file's checks
    (package, debuggable, target API, 16 KB, signed) read `null`. If a release of the test app was
    rejected, record here too whether Play accepts the same version code again.
  - C9. `testing share <file.aab>`: record whether internal app sharing had to be switched on in
    the Console, whether the link installs, and whether the answer's `sha256` equals the file's.
  - C10. `provision plan` with a `droidless.yml` naming one closed track and one group; then, only
    if you agree, `provision apply`; a second `plan` shows nothing to do; a group added in the
    Console shows as drift. Record what Google answered for opening an edit on a package that does
    not exist (403 or 404, D26), and whether Play accepts adding groups to a closed track created
    in the same edit (`apply` does the two in one edit).
  - C11. Only if you have a bundle targeting below 36: `upload` to internal; record Google's
    answer (D8). Otherwise not checked.
  - Not checked: a real production submission (the test app is not sent to review); the
    `NOT_SENT_FOR_REVIEW` resume (D22) unless it arises; the `[web]` checklists' Console paths
    beyond the ones visited; Windows against the real account (M10).
- The milestone 7a question (M7a plan, D33): whether GitHub's CI may build the sample with the runner
  image's preinstalled Android SDK, whose licences the image's maintainers accepted. Using it
  accepts those licences in the owner's name, so only the owner decides. To say yes, set the
  repository variable `DROIDLESS_CI_ANDROID_SDK` to `accepted`; until then the `sample` job stays
  skipped and E5 below is the sample's build proof.
- The milestone 7a acceptance run (M7a plan, Task 19), recorded by the owner in `docs/acceptance-m7a.md`
  (the scope line, a `# | Criterion | Result` table, the steps, what was not checked), in its own pull
  request. The commands are in [setup](../setup.md), [build](../build.md) and [signing](../signing.md).
  On the owner's Mac and the test app only:
  - E1. CI green, including `real-jdk` on three systems; `sample` too if the owner has set the
    variable.
  - E2. `droidless setup` in `samples/hello-gradle`: record the SDK and JDK it finds and their
    sources against Android Studio's settings.
  - E3. `droidless setup --download --sdk <a scratch directory>`: the owner reads and accepts both
    licence gates themself. Record the download link and size, whether the hash matched (D4), what
    `sdkmanager`'s prompts looked like, and which packages it installed.
  - E4. `signing upload-key import <the owner's upload keystore>`, typing the passwords; `signing
    upload-key show`: the SHA-256 against the upload key certificate on the Console's app signing
    page.
  - E5. `droidless run samples/hello-gradle` on the owner's own SDK (the sample's build proof while
    CI's `sample` job waits, D33): a new build on the test app's internal track with the code
    `next-build` gave. Record whether the sample's release signing config was switched off
    (D12), the Gradle and AGP versions (the sample uses Gradle 9.6.0 and AGP 9.5.3), whether AGP
    tried to download anything (D6): run once with a platform missing from the scratch SDK.
  - E6. Play accepted the bundle signed with SHA256withRSA (D21): record `builds list` afterwards.
  - E7. The two steps: `run --to check`, then `run --from sign`: one more build (code + 1).
  - E8. Ctrl-C during `sign` (a slow `jarsigner` is not needed: Ctrl-C right after the "Signing"
    line): no `droidless-sign-*.p12` left in the runtime directory; then `kill -9` during `sign` and
    run `sign` again: the sweep removes the stale file.
  - E9. `inspect` on a bundle from `builds download`, on an APK from the same, and on the bundles of
    E5: compare with `bundletool dump manifest` / `aapt2 dump badging` run by the owner; record any
    signer droidless could not parse (D37).
  - E10. `signing upload-key create --entry DROIDLESS_SCRATCH_KEYSTORE`, `export`, then
    `keytool -printcert -file` on the export: RSA 4096, validity, alias (D19); then
    `secrets rm DROIDLESS_SCRATCH_KEYSTORE` and its `_PASSWORD`.
  - E11. JDK 17 builds AGP 9.5's sample (D10): record the JDK used.
  - Not checked: `signing enroll` and `rotate` (irreversible, need a Cloud KMS key); Windows
    `sign` against the real account (CI's `real-jdk` covers the tools); an NDK project (M8's samples).
  - Milestone 8 fixed the init script's switching of Gradle's signing off (commit 6314a74): it had
    failed on AGP 9.5.3, where the DSL's `signingConfig = null` is ambiguous in Groovy, so it now
    calls the DSL's own `setSigningConfig(ApkSigningConfig)` by reflection and throws a
    `GradleException` if a signing config remains. The E-criteria above that build the sample (E5, E7
    and E11) exercise that fix on a real Gradle and AGP for the first time.
- The milestone 8 acceptance run (M8 plan, Task 11), recorded by the owner in
  [`docs/acceptance-m8.md`](../acceptance-m8.md) (the scope line, a `# | Criterion | Result` table, the
  steps, what was not checked), in its own pull request. The commands are in [overlays](../overlays.md),
  [react-native](../react-native.md), [tauri](../tauri.md), [cargo](../cargo.md) and
  [docker](../docker.md). On the owner's Mac and the test app only:
  - G1. CI green, the `image` job building and scanning the base and the three kits; the `sample`
    matrix (`hello-gradle`, `hello-tauri`, `hello-cargo`; the react-native samples wait for the
    runner's `cmake;3.22.1`, D19) too if the owner has set `DROIDLESS_CI_ANDROID_SDK`.
  - G2. `droidless setup` in each sample (and `--config` for the two overlays) lists the tools (D12)
    ready; record what it found.
  - G3. `setup --download` on the owner's SDK for `hello-react-native` and `hello-cargo`: the owner
    accepts the licences; record which NDK and CMake packages were installed and whether Gradle then
    asked for another CMake than 3.22.1 (D7, unverified).
  - G4. `run --project samples/hello-expo --to check --version-code 1`: record the prebuild's
    duration, whether Expo asked for anything, any login or token prompt, and the hosts it reached
    (the Expo prebuild question, D9).
  - G5. `run --project samples/hello-react-native --to check --version-code 1`: green without
    `debug.keystore` proves signing off (D18).
  - G6. `run --config samples/hello-tauri/hello-tauri.overlay.yml --to check --version-code 1`:
    record whether D13's check passed (the init.d hook took effect), whether Tauri wrote a
    `local.properties`, and that `git status samples/hello-tauri` is clean.
  - G7. `run --config samples/hello-cargo/hello-cargo.overlay.yml --to check --version-code 1`:
    record the 16 KB result (`check`), and, with the owner's own `bundletool`, that the app starts
    on a device or emulator.
  - G8. The same four with `--docker` after `setup --docker --download` (the owner accepts): record
    each kit's build time under emulation, whether an in-place `node_modules` volume kept the Mac's
    `node_modules` untouched (`ls` before and after), and the sign container on the base image.
  - G9. Overlay rules: a second overlay file of the same name pointing elsewhere is refused (19); a
    file deleted from the source disappears from the work copy on the next `prepare`.
  - G10. **The owner chooses one real app per type** (react-native, tauri, cargo) and runs each to
    `check`, through an overlay or a `droidless.yml`; record the app, the type, the command and the
    result. droidless's plan does not choose them.
  - G11. Only if the owner wants: `run --config samples/hello-cargo/hello-cargo.overlay.yml` to the
    test app's internal track (code from `next-build`).
  - G12. `samples/hello-gradle` built with droidless's init script on the plan's Android Gradle
    plugin floor, 8.0, which was never run (the script is only known on AGP 9.5.3).
  - Not checked: native Linux builds (CI's gated job, if enabled), Windows (never builds), bun,
    GameActivity and `libc++_shared`, Tauri with `cargo tauri` in Docker (refused), monorepo
    workspaces' nested `node_modules` in Docker in place, Podman.
- The milestone 9 acceptance run (M9 plan, Task 13), recorded by the owner in
  [`docs/acceptance-m9.md`](../acceptance-m9.md) (the scope line, a `# | Criterion | Result` table, the
  steps, what was not checked), in its own pull request. The commands are in
  [monetization](../monetization.md), [orders](../orders.md), [vitals](../vitals.md),
  [reports](../reports.md), [recovery](../recovery.md) and [notifications](../notifications.md). On the
  test app only, every write first with `--dry-run`:
  - H1. CI green on the four runners; `just gen-api-check` green with both documents; `api-drift.yml`
    run once by hand: no issue for either document; `live-check` ok with `catalog` and `vitals` (D26).
  - H2. `pricing convert 4.99 USD`: record the regions version Google answers (D4).
  - H3. A subscription from files (`play/subscriptions/droidless_test.yml`: one auto-renewing monthly
    base plan priced in the US, one free-trial offer); `store push --only subscriptions --dry-run`,
    then `store push`; `subscriptions show droidless_test`. Record whether one
    `patch?allowMissing=true` created it with its base plan (D7), and whether a second base plan added
    later through `patch` with `updateMask=basePlans` is accepted.
  - H4. `store pull --only subscriptions`, then `git diff play/` is empty and `store push` sends
    nothing (D6).
  - H5. `state: INACTIVE` on the base plan; push asks (D8); yes; `subscriptions show` reads
    `INACTIVE`. Then `--prune` of the offer: record Google's answer to deleting an offer that was
    active.
  - H6. Only if the test app's bundle holds the billing permission: a one-time product from a file,
    pull, push sends nothing; whether a product made earlier through `inappproducts` appears in
    `products list` (D1).
  - H7. `vitals freshness crash`, `vitals query crash`, `vitals anomalies`, `errors issues`: the
    answers and any 403 (D9).
  - H8. `reports list --bucket <the owner's bucket>`, then `reports download` of one file: the names
    seen against D12's folders, and the file's encoding.
  - H9. `orders show` of a licence tester's order ID, if there is one; `voided list`.
  - H10. `recovery list`, `recovery create --dry-run`; a real create and `cancel` only with the owner's
    yes; the statuses seen.
  - H11. `device-tiers list`, `device-tiers create --dry-run`; a real create only with the owner's yes
    (it can never be deleted, D18).
  - H12. `notifications setup --cloud-project <p> --dry-run`, then for real with the owner's yes; the
    owner does the Console step and Send Test Message; whether 409 or 200 came back for an existing
    topic, and whether the grant was needed.
  - H13. `promo-codes`, `integrity show`, `inbox list` exit 24 with their checklists; a failing
    `run --project <dir> --app <pkg> --to check` prints a hint with both (the M8 fix).
  - H14. `orders show` with 1000 order IDs is one `batchGet` URL of about 34 KB: whether Google
    accepts it.
  - Not checked: purchases and refunds without a real order; `purchases defer` and `revoke` (no live
    subscription); `recovery deploy` (it reaches users); Windows against the real account (M10).
- The milestone 9 questions for the owner:
  - Play Billing and a payments profile on the developer account, which H3 and H6 need; and whether
    the test app's bundle holds the billing permission (H6).
  - The report bucket's ID (Play Console › Download reports), and whether the service account has
    "View app information" and "View financial data" set to Global (H7, H8).
  - The Google Cloud project and topic name for real-time developer notifications (H12).
  - Whether `recovery create` and `device-tiers create` may run for real on the test app (H10, H11):
    a device tier config can never be deleted.
  - The regions version `pricing convert` answers (H2), to write into the catalog files.
- The milestone 7b question (M7b pre-flight 18): whether droidless should mount a container-only
  `local.properties` over the project's, naming `/opt/android-sdk`, instead of refusing a Docker build
  whose `local.properties` names an SDK. The spec (lines 605–607) says droidless writes no
  `local.properties` and stops, so M7b refuses and tells the user to remove `sdk.dir`, which Android
  Studio writes back whenever it opens the project. An overlay would leave the user's file untouched
  and spare that round trip, at the cost of a spec change and one more mount. Only the owner decides.
- The milestone 7b acceptance run (M7b plan, Task 5), recorded by the owner in `docs/acceptance-m7b.md`
  (the scope line, a `# | Criterion | Result` table, the steps, what was not checked), in its own pull
  request. The commands are in [docker](../docker.md) and [systems](../systems.md). On the owner's Mac
  (colima or Docker Desktop) and the test app only:
  - F1. CI's `image` job green, its self-test included, both bases.
  - F2. `setup --docker --image-only`, then `scripts/check-image-sdk-free.sh` on the owner's image.
  - F3. `setup --docker --download` in `samples/hello-gradle`: the owner accepts both gates
    themself; record how Google's prompt looked through Docker's terminal and the time taken under
    emulation.
  - F4. `run --docker samples/hello-gradle`: a new build on the internal track. Record whether AGP
    wrote into the read-only pack or complained (D5), and the build time.
  - F5. The two steps in Docker: `run --docker --to check`, then `run --docker --from sign`.
  - F6. During F4's sign container, `docker inspect` of it (from another terminal) shows no password
    in `Config.Env` or `Args` (D11).
  - F7. `clean --all` with the pack kept (decline the second question), then `docker volume ls`.
  - Not checked: a Linux host's `--user` mapping, rootless Docker and Podman (CI's `sample` job is
    native, not Docker); a user's own `image:`.
- Settled by M10 D15: whether the GitHub trust that `cloud bootstrap --github` sets up should pin
  the repository's numeric ID (`repository_id`) instead of its name, so a repository deleted and
  recreated under the same name does not inherit it (M2b final review, D2). It pins both now: the
  ID is pasted with `--github-repository-id`, and `api.github.com` stays off the allowed hosts.
- The milestone 10 acceptance run, I2–I10 (M10 plan, Task 9), recorded in
  [`docs/acceptance-m10.md`](../acceptance-m10.md) (the scope line, a `# | Criterion | Result` table,
  the steps, what was not checked), in its own pull request. I1 is CI on the milestone's pull
  request; I2, the dry run of `nightly.yml`, publishes nothing and the controller may run it after
  the merge. The owner runs I3–I10 on the owner's Mac, a Windows machine and a clean Linux machine:
  I3 the macOS install from a `file://` release, I4 Windows against the real account, I6 the
  installers from the published release, I7 `gh attestation verify` on the eight assets, I8 the
  release binaries' strings, I9 the next night releasing nothing, I10 `cloud bootstrap --github …
  --github-repository-id … --dry-run` and, with the owner's yes, one workload identity run (M2's
  STS question). The commands are in [install](../install.md), [uninstall](../uninstall.md),
  [security](../security.md) and [maintainers](../maintainers.md).
- The milestone 6 acceptance run (M6 plan, Task 22), recorded in
  [`docs/acceptance-m6.md`](../acceptance-m6.md), on the app Task 8 named: `auth status`; a pull of
  the declarations and settings, then a push that sends nothing; on the owner's yes, the privacy
  policy changed and back, one tag off and on (by hand: tags are read only), an email list on the
  internal track and off; `release review status`. `live-check --web` passed on 2026-12-04.
  `apps create` and `release review send` run only on the owner's yes. Its "Open items" list what
  the first live writes must record; Task 8's 24-hour and 7-day session readings are pending too.
- Whether and when to plan milestone 6b: the `[web]` commands M6 left as checklists, and the
  Console session on Windows ([the list](specs/2026-11-30-droidless-design.md#commands)).
- Done 2026-12-02: the first release, [v0.1.0](https://github.com/fmsouza/droidless/releases/tag/v0.1.0)
  (M10 I5), dispatched on the owner's yes; from now on the schedule releases whenever a version is due.
- The samples' Dependabot alerts (M10 D16): the alerts on the npm packages of
  `samples/hello-expo`, `hello-react-native` and `hello-tauri` are samples, not shipped code
  (`SECURITY.md`). Dismiss them as such, or add a repository auto-triage rule on the samples'
  manifest paths; droidless changes no alert state.
- Done 2026-12-02: the sentence that the first release waits on the maintainer (M10 D19) is gone from
  every page that carried it.
- The real Keychain contract run; `xss-lock` on a Linux desktop; the Keychain re-asking after an
  upgrade.
- Windows: installing an MSVC SDK locally would need Microsoft's licence, so Windows is checked by
  GitHub's runner only.
- The Play API usage-instructions concern recorded in the [program log](program-log.md).

## Done in M10

What the release milestone left for the packaging and release of droidless itself, and where M10
did it:

- The third-party notices gain the vendored `.proto` files of `droidless-artifact`
  (`Resources.proto`, `Configuration.proto`, `config.proto`, with `proto/NOTICE` and
  `SOURCES.txt`) and `flate2`: `scripts/third-party-licenses.py` writes each archive's
  `share/droidless/licenses/` (Task 2, D7).
- `versions.env` reached outside `droidless-core` with `include_str!`, so `cargo package` failed: it
  moved to `crates/droidless-core/versions.env`, and `hygiene` runs `cargo package -p droidless-sys
  -p droidless-core` (`just package-check`) (Task 0.1, D14).
- The SDK and JDK pins in `versions.env` (`SDK_*`, `JDK_MIN`) moved with it, the same fix, once
  (Task 0.1, D14).
- The sample's Gradle wrapper jar (`samples/hello-gradle/gradle/wrapper/gradle-wrapper.jar`): the
  samples ship in no archive, so it is not on the notices list (Task 2, D7; `SECURITY.md`, "The
  samples").
- `gradle-wrapper.jar` and `gradlew` of `crates/droidless-build/shell/`, embedded in droidless: on
  the notices list, from `crates/droidless-build/shell/SOURCES.txt` with the Apache-2.0 text
  (Task 2, D7). The kits' downloads are made on the user's machine and still named in the image
  docs ([docker](../docker.md#the-kits)).
- The Dependabot alerts on the samples' npm packages: droidless changes no alert state;
  `.github/dependabot.yml` says why the samples have no entry, and the alerts wait on the owner
  above (D16).
