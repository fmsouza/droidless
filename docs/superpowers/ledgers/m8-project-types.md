# SDD ledger — plan: docs/superpowers/plans/2026-12-02-m8-project-types.md

Branch m8/project-types from f259139 (M7 merged, #7). Spec: docs/superpowers/specs/2026-11-30-droidless-design.md.
SDD workspace (gitignored): .superpowers/sdd/2026-12-02-m8-project-types/. Contracts: docs/superpowers/agents/.

Plan written by an opus subagent (12 tasks, 0–11). Its concerns, for the pre-flight to rule on:
- Tauri reaches the init script through GRADLE_USER_HOME/init.d and a pointer variable — untested until a real build.
- AGP's default CMake version (3.22.1 vs Google's page 3.10.2) unconfirmed; G3 records what Gradle asks for.
- The gated CI runner may lack the pinned NDK or CMake; the plan stops and reports rather than run sdkmanager.
- Sample lockfiles will be large; the built-in Gradle wrapper jar needs a licence notice in M10.
- Left for later: M8-2 (Transport::stream contract), M7b re-review Minor 2 (refusal order on Linux arm64).
- Task 9 adds `prepare --docker` (a command's arguments change).
- The flaky terminal-session test fix may find only slow start-up under load; then it stops and reports instead of raising the timeout.

Pre-flight: dispatched (opus), BASE 620d492.
Pre-flight: returned — [m8-project-types-preflight.md](m8-project-types-preflight.md), 50 findings: 3 blocking (1 the gated sample job's CMake 3.22.1 is absent on GitHub's runner; 2 tauri android init needs ANDROID_HOME/NDK_HOME but prepare resolves no SDK; 3 needs_prebuild runs git in a work copy, which has no .git), 21 should fix, 26 notes.
Ruling: accept every proposed ruling 1–50 as written, including the react-native samples out of the gated matrix until the runner carries cmake;3.22.1, `prepare` gaining the tool flags, and needs_prebuild deciding from the sync's tracked list — each is argued against the spec and the code in the pre-flight — cost: one planning pass; a wrong ruling surfaces in its task's review.
Plan amendment: dispatched (opus), applying rulings 1–50 to the plan text.
Plan amended (rulings 1–50 applied; 971 lines). Task 0: next.
Task 0: implementer dispatched (opus), BASE cdf16b4.
Task 0: implementer DONE_WITH_CONCERNS (37b12c5, 208b4fa). 0.1: no wait in droidless — reproduced locally under load (macOS 27.2 arm64, load ≈12–13): 4 timeouts in 276 runs; passing runs min 0.28 s, median 0.73 s, p95 1.95 s, max 91.6 s; once started the command takes 24 ms; 9 of 10 stuck processes sampled were held before dyld (an empty C program stalled 81 s the same way — likely an Endpoint Security extension on this machine). CI's failed runs' logs show no failure of this test. No code change; carried to M9 (Linux not checked).
Ruling: 0.1 ends without a commit, as the brief allows — the stall is the OS's exec, not droidless — cost: the test can still flake on a loaded macOS host.
Task 0: review dispatched (sonnet).
Task 0: review ✅ spec, approved: 0 Critical, 0 Important, 5 Minor (deferred: docker_report repeats require_amd64's probe condition; the report's image-absent branch has no test; one container.rs doc line over 100 columns; context.rs imports jdk_major from commands, as the brief mandated; jdk_major's doc has a dangling "(`jdk`)").
Task 0: complete (commits cdf16b4..208b4fa, review clean)
Task 1: implementer dispatched (opus), BASE 208b4fa.
Task 1: implementer DONE_WITH_CONCERNS (9091440): four error texts the brief did not give were written (overlay with no source; env name droidless sets; invalid env name; unknown cargo.abis); work-copy name also refuses . and ..; reserved env names compared case-insensitively; cargo.res and a cargo: section on another type not checked (Task 7 may); Overlay.source resolved, not canonical. Review dispatched (sonnet).
Task 1: review ✅ spec, approved: 0 Critical, 0 Important, 5 Minor (deferred; see task-1-review in the workspace). Two routed: cargo.res not checked with relative_dir (→ Task 7's dispatch: check it before copying); an unquoted scalar under env: (`RUST_BACKTRACE: 1`) gets serde's generic fix text (can wait).
Task 1: complete (commits 208b4fa..9091440, review clean)
Task 2: implementer dispatched (sonnet), BASE 9091440.
Task 2: implementer DONE_WITH_CONCERNS (8b66d1f): usage error added for run <dir> --config (clap can't see the pair); docs/listing.md:21 still quotes the old refusal (→ Task 11); Context reads HOME/USERPROFILE for ~/ (Dirs has no home); the flaky session test hit the 60 s limit again under other projects' load. Review dispatched (sonnet).
Task 2: review ✅ spec, approved: 0 Critical, 0 Important, 4 Minor (deferred: HOME required even when the overlay has no ~/; doc wrapping; one test with many assertions; an overlay load error not cached). ⚠️ routed: a gradle overlay's build/check/sign/upload look in a work copy nothing creates until Task 3 (→ Task 3 tests the missing-work-copy error); docs/listing.md:21's old refusal (→ Task 11).
Task 2: complete (commits 9091440..8b66d1f, review clean)
Task 3: implementer dispatched (opus), BASE 8b66d1f.
Task 3: implementer DONE_WITH_CONCERNS (36c4ff9): droidless-manifest not added to droidless-build (unused until Task 4's layout; machete) → Task 4 adds it; Synced gains a serde-skipped `skipped` and skipped_line(); prepare stops refusing non-gradle types (sync and record, no steps until Tasks 5–7); under run --docker a gradle prepare.run still runs on the host (→ Task 9); run --dry-run --config never prepared gets the generic [config] error (→ Task 4); a killed prepare leaves <work>/.droidless/lock (kill cleanup lives in droidless-sys; the refusal's fix says to remove it). Review dispatched (sonnet).
Task 3: review ✅ spec, Needs fixes: 0 Critical, 1 Important (I1: Ctrl-C/SIGTERM/SIGHUP during prepare leaves <work>/.droidless/lock — the signal handler _exits without destructors — so every later prepare and build is refused as "another droidless is using"; register the lock with droidless_sys::cleanup::remove_on_signal in the cli), 9 Minor (deferred; task-3-review in the workspace).
Task 3: fix round 1 dispatched (resumed implementer), FIX_BASE 36c4ff9.
Task 3: fix round 1 returned (1793c02): lock registered with remove_on_signal through a HeldLock in prepare.rs; hidden droidless_sys::cleanup::is_registered() added for tests; Task 4's build lock should reuse HeldLock moved to a shared place. Re-review dispatched (sonnet).
Task 3: fix round 1/5 (1 addressed, 0 open; commits 36c4ff9..1793c02). New Minor (deferred): is_registered overlapping a FileGuard::drop on another thread can leak a slot (in-process multi-threaded test runs only).
Task 3: complete (commits 8b66d1f..1793c02, review clean)
Task 4: implementer dispatched (opus), BASE 1793c02.
Task 4: implementer DONE_WITH_CONCERNS (c38cb5c): added a refusal (exit 12) of build --docker for a non-gradle type or any gradle.dir until Task 9; require_tools says only '<name> is not on PATH' (Tasks 6–7 add D12's cargo-ndk/targets wording); run --dry-run stops at build when a non-gradle type or an overlay is unprepared; root build.gradle fallback applies to gradle projects too; setup --download and docker report JSON lack type/tools. Review dispatched (opus).
Task 4: review ✅ spec, approved: 0 Critical, 0 Important, 9 Minor (deferred; task-4-review in the workspace). The gradle.dir refusal is not a regression (M7's gradle: had no dir). ⚠️ routed: → Task 9 drops the build --docker refusals (other types and gradle.dir; their "milestone 8's last step" wording goes with them) and skips prepare's host tool check when Docker runs the steps; → Tasks 6–7 extend require_tools with D12's cargo-ndk and Rust-target wordings; → Task 11 settles whether the docker report carries `type`.
Ruling: a first `run --dry-run` of an unprepared react-native, tauri or cargo project, or of a new overlay, stops at the build stage and names `droidless prepare` — the Gradle project it would check and sign does not exist until prepare makes it — cost: a fresh project's first dry run shows no check, sign or upload steps.
Task 4: complete (commits 597101d..c38cb5c, review clean)
Task 5: implementer dispatched (opus), BASE c38cb5c.
Task 5: implementer DONE_WITH_CONCERNS (044e912): needs_prebuild's tracked paths are project-relative; in place a non-zero git ls-files is read as 'no checkout'; tool_report's corepack row looks for a lockfile up to the filesystem root (no stop); build does not check node; Expo SDK 58.1.0's template needed npm overrides (react-dom, react-server-dom-webpack pinned to 19.3.0) to install; generators run with --no-agents-md and --install-pods false; iOS Pods files removed from the bare sample. Review dispatched (opus).
Task 5: review ✅ spec, approved: 0 Critical, 0 Important, 9 Minor. Flagged choices judged acceptable (a failed ls-files can't make --clean delete an existing android/; the corepack search can't change the package manager; the Expo overrides pin what Expo's bundledNativeModules.json names; --no-agents-md keeps AGENTS.md and .claude/settings.json out of the sample).
Ruling: fix M2 (a tracked android submodule or symlink not counted as tracked, so prebuild --clean could delete a submodule's tree) and M3 (an unlistable node_modules read as needing install, so in place npm ci deletes it, against D8) now, by the resumed implementer with a scoped re-review — both can destroy a developer's files — cost: one short round. The other 7 Minors are deferred.
Task 5: fix round 1 dispatched (resumed implementer), FIX_BASE 044e912.
Task 5: fix round 1 returned (654c02b): should_install now returns Result<bool>; prebuild refused when android is a symlink or holds .git; an untracked android checkout without android/.git not detected. Re-review dispatched (sonnet).
Task 5: fix round 1/5 (2 addressed, 0 open; commits 044e912..654c02b). New Minors (deferred): a dangling-symlink node_modules reads as absent; the M3 test covers not-a-directory only; the foreign-android check looks only for android/.git; node_modules listed twice in place.
Task 5: complete (commits 1f8a7d2..654c02b, review clean)
Task 6: implementer dispatched (opus), BASE 654c02b.
Task 6: implementer DONE_WITH_CONCERNS (ba6d4c9): setup does not report cargo tauri (prepare checks it through tauri_cli; its error text written, D10 gives none); D12 wordings via a JSON-skipped ToolStatus.cause; a dry tauri prepare checks no SDK/NDK; each in-place build runs git rev-parse once; a real prepare of the sample stopped at [sdk] exit 11 (NDK 30.0.16248370 not installed here) — the implementer added two Android Rust targets to the host's default toolchain (1.95) with rustup; in the cache work copy the repo's rust-toolchain.toml does not apply (sample Cargo.lock resolved with 1.100.1). Review dispatched (opus).
Task 6: review ❌ spec, Needs fixes: 0 Critical, 1 Important (I1: tool_report has no row for the Tauri CLI, so setup calls a project ready with neither @tauri-apps/cli nor cargo tauri, and prepare then fails 19), 7 Minor (deferred, except M-toolchain folded into this round: the sample sets rust-version in Cargo.toml, Cargo.lock regenerated, README names the floor; no rust-toolchain.toml). No real Tauri build ran; the init.d applier inside Tauri's Gradle waits for CI's sample job or the owner's acceptance run.
Task 6: fix round 1 dispatched (resumed implementer), FIX_BASE ba6d4c9.
Task 6: fix round 1 returned (d76eb3c): tauri CLI row in tool_report; cargo tauri --version may run twice in prepare; sample rust-version 1.92 (lockfile unchanged; not built on 1.92). Re-review dispatched (sonnet).
Task 6: fix round 1/5 (2 addressed, 0 open; commits ba6d4c9..d76eb3c). Out of scope (deferred): setup shows the tauri CLI found when package.json names it but no lockfile exists; prepare still says why.
Task 6: complete (commits a5d68d9..d76eb3c, review clean)
Task 7: implementer dispatched (opus), BASE d76eb3c.
