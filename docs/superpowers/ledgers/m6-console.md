# SDD ledger — plan: docs/superpowers/plans/2026-12-03-m6-console.md

Branch m6/console from 20c94a4 (first release, #12). Spec: docs/superpowers/specs/2026-12-03-m6-console-automation-design.md (wins for M6), then docs/superpowers/specs/2026-11-30-droidless-design.md.
SDD workspace (gitignored): .superpowers/sdd/2026-12-03-m6-console/. Contracts: docs/superpowers/agents/.

Design and plan written by the controller (opus) from the Portavia run (#13); design approved by the owner 2026-12-03, plan approved 2026-12-03. Owner chose the Hybrid approach (plan D1).
Owner questions (for Task 8, one message): which app the checks may use; whether one reversible change (privacy policy URL) is allowed; the sign-in; status readings at 1 h, 24 h, 7 days.
Pre-flight: docs/superpowers/ledgers/m6-console-preflight.md — 0 plan-breaking, 22 must-amend, 18 minor (opus).
Ruling: every proposed ruling in the pre-flight is accepted as written except 24, and the plan text is amended to match (marked "(pre-flight N)"). Why: each settles a conflict against the design or the code without reopening a design question. Cost if wrong: an amended step the task review rejects.
Ruling (pre-flight 24, amended): the fixture pages move to `crates/droidless-console/fixtures/` and are opened as file:// URLs; the loopback server answers only the `read` fetch (with the CORS headers a file origin needs). Why: the loopback server is a FIFO queue with no routes, and Chrome's own extra requests (favicon) would take answers meant for the pages. Cost if wrong: read's fetch from a file origin behaves unlike the Console's same-site fetch; live-check covers the real one.
Ruling (pre-flight 23): fakes stay in their crates behind a `testing` feature (cfg(any(test, feature = "testing"))), following droidless-http; the design said testkit. Why: the crates dev-depend on testkit. Cost if wrong: a reader looks in testkit first; AGENTS.md rows point at them.
Task 1: implementer dispatched (sonnet), BASE 8949b9a.
Task 1: DONE (c472962, 3596ab3); implementer also linked the research doc from docs/README.md (doc-link check). Review dispatched (sonnet).
