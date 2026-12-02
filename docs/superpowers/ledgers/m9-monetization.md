# SDD ledger — plan: docs/superpowers/plans/2026-12-02-m9-monetization.md

Branch m9/monetization from 0784ad8 (M8 merged, #8). Spec: docs/superpowers/specs/2026-11-30-droidless-design.md.
SDD workspace (gitignored): .superpowers/sdd/2026-12-02-m9-monetization/. Contracts: docs/superpowers/agents/.

Plan written by an opus subagent (14 tasks, 0–13; decisions D1–D28; acceptance H1–H13). Contradictions it found in the spec, ruled here:
Ruling: `notifications setup` uses the person's Cloud login, as `cloud bootstrap` does (D19). droidless-cloud gains only the Pub/Sub calls that setup needs, and Task 13 amends the spec's credentials and workspace tables. Why: only that login can create the topic and grant before the service account has rights. Cost if wrong: one more command holds the person's login; the owner can restrict it to bootstrap and make setup print steps instead.
Ruling: `store push` asks before a deactivation as well as before a deletion (D8). Why: the anti-goal forbids halting sales without asking, and a deactivation halts them. Cost if wrong: one extra question per push that deactivates.
Ruling: M9 touches droidless-cloud, droidless-http (the pubsub host), droidless-core (`reports.bucket`), droidless-manifest and droidless-play-gen beyond the roadmap's three crates. Why: the features need them, and AGENTS.md's table already places each. Cost if wrong: none.
Ruling: the report bucket (Cloud Storage) and Pub/Sub calls are written by hand in droidless-cloud, and the Reporting API is generated from a newly pinned discovery document (D9, D12, D19). Why: Google publishes no Play discovery document for Storage or Pub/Sub. Cost if wrong: hand-written calls drift; live-check covers the Reporting API only.
Owner questions (to the acceptance list): Play Billing and a payments profile on the test app (H3, H6); the report bucket ID and the "View financial data" permission (H7, H8); the Cloud project and topic for notifications; whether recovery and device-tiers may run for real (device tier configs cannot be deleted); the current regions version.
