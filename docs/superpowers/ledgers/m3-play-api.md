# SDD ledger — plan: docs/superpowers/plans/2026-12-01-m3-play-api.md

Branch `m3/play-api` from `main` at 08a56b0 (M2b merged as #3). Spec:
`docs/superpowers/specs/2026-11-30-droidless-design.md`.

Plan written by an opus subagent against M2b's code (22 tasks), then M2b's routed items folded in
(Task 0, parts 0.1–0.7, by an opus subagent; part 0.8 and the N2 closure by the controller).
Ruling: the plan writer's ten decisions are adopted as written (generator as a workspace binary with committed output and a regenerate-and-compare check; every generated field `Option`, `unknown_fields`, `Unlisted` enum variants, int64 as `String`; calls built not sent; uploads in `droidless-http` with same-host `/upload/` sessions; edits through `Play::read`/`Play::change` closures; `ApiClient::send` without the copy; `testers` takes Google Groups only; `tracks create` sends CLOSED_TESTING; `apps list` through the Reporting API's `apps.search`; the bundle acceptance step through `api --upload`) — each is argued from the spec and the code, and the three roadmap questions become acceptance items — a wrong guess about Google's behaviour costs a change after the owner's acceptance run.
