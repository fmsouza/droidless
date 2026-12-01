# SDD ledger — plan: docs/superpowers/plans/2026-12-01-m3-play-api.md

Branch `m3/play-api` from `main` at 08a56b0 (M2b merged as #3). Spec:
`docs/superpowers/specs/2026-11-30-droidless-design.md`.

Plan written by an opus subagent against M2b's code (22 tasks), then M2b's routed items folded in
(Task 0, parts 0.1–0.7, by an opus subagent; part 0.8 and the N2 closure by the controller).
Ruling: the plan writer's ten decisions are adopted as written (generator as a workspace binary with committed output and a regenerate-and-compare check; every generated field `Option`, `unknown_fields`, `Unlisted` enum variants, int64 as `String`; calls built not sent; uploads in `droidless-http` with same-host `/upload/` sessions; edits through `Play::read`/`Play::change` closures; `ApiClient::send` without the copy; `testers` takes Google Groups only; `tracks create` sends CLOSED_TESTING; `apps list` through the Reporting API's `apps.search`; the bundle acceptance step through `api --upload`) — each is argued from the spec and the code, and the three roadmap questions become acceptance items — a wrong guess about Google's behaviour costs a change after the owner's acceptance run.
Pre-flight: scan by an opus subagent ([report](m3-play-api-preflight.md)): 22 conflicts (F), 4 defects (D), 6 code mismatches (S), 2 notes (N), 7 environment (E); 48 pair rows, 30 task rows.
Ruling: every proposed ruling of the pre-flight report (F1–F22, D1–D4, S1–S6, N1–N2, E1–E7) is adopted as written — each is argued from the spec, the golden rules or the code, and the controller found none to overturn — the costs are those the report names per row.
Ruling (F5, F6): the spec's tracks (`tv:`, `android_xr:`) and testers (email lists) lines are narrowed to what the androidpublisher API can do, checked against the pinned discovery document at Task 8 (E1); what it cannot do is refused with a fix naming Play Console and routed to M6's web session — the spec is a vision of the commands' reach and its anti-goals forbid guessing at undocumented calls — if the pin shows the API can, the refusal becomes a mapping in Task 13 or 14.
Ruling: the rulings are applied to the plan text by one sonnet subagent before Task 0 — briefs are extracted from the plan, so the plan must carry them — one editing pass.
Pre-flight rulings applied to the plan (29c7eeb, sonnet). Ruling: the applier's two adjustments stand — `tempfile` lands in Task 7 (its first use; machete), and `address` takes the caller's refusal as `impl FnOnce() -> Error` (the ruling's one-argument signature could not carry the caller's wording) — both follow the ruling's own rule — none.
Task 0: dispatched (BASE bcb2c57, opus).
Task 0: implementer DONE_WITH_CONCERNS (ba41ff3..9107598; just check 886/886): the LEAK never reproduced in 1,600 runs, so `.config/nextest.toml` sets `leak-timeout = "1s"`; an extra test-only commit for `quoted` where two dashes meet; a fourth `replaces` test. Reviewer dispatched (sonnet).
