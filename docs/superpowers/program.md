[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |# The droidless program: goal, strategy and where it stands
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |This page is how an agent picks the work up again after a session ends or crashes. Read it
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |first, then the ledger of the milestone in progress. Trust the ledgers and `git log` over any
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |memory of a past session.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |## The goal
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |Build droidless: one Rust command-line tool for the whole life of an Android app on Google Play,
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |from creating the app to submitting it, with every Play Store management feature controllable
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |from the command line. It recreates the xless concept, which does this for Apple's App Store,
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |for Android. The [design](specs/2026-11-30-droidless-design.md) says what it does and why; the
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |[roadmap](plans/2026-11-30-roadmap.md) splits it into milestones.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |## The owner's standing instructions
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- Do every milestone in order, with subagents, without stopping. Ask the owner only when nothing
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  else works, and collect every owner input for one message at the very end.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- Each milestone is a pull request on [fmsouza/droidless](https://github.com/fmsouza/droidless),
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  squash-merged into `main` once `ci` and `title` pass.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- Never sign in, type credentials or click in the Play Console or Google Cloud for the owner; never
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  accept a licence or terms of service for them; never touch the real macOS Keychain from a test.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- Never commit the spike's captures or browser profile (`spikes/console/{captures,profile}`).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- No attribution lines in commits or pull requests; Conventional Commits.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |## How the work runs
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |Each milestone has a plan in `plans/`, executed with the superpowers
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |`subagent-driven-development` skill:
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |1. A most-capable-model subagent writes or refreshes the plan from the spec, the roadmap and the
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   code as it stands. The controller runs a pre-flight conflict scan and records a ruling for each
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   conflict in the ledger, then applies the rulings to the plan text.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |2. Per task: extract the brief (`task-brief PLAN N`), dispatch an implementer (it reads
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   [the implementer contract](agents/implementer-contract.md)), package the diff
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   (`review-package PLAN BASE HEAD`), dispatch a reviewer ([contract](agents/reviewer-contract.md)).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   Spec ❌ or any Critical/Important finding starts the fix loop: rounds 1–3 resume the same
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   implementer, rounds 4–5 go to a stronger model, cap 5; each round ends with a scoped re-review
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   ([contract](agents/re-reviewer-contract.md)). Minors go to the ledger as deferred.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |3. After the last task: one whole-branch review on the most capable model
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   ([contract](agents/final-reviewer-contract.md)), one fix wave, one scoped re-review. Its
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   "later milestone" items are routed into the next plans.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |4. Push, open the milestone's pull request, fix CI on the branch, squash-merge, and start the next
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   milestone's branch from the new `main`.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |The controller decides instead of asking (a "ruling"): every decision goes in the ledger as
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |`Ruling: <what> — <why> — <cost if wrong>`. Only an irreversible or security-sensitive action, an
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |outward side effect the owner has not authorised, or a plan too broken to guess stops the run.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |The local gate is `just check`. Linux runs in Docker on colima (`rust:1.100-slim`, always
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |`--init`; add `--security-opt seccomp=unconfined -e CI=1` for kernel-keyring tests). Windows is
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |checked by `cargo clippy --target x86_64-pc-windows-msvc` until a crate depends on `ring`, and by
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |GitHub's Windows runner after that.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |## Where it stands
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) || Milestone | Branch | Plan | Ledger | State |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) ||---|---|---|---|---|
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) || M0, the Console spike | `spike/console` (worktree `.worktrees/spike`, never pushed) | [plan](plans/2026-11-30-m0-console-spike.md) | none | Tasks 1–2 done; 3–7 need the owner's sign-in |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) || M1, the foundation | `build/foundation` | [plan](plans/2026-11-30-m1-foundation.md) | [ledger](ledgers/m1-foundation.md) | merged into `main` ([#1](https://github.com/fmsouza/droidless/pull/1)) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) || M2a, secrets | `m2/secrets` | [plan](plans/2026-11-30-m2a-secrets.md) | [ledger](ledgers/m2a-secrets.md) | merged into `main` ([#2](https://github.com/fmsouza/droidless/pull/2)) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) || M2b, credentials | `m2/credentials` | [plan](plans/2026-11-30-m2b-credentials.md) | [ledger](ledgers/m2b-credentials.md) | merged into `main` ([#3](https://github.com/fmsouza/droidless/pull/3)) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) || M3, the Play API client | `m3/play-api` | [plan](plans/2026-12-01-m3-play-api.md) | [ledger](ledgers/m3-play-api.md) | merged into `main` ([#4](https://github.com/fmsouza/droidless/pull/4)); its acceptance run waits on the owner |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) || M4, listing as files | `m4/listing` | [plan](plans/2026-12-01-m4-listing.md) | [ledger](ledgers/m4-listing.md) | merged into `main` ([#5](https://github.com/fmsouza/droidless/pull/5)); its acceptance run waits on the owner |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) || M5, release | `m5/release` | [plan](plans/2026-12-01-m5-release.md) | [ledger](ledgers/m5-release.md) | merged into `main` ([#6](https://github.com/fmsouza/droidless/pull/6)); its acceptance run waits on the owner |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) || M7, build and sign | `m7/build-sign` | [M7a](plans/2026-12-01-m7a-build-sign.md), [M7b](plans/2026-12-01-m7b-docker.md) | [ledger](ledgers/m7a-build-sign.md) | in progress: Tasks 0–19 done (the user docs are [setup](../setup.md), [build](../build.md) and [signing](../signing.md)); M7a's whole-branch review, fix wave and re-review are done; M7b (Docker) is next, on the same branch and pull request; its acceptance run waits on the owner |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) || M8, M9, M10 | not yet | not yet written | | each gets a plan first |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) || M6 | not yet | | | only on the M0 spike's go |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |The milestone in progress is the last row whose state is not "complete". Its ledger's last lines
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |say what was dispatched last: a `dispatched` line with no `complete` line after it is the task to
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |resume. Look at `git log` on its branch for commits made after that line.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |The whole-branch reviews and their re-reviews: M2a [review](ledgers/m2a-secrets-final-review.md),
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |[re-review](ledgers/m2a-secrets-final-rereview.md); M2b [review](ledgers/m2b-credentials-final-review.md),
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |[re-review](ledgers/m2b-credentials-final-rereview.md); M3 [review](ledgers/m3-play-api-final-review.md),
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |[re-review](ledgers/m3-play-api-final-rereview.md); M4 [review](ledgers/m4-listing-final-review.md), [re-review](ledgers/m4-listing-final-rereview.md); M5 [review](ledgers/m5-release-final-review.md), [re-review](ledgers/m5-release-final-rereview.md); M7a [review](ledgers/m7a-build-sign-final-review.md), [re-review](ledgers/m7a-build-sign-final-rereview.md).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |The pre-flight scans:
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |[M2a](ledgers/m2a-secrets-preflight.md), [M2b](ledgers/m2b-credentials-preflight.md),
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |[M3](ledgers/m3-play-api-preflight.md), [M4](ledgers/m4-listing-preflight.md), [M5](ledgers/m5-release-preflight.md),
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |[M7a](ledgers/m7a-build-sign-preflight.md), [M7b](ledgers/m7b-docker-preflight.md).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |Every program-level ruling, the planning history and the full list of rulings per milestone are
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |in the [program log](program-log.md).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |## Resuming after a crash
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |1. Read this page, `AGENTS.md`, and the ledger of the milestone in progress.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |2. `git status` and `git log --oneline -15` on its branch. Uncommitted changes belong to a task
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   that was running: compare them with that task's brief, and either let a fresh implementer
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   finish them or `git stash` them and redispatch.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |3. The scratch workspace `.superpowers/sdd/<plan>/` (git-ignored) holds briefs, reports, reviews
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   and review packages; `progress.md` there is a link to the tracked ledger. If the workspace is
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   gone, recreate it with the skill's `sdd-workspace` script and re-link the ledger; briefs are
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   re-extracted from the plan.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |4. Check for agents left running from the old session (`pgrep -fl droidless`, `pgrep -fl cargo`)
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   and stop only those you can tie to droidless by PID and command line.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |5. Continue the loop from the task the ledger names, and keep this page's "Where it stands" table
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |   current when a milestone changes state.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |## Waiting on the owner
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |Collected here and sent as one message at the very end:
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- M0 Tasks 3–7: sign in to the Console, captures, replay, the test app, the go/no-go for M6.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- A service account invited to the Play developer account; every acceptance run against the
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  real account and a real Cloud project.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- The milestone 2 acceptance run (M2b plan, Task 22's last step), recorded in its own pull request as
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  `docs/acceptance-m2.md`: import a real key; `api` POST/GET/DELETE of an edit on the test app;
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  `session` asking once; `cloud bootstrap --dry-run` against a scratch project, with and without
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  `x-goog-user-project`, and whether Resource Manager answers 403 for a project that does not exist;
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  one workload identity run from a scratch GitHub repository, with the repository typed in other
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  capitals than GitHub's to see whether STS accepts it.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- The milestone 3 acceptance run (M3 plan, Task 22), recorded by the owner in `docs/acceptance-m3.md`
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  (the scope line, a `# | Criterion | Result` table, the steps, what was not checked), in its own pull
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  request. On the test app only:
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - A1. CI green on the four runners, `gen-api-check` in `hygiene`, and `api-drift.yml` run once by
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    hand (`workflow_dispatch`): no issue when nothing changed.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - A2. `droidless apps list`: does it list the test app? (roadmap question 3; record what it lists.)
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - A3. `apps show`; `apps update --email <other>` then back; `--dry-run` first.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - A4. `tracks list`, `tracks show internal`.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - A5. `live-check --app <test app> --developer <id>`: every check ok, no `changed` field.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - A6. Only with the owner's yes (a track cannot be deleted through the API):
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `tracks create <name> --dry-run`, then for real; confirm in Play Console that it is a closed
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    testing track (roadmap question 1).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - A7. `testers list --track internal`; `testers add --track internal <a Google Group>`, then
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `testers remove`; confirm in the Console; try one personal address and record Google's answer
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    (roadmap question 2).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - A8. A second bundle in a draft release on the internal track, with `droidless api`: open an
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    edit; `api POST /upload/androidpublisher/v3/applications/<app>/edits/<id>/bundles --upload app.aab --resumable`;
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `api PUT …/edits/<id>/tracks/internal --input release.json` (`status: draft`); `api POST …:commit`.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    Record whether Google's session address was on `androidpublisher.googleapis.com` (Task 4's rule).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    Then `builds list`, `builds wait <code>`, `builds show <code>`, `builds download <code> --out x.apk`,
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `builds symbols upload <code> --file mapping.txt`. Record whether `builds download` through the
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `/download/` path returned the APK's bytes (not a JSON document), and whether `builds wait` saw
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `generatedapks.list` answer 404 while the bundle was processing.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - A9. Edit closed by another change: open an edit with `api POST …/edits`, run
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `apps update --email …` (which commits), then `api POST …/edits/<first>:commit`; record Google's
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    commit status, reason and message text (the commit-fix rule of Task 11 matches on it), and which
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    status `edits.get` of the first edit answers (Task 11 counts 400, 404 and 410 as closed).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - A10. `users list`; `users show <the service account>`; record the format Google returns for a
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    user's `expirationTime` (`users update` compares it as text). Not run unless the owner gives a
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    scratch address: `users invite`, `update`, `remove`, `grants set`, `grants remove` (an invitation
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    emails a real person); with it, also run `users remove` with the address in other capitals and
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    record whether Google finds the user (`remove` sends the address as typed).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - A11. `reviews list` (expected empty). Not checked: `reviews reply` (no reviews), the in-review
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    refusal of a commit (the test app is never in review), Windows against the real account (M10).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- The milestone 4 acceptance run (M4 plan, Task 16), recorded by the owner in `docs/acceptance-m4.md`
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  (the scope line, a `# | Criterion | Result` table, the steps, what was not checked), in its own pull
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  request. On the test app only, in a scratch checkout:
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - B1. CI green on the four runners. `live-check --app <test app> --developer <id>`: every check
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    ok, including the listings and the icon (D29).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - B2. `store pull --app <test app>` into an empty project: record the files, an image address's
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    host, whether `play/media.lock` was written (settle question 1), and the host's answer to `=s0`
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    (format, re-encoding, any redirect; if WebP, add `Accept: image/png, image/jpeg` to the fetch).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - B3. `store push --dry-run`, then `store push`: nothing to send (the roadmap's "pull, then push
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    sends nothing").
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - B4. In a second language: change the full description and two screenshots (new PNG files).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `push --dry-run` shows exactly those (one text field, two positions); `push` sends them;
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `pull` gives them back with no diff in git. Record whether `play/media.lock` gained entries
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    (settle question 1), the pixel size of a pulled screenshot against the uploaded one (D4) and the
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    host's format again (pre-flight N1).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - B5. Text limits (settle question 4): a 30-character title with a character outside the BMP
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    through `push`; a 31-character title through `droidless api PUT …/listings/<lang>` in an edit
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    (then delete the edit); record Google's answers.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - B6. Image rules: one screenshot breaking a warning rule (a 3:1 ratio) through `push`; record
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    Google's answer (whether D8's warnings should be errors).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - B7. Data safety (settle question 3): export the form in Play Console,
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `store data-safety pull --from <export>`, then `store data-safety push`; record Google's answer
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    and whether the export starts with a BOM.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - B8. `push --prune --dry-run` against a locale that exists only on Play, if the test app has
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    one; otherwise not checked.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - B9. From M3's A10, only with a scratch address the owner gives: `users update --expires` twice
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    (the second sends nothing, D26); `users remove` with the address in other capitals (D25).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - B10. Any `429` seen during B2–B4 (D10); one reopens the rate limiter.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - Not checked: the `[web]` parts (M6); a push that sends changes to review (the test app is never
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    in review); the api-drift single comment (needs a real drift); Windows against the real account
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    (M10), and `fs::rename`, `remove_tree` of directories and pull's swap on Windows until the first
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    push runs GitHub's Windows leg.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- The milestone 5 acceptance run (M5 plan, Task 15), recorded by the owner in `docs/acceptance-m5.md`
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  (the scope line, a `# | Criterion | Result` table, the steps, what was not checked), in its own pull
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  request. The commands are in [releases](../release.md) and [provision](../provision.md). On the test
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  app only:
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - C1. CI green on the four runners. `live-check --app <test app>`: every check ok, including the
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    internal releases.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - C2. `next-build --app <test app>`: record it against the highest code Play Console shows.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - C3. A full internal release from an existing signed bundle you built:
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `upload <file.aab> --track internal` (with `play/release-notes/` in two languages). Record:
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    whether the bundle went resumable (over 5 MiB), whether Play's `sha256` equalled the file's
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    (D17), `release status --track internal` after it (D9's state), whether an earlier internal
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    release was kept or retired (D10), and what `tracks list` calls the internal track (D31).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - C4. The reading of that bundle against `bundletool dump manifest` and `bundletool dump config`
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    (or Android Studio's APK Analyzer), run by you with your own tools: package, version code, SDK
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    levels, `PAGE_ALIGNMENT_*`, the 16 KB result (D5); the signer's SHA-256 against the upload key
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    certificate on the Console's app signing page (D23).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - C5. `upload` of the same file again: `reused: true`, no upload (D17).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - C6. Rollout on a closed track: `release promote --from internal --to alpha --status inProgress --fraction 0.2`,
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    then `rollout set 0.5`, `halt`, `resume`, `complete`, with `release status --track alpha` after
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    each. Record Google's answer to a staged rollout off production, the lifecycle states, and
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    whether the earlier alpha release survived each write (D10). If it arises (a rejection of a
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    release), also record whether Play accepts the same version code again after a rejection
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    (`submit` sends it again, D22).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - C7. `release notes --track alpha` with a 500-character note holding a character outside the
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    BMP; record Google's answer.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - C8. `release submit --dry-run --version-code <code from C3>`: the real gaps of the test app.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    Record each check's result against the Console's dashboard tasks; nothing is sent. Under
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `--version-code` only `bundle-version-code` of the bundle checks runs, so the file's checks
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    (package, debuggable, target API, 16 KB, signed) read `null`. If a release of the test app was
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    rejected, record here too whether Play accepts the same version code again.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - C9. `testing share <file.aab>`: record whether internal app sharing had to be switched on in
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    the Console, whether the link installs, and whether the answer's `sha256` equals the file's.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - C10. `provision plan` with a `droidless.yml` naming one closed track and one group; then, only
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    if you agree, `provision apply`; a second `plan` shows nothing to do; a group added in the
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    Console shows as drift. Record what Google answered for opening an edit on a package that does
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    not exist (403 or 404, D26), and whether Play accepts adding groups to a closed track created
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    in the same edit (`apply` does the two in one edit).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - C11. Only if you have a bundle targeting below 36: `upload` to internal; record Google's
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    answer (D8). Otherwise not checked.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - Not checked: a real production submission (the test app is not sent to review); the
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `NOT_SENT_FOR_REVIEW` resume (D22) unless it arises; the `[web]` checklists' Console paths
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    beyond the ones visited; Windows against the real account (M10).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- The milestone 7a question (M7a plan, D33): whether GitHub's CI may build the sample with the runner
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  image's preinstalled Android SDK, whose licences the image's maintainers accepted. Using it
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  accepts those licences in the owner's name, so only the owner decides. To say yes, set the
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  repository variable `DROIDLESS_CI_ANDROID_SDK` to `accepted`; until then the `sample` job stays
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  skipped and E5 below is the sample's build proof.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- The milestone 7a acceptance run (M7a plan, Task 19), recorded by the owner in `docs/acceptance-m7a.md`
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  (the scope line, a `# | Criterion | Result` table, the steps, what was not checked), in its own pull
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  request. The commands are in [setup](../setup.md), [build](../build.md) and [signing](../signing.md).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  On the owner's Mac and the test app only:
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - E1. CI green, including `real-jdk` on three systems; `sample` too if the owner has set the
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    variable.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - E2. `droidless setup` in `samples/hello-gradle`: record the SDK and JDK it finds and their
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    sources against Android Studio's settings.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - E3. `droidless setup --download --sdk <a scratch directory>`: the owner reads and accepts both
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    licence gates themself. Record the download link and size, whether the hash matched (D4), what
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `sdkmanager`'s prompts looked like, and which packages it installed.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - E4. `signing upload-key import <the owner's upload keystore>`, typing the passwords; `signing
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    upload-key show`: the SHA-256 against the upload key certificate on the Console's app signing
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    page.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - E5. `droidless run samples/hello-gradle` on the owner's own SDK (the sample's build proof while
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    CI's `sample` job waits, D33): a new build on the test app's internal track with the code
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `next-build` gave. Record whether the sample's release signing config was switched off
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    (D12), the Gradle and AGP versions (the sample uses Gradle 9.6.0 and AGP 9.5.3), whether AGP
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    tried to download anything (D6): run once with a platform missing from the scratch SDK.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - E6. Play accepted the bundle signed with SHA256withRSA (D21): record `builds list` afterwards.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - E7. The two steps: `run --to check`, then `run --from sign`: one more build (code + 1).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - E8. Ctrl-C during `sign` (a slow `jarsigner` is not needed: Ctrl-C right after the "Signing"
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    line): no `droidless-sign-*.p12` left in the runtime directory; then `kill -9` during `sign` and
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    run `sign` again: the sweep removes the stale file.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - E9. `inspect` on a bundle from `builds download`, on an APK from the same, and on the bundles of
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    E5: compare with `bundletool dump manifest` / `aapt2 dump badging` run by the owner; record any
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    signer droidless could not parse (D37).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - E10. `signing upload-key create --entry DROIDLESS_SCRATCH_KEYSTORE`, `export`, then
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `keytool -printcert -file` on the export: RSA 4096, validity, alias (D19); then
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `secrets rm DROIDLESS_SCRATCH_KEYSTORE` and its `_PASSWORD`.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - E11. JDK 17 builds AGP 9.5's sample (D10): record the JDK used.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  - Not checked: `signing enroll` and `rotate` (irreversible, need a Cloud KMS key); Windows
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |    `sign` against the real account (CI's `real-jdk` covers the tools); an NDK project (M8's samples).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- Whether the GitHub trust that `cloud bootstrap --github` sets up should pin the repository's
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  numeric ID (`repository_id`) instead of its name, so a repository deleted and recreated under
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  the same name does not inherit it. It needs either a new option where the ID is pasted, or
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  `api.github.com` on the allowed hosts. Settle before M10 (M2b final review, D2).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- The real Keychain contract run; `xss-lock` on a Linux desktop; the Keychain re-asking after an
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  upgrade.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- Windows: installing an MSVC SDK locally would need Microsoft's licence, so Windows is checked by
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  GitHub's runner only.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- The Play API usage-instructions concern recorded in the [program log](program-log.md).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |## Notes for M10
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |What the release milestone leaves for the packaging and release of droidless itself:
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- The third-party notices list gains the vendored `.proto` files of `droidless-artifact`
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  (`Resources.proto`, `Configuration.proto`, `config.proto`: Apache-2.0, with `proto/NOTICE` and
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  `SOURCES.txt`), and `flate2`.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- `droidless-core` reads `versions.env` with `include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../versions.env"))`, which reaches
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  outside the crate, so `cargo package` fails. Copy the file into the crate at build time, or move
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  it into `droidless-core`, before the first publish (M5 pre-flight N4).
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- `versions.env` now also holds the SDK and JDK pins (`SDK_*`, `JDK_MIN`): the same `include_str!`
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  outside the crate, so the same fix, once.
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |- The sample's Gradle wrapper jar (`samples/hello-gradle/gradle/wrapper/gradle-wrapper.jar`) is a
[M7a ledger](ledgers/m7a-build-sign.md), [M7b ledger](ledgers/m7b-docker.md) |  third-party binary (Apache-2.0, Gradle Inc.); it goes on the notices list if the sample ships.
