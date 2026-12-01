# SDD ledger — plan: docs/superpowers/plans/2026-12-01-m7b-docker.md

Branch m7/build-sign (shared with M7a, PR #7). Spec: docs/superpowers/specs/2026-11-30-droidless-design.md.
SDD workspace (gitignored): .superpowers/sdd/2026-12-01-m7b-docker/. Contracts: docs/superpowers/agents/.
M7a complete at 3ad5eca (ledger m7a-build-sign.md).

Carried from M7a's final review (pre-flight must place each in a task or rule it out):
- C1 `upload` is registered Never; with a locked vault it ends in "report this as a bug" (make it MayAsk).
- C2 a custom signing.uploadKey entry name is not scrubbed from keytool/jarsigner/sdkmanager/java_home children's environments.
- C3 a repository can commit a "checked" bundle under .droidless/build/check/ that `sign` then signs (the sign container mounts check/ too, D11).

Pre-flight: dispatched (opus), BASE 3ad5eca.
