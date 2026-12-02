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
