# SDD ledger — plan: docs/superpowers/plans/2026-12-01-m7b-docker.md

Branch m7/build-sign (shared with M7a, PR #7). Spec: docs/superpowers/specs/2026-11-30-droidless-design.md.
SDD workspace (gitignored): .superpowers/sdd/2026-12-01-m7b-docker/. Contracts: docs/superpowers/agents/.
M7a complete at 3ad5eca (ledger m7a-build-sign.md).

Carried from M7a's final review (pre-flight must place each in a task or rule it out):
- C1 `upload` is registered Never; with a locked vault it ends in "report this as a bug" (make it MayAsk).
- C2 a custom signing.uploadKey entry name is not scrubbed from keytool/jarsigner/sdkmanager/java_home children's environments.
- C3 a repository can commit a "checked" bundle under .droidless/build/check/ that `sign` then signs (the sign container mounts check/ too, D11).

Pre-flight: dispatched (opus), BASE 3ad5eca.
Pre-flight: returned — 42 findings (3 blocking, 18 should fix, 21 notes); written to m7b-docker-preflight.md.
Ruling: every ruling the pre-flight proposes (findings 1–42) is accepted as written — each is grounded in the code at 1e6759f and the spec — cost: if one is wrong, its task's review catches it against the code.
Ruling: finding 1 takes the single-script sigalg choice (keytool -list inside the sign container, checked by the host against the printed certificate) — one container start, and the host has no JDK — cost: shell text parsing of keytool's English output (-J-Duser.language=en).
Ruling: finding 18 refuses a local.properties naming an SDK in Docker mode, no overlay — the spec (L605–607) binds — cost: Android Studio users remove sdk.dir once per open; the overlay question joins "Waiting on the owner".
Ruling: finding 37 (C3) is docs only; no git child to refuse a tracked stage directory — a repository the user builds already chooses the bundle through Gradle — cost: a committed check/ bundle can still be signed by a native `sign` without `build`.
Ruling: finding 40 widens Task 0 part 0.1: every command that can read the secret store with a locked vault and is registered Never becomes MayAsk — a locked vault is ordinary for all of them — cost: those commands under --no-input give exit 23 rather than the bug error, which is the intended contract anyway.
Plan amendment: dispatched (sonnet) to fold the accepted rulings into the plan's tasks and decisions.
Plan amendment: af1c530, all 42 findings folded (Task 0 added: 0.1 locked-vault MayAsk widened, 0.2 custom key-name scrub).
