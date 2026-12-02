# Pre-flight conflict scan: plan 9 (monetization and operations), tasks 0 to 13

Plan: `docs/superpowers/plans/2026-12-02-m9-monetization.md` (825 lines: Carried from M8, Decisions
D1–D28, the roadmap's questions, Global Constraints, Review Focus, Tasks 0–13). Earlier plans are
cited as "M4 Dn", "M8 Dn", and their Global Constraints hold. Spec:
`docs/superpowers/specs/2026-11-30-droidless-design.md`, binding, in particular "What Google's API
does not cover" (L90–108), "Commands" (L284–304), "Output, errors, exit codes" (L313–343), "Project
files" (L380–411), "The declarative model" (L413–444) and "Credentials and secrets" (L466–476).
Ledger: `docs/superpowers/ledgers/m9-monetization.md`, whose four rulings on spec contradictions
(L7–L10) are not ruled again here. Branch `m9/monetization` at `07e8fa3`, read 2026-12-02. Nothing in
the plan or the code was changed.

Checked against the code (every function, type, signature, path, helper, fixture and test-home
method the plan says it takes from M1–M8):
- `crates/droidless-play/src/{lib,call,client,reporting,shape,edit}.rs`, `generated/{mod,orders,
  purchases,monetization,apprecovery,applications,shapes,types}.rs`, `Cargo.toml`;
- `crates/droidless-play-gen/src/{main,emit,model,methods}.rs`;
- `crates/droidless-store/src/{lib,plan,remote,push,pull,build,web}.rs`,
  `provision/{mod,plan,observe,apply}.rs`, `Cargo.toml`;
- `crates/droidless-manifest/src/{lib,parts,layout,tree,app}.rs`, `Cargo.toml`;
- `crates/droidless-cli/src/{app,cli,context,registry,registry_test,cli_test,home_test}.rs`,
  `context/api.rs`, `commands/{mod,store,build,live_check}.rs`, `commands/{store,setup}_test.rs`,
  `tests/cli.rs` (the `session` module);
- `crates/droidless-cloud/src/{lib,plan,apply}.rs`, `Cargo.toml`;
- `crates/droidless-http/src/{hosts,trace,paging,message,google}.rs`;
- `crates/droidless-core/src/{config,interaction,passphrase,text,error,lib}.rs`;
- `crates/droidless-build/src/{workcopy,node,cargo}.rs`, `cargo_test.rs`;
- `crates/droidless-google-auth/src/client.rs`;
- serde-saphyr 2.2.0's `de/options.rs`, `de/deserializer.rs` and `ser/quoting.rs` (the registry copy);
- `justfile` (`gen-api`, `gen-api-check`, `pin-api`), `scripts/gen-api-check.sh`,
  `.github/workflows/api-drift.yml`, `lanekeep.json`,
  `lanekeep/rules/{test-naming,generated-header,secret-fields}.rule.ts`, `typos.toml`, `AGENTS.md`,
  `docs/architecture.md`, the workspace `Cargo.toml`.

Present and matching:
- **droidless-play.**
  - `Play::{call, call_value, all, download}` (`client.rs`), each sending with the fixed
    `[SCOPE]`.
  - `Play::{read, change}` (`edit.rs:120,138`).
  - `call::{Call, segment, reserved, Paging, Empty, Download}`, `PAGE_LIMIT`, `unknown_fields`,
    `FieldShape::{Value, Object, Array, Map}`.
  - `Call` has no `api` yet; `Call::new` is fixed to `ROOT`.
  - `search_apps` is hand-written with its own `SCOPE` and `SearchPage` (`reporting.rs`).
- **The generated surface.**
  - `monetization::convert_region_prices`; `onetimeproducts::{list, patch, delete}` and
    `purchase_options::batch_update_states`; `subscriptions::{list, patch, delete}`,
    `base_plans::{activate, deactivate, delete}`, `offers::{list, activate, deactivate, delete,
    patch}`. The patch params are `allow_missing`, `latency_tolerance`, `regions_version_version`,
    `update_mask`, as D7 needs.
  - `orders::{get, batchget, refund}`.
  - `purchases::products::{acknowledge, consume}`, `productsv2::getproductpurchasev2`,
    `subscriptions::acknowledge`, `subscriptionsv2::{get, revoke, defer}`: every token a
    `&Secret`.
  - `voidedpurchases::list`, paged `TokenPagination`, with `token: Option<Secret>`.
  - `apprecovery::{list, create, deploy, cancel}`; `applications::device_tier_configs::{list,
    get, create}` with `CreateParams.allow_unknown_devices`.
  - The types D13–D18 need: `DeferralContext{deferDuration, etag, validateOnly}`,
    `RevocationContext{proratedRefund, fullRefund}`, `Order.purchaseToken`,
    `SubscriptionPurchaseV2.linkedPurchaseToken`, `VoidedPurchase.purchaseToken` (each a
    `Secret`), `ConvertRegionPricesResponse.regionVersion`, `Targeting{versionList, versionRange,
    regions, androidSdks, allUsers}` with int64 lists as strings.
  - `SHAPES` holds `Money` as `Object("Money")` in 28 places.
- **The generator.** `Document` has `root_url`, `schemas` and `resources` (no `name` yet).
  - `emit.rs` has one `HEADER`, one `ROOT_URL`, `OWN_MODULES = [shapes, types]`; `write` already
    skips directories when it removes stale files.
  - `methods.rs` expands `{+name}` through `reserved`, types secret-named strings as `Secret`
    (`is_secret_field`), and marks paging only for a query `pageToken` or `token`
    (`methods.rs:600–621`).
  - `main` maps every error to exit 2.
- **droidless-store.**
  - `StorePlan::{new, is_empty, deletions, in_edit}`; `Step` (`plan.rs`).
  - `Remote` and `read_remote(edit, …)`, read inside the edit.
  - `push(play, package, local, options, approve, random)`, which asks inside `play.change`.
  - `pull(…)`, `pull_plan(…)`.
  - `WebStep`, `console_url`.
  - Provision's `products` area: today one `none` step and the note "managed from milestone 9"
    (`provision/plan.rs:51–62`). The listing is read in `observe.rs:77` with `prune: false`, and
    `apply.rs:181–209` refuses a plan that drops anything.
- **droidless-manifest.** `Part` (four parts), `Parts::{all, only, has, edit}`, `NAMES`, `owner`,
  `PlayDir`, `load`, `Finding`, `Severity`. `Parts::only` answers "is not managed yet" for
  `products`/`subscriptions` (`parts.rs:121–124`).
- **droidless-cli.**
  - `Context::{play, require_app, listing_app, play_dir, confirm, read_input, cloud_login,
    project_file}` (`context.rs:198,235,310`, `context/api.rs:90–178`).
  - `Home::{new, with_play, edit, answer, empty, bytes, calls, project, file, config, run,
    run_typing}` (`home_test.rs`); `Home::calls` prints the raw query.
  - The registry's `REGISTRY`/`path_of`/`registry_test`; `cli_test`'s forbidden option words.
  - `commands/mod.rs`: `run`, `docker_of`, `resumed_alike(error, config, docker)` at L184, as
    Part 0.1 says. `mod_test.rs` does not exist yet.
  - `build.rs:774–782`: `empty_jni_libs` calls `remove_tree_below(project, relative)`.
  - `live_check.rs:76` checks every answer with the publisher `unknown_fields`.
- **The other crates.**
  - droidless-cloud: `Cloud`, `Step{area, action, subject, details, web, checked}`,
    `CLOUD_SCOPE`, Service Usage at `plan.rs:10`, a 409 as "already there" in `apply.rs`, and
    `check_project` (`pub(crate)`).
  - droidless-http: `API_HOSTS` already holds `playdeveloperreporting` and `storage` with their
    scopes (`hosts.rs:8–25`); `OTHER_HOSTS` lacks `pubsub.googleapis.com`.
  - `is_secret_field` (`trace.rs:200`) treats `purchaseToken` and `linkedPurchaseToken` as
    secret, and the paging tokens as public.
  - droidless-core: `UserConfig` has no struct literal outside `config.rs`; `parse_date`,
    `quoted`, `Error::{fix, status}`, `Stage::WebSession` (24).
- **droidless-build.** `checkout_root` (`node.rs:385`), `remove_tree_below` (`workcopy.rs:316`),
  `sync`, `cargo_app`; the Windows tests in `cargo_test.rs:214–240` are `#[cfg(windows)]`.
- **Task 0's tests.** The two "never prepared" setup tests sit at `setup_test.rs:2145` and `:2178`.
  The session test is at `tests/cli.rs:272`.
- **`justfile`.** `gen-api` runs the generator once and rustfmt on `generated/*.rs`; `pin-api`
  fetches one document; `gen-api-check.sh` `diff -r`s one tree.
- **`architecture.md:103`** places "planned: report buckets" in droidless-play, as D12 does.

Missing or different (each is a finding or a note below):
- serde-saphyr's default reads YAML 1.1 booleans: `de/options.rs:377–382`, `strict_booleans:
  false`. Untyped `NO`/`yes`/`on` become booleans (`deserializer.rs:1019–1027`).
  `droidless_core::parse_yaml` uses the defaults (`config.rs:487–488`) (finding 1).
- `Interaction.terminal` is stdin's (`app.rs:16–22`), and `confirm` and `passphrase` refuse
  without it (`interaction.rs:37`, `passphrase.rs:56`) (finding 3).
- `Parts::all()` is what a store command gets without `--only` (`commands/store.rs:28,75`)
  (finding 4).
- `push.rs:150` matches `Step` exhaustively (finding 9).
- `droidless-store` has `serde_json` as a dev-dependency only, and `droidless-play` has no
  `serde-saphyr` (finding 9).
- `api-drift.yml:52–70` finds its open issue by the `api-drift` label alone (finding 7).
- `generated/orders.rs:26` sends `orders:batchGet`, not `:batchget` (finding 11).
- `Url::append_query` is form-urlencoded (`message.rs:107–110`), so a space is `+` (finding 12).
- `parse_yaml` is `droidless_core::parse_yaml` and public, not a crate-private function of
  droidless-manifest (finding 15).
- `droidless_http::trace::redact` (`trace.rs:314`) already walks a JSON value replacing secrets
  (finding 19).
- `Paging` has no body-token variant (`paging.rs:12–18`) (finding 16).
- The purchase option state `INACTIVE_PUBLISHED` (`types.rs:4273`) is not in D6 (finding 18).
- The ledger's ruling L10 places the bucket calls in droidless-cloud (finding 10).

Checked mechanically over the plan text:
- **Test names.**
  - 152 distinct names checked against lanekeep `test-naming` (shape, at most 90 characters,
    `DEFAULT_BANNED_CONDITION_STEMS`; `lanekeep.json` passes no options). 149 are the plan's own;
    3 are existing tests it names (the two setup tests, the session test). The longest is 86
    characters (`setup_asks_the_source_and_no_missing_directory_when_a_tauri_overlay_was_never_prepared`,
    existing).
  - **Six fail**: five end in the banned condition `run` (`live_check_reads_the_catalog_when_run`,
    `live_check_reads_crash_freshness_when_run`, `promo_codes_is_exit_24_with_its_checklist_when_run`,
    `integrity_link_is_exit_24_with_its_checklist_when_run`,
    `inbox_list_is_exit_24_with_its_checklist_when_run`), and one in `printed`
    (`redacted_hides_purchase_tokens_at_any_depth_when_printed`) (finding 6).
  - None of the new names collides with an existing test (`git grep` over `crates`).
- **Commit subjects.** All 18 pass `committed --commit-file -`, the longest 79 characters. A
  malformed subject was refused (exit 1), so the tool was live.
- **Error texts.**
  - 25 of the 30 written out are full texts, and each has exactly one ` — `. The other five are
    fragments with no fix: `[web]`, `[listing]`, `[config] play/<kind>/<file> …`,
    `[config] … exists` and the test's `[web] promo codes need a Play Console session`.
  - `<today − 30>` uses a minus sign, not a dash.
  - Two texts are built from parts that could add a second ` — `:
    - D20's refusal, when a step's text holds one (finding 23);
    - Task 5's misfit, whose serde reason may quote the user's value (note 30).
  - D20's template ("`<what> needs`") and its test ("promo codes need") disagree (finding 13).
- **Exit codes** against the spec's table (L327–343):
  - usage 64 (D11–D14, D24's IDs, Tasks 7–12);
  - config 10 (D24's parse, `reports download --out`);
  - account and listing 20 (D7, D24, Task 4's DRAFT, Task 12's 409);
  - input 23; web 24 (D20); build 12 (0.2); prepare 19 (0.4); run 2 (the generator).

  All are in the table. Task 11 sends a bad `--file` to usage 64 where M4 sends a bad `play/`
  file to config 10; it is an argument, so 64 stands.
- **Dependencies.** No new external crate.
  - `serde_json`, `serde-saphyr` and `sha2` are in `[workspace.dependencies]` (`Cargo.toml:27,35,49`)
    and approved.
  - No new internal edge: droidless-cloud gains nothing, and droidless-manifest stays free of
    droidless-play (the schema checks are in droidless-store).
  - Two crates need an existing workspace dependency in a new section (finding 9).
- **Commands.**
  - New command groups: `products`, `subscriptions`, `offers`, `pricing`, `orders`, `purchases`,
    `voided`, `vitals`, `errors`, `reports`, `recovery`, `device-tiers`, `notifications`,
    `promo-codes`, `integrity`, `inbox`.
  - Each gets a `cli.rs` variant, a `REGISTRY` row, a `path_of` arm, a dispatch arm and, with
    required arguments, a `registry_test` row (Global Constraints L128–130).
  - The API commands are `MayAsk` and D20's are `Never`. `notifications setup` is not named
    (note 28).
  - No new option or variant trips `cli_test`'s forbidden words (`--product`, `--subscription`,
    `--refund`, `--by`, `--revoke`, `--bucket`, `--kind`, `--cloud-project`, `--topic`, `--file`).
- **Secrets on argv.**
  - The purchase token comes only from stdin (D14), and every generated token parameter is
    `&Secret`.
  - `shown_path` redacts the segment after `tokens`, so `--verbose` and `api_error` show
    `<redacted>` or `<redacted>:<verb>`.
  - `voidedpurchases`' query `token` is redacted by `is_secret_name`.
  - The printed bodies go through D15's `redacted`.
  - What breaks is the question, not the secret (finding 3).
- **Baseline.** `lanekeep check --format agent` at `07e8fa3`: no violations. `typos` on the plan:
  clean.

Not checkable here (the implementer or the acceptance run settles them):
- whether `onetimeproducts.list` and `subscriptions.list` answer, or refuse, for an app without
  the billing permission or a payments profile (finding 4 makes the answer matter less);
- whether the reporting document uses a construct the generator does not know (Task 1's own
  rule covers it);
- whether `assert_cmd`'s `.timeout()` returns an `Output` with no exit code, or an error, when it
  kills the binary (0.5; read its source before writing the helper);
- every H-criterion.

## 1. Pairs of tasks that share a file or an interface

| Pair | Shared: produced vs consumed | Agree? |
|---|---|---|
| 0 ↔ 7–12 | `commands/mod.rs`: 0.1 changes `run`/`resumed_alike` and adds `mod_test.rs`; 7–12 add dispatch arms | Yes; different parts of the file |
| 0 ↔ 13 | 0.1's hint fix, checked by H13 (`run --project … --app … --to check`); 0.3's `docs/docker.md` line | Yes (`RunArgs.to` exists) |
| 0.2 ↔ M8 build tests | `empty_jni_libs` gains a `checkout_root` git call through the runner | Partly: existing scripted cargo build tests get one more runner call (note 26) |
| 1 ↔ 2 | `shape.rs` and `lib.rs`: 1 adds `unknown_reporting_fields` over the reporting `SHAPES`; 2 adds `to_wire`/`from_wire` over the publisher `SHAPES` | Yes, if 1 makes the walker take its table and 2 reuses it |
| 1 ↔ 7, 8, 11 | the publisher's generated output, "byte-identical" under `api: None` | Yes; `gen-api-check` proves it |
| 1 ↔ 9 | `Call::at`, `Api::Reporting`, `generated::reporting::{vitals, anomalies, types}`, `Home::token`, `unknown_reporting_fields` | Partly: `Home::token` is dead in Task 1 (finding 14); query paging is in the body (finding 16); live-check must pick the table by `call.api` (note 17) |
| 1 ↔ 10 | `Api::Storage` root and scope; `Play::{all, download}` asking `call.api.scope()`; `lib.rs` | Yes; `storage.googleapis.com` is already an API host |
| 1 ↔ M3 `apps list` | `search_apps` moves to the generated call and "keeps its signature" | Yes, if it still decodes into `ReportingApp`: M3's `search_apps_is_a_shape_error_when_an_app_has_no_package_name` needs it (note 17) |
| 1 ↔ 13 | the second pinned document vs `AGENTS.md` golden rule 14, `docs/generated-api.md`, `docs/architecture.md` | No: Task 13 updates none of them (finding 20) |
| 2 ↔ 3 | YAML read into `serde_json::Value`: Task 2's test parses with serde-saphyr, Task 3 loads with `parse_yaml` | No: the default turns `NO` into `false` (finding 1) |
| 2 ↔ 4 | `to_wire`, `money_text`, `ShapeProblem` paths (`basePlans[].…`) → `catalog_findings` and the comparison | Yes; findings use `[]`, changes use `[id]`, as each task says |
| 2 ↔ 5 | file values → Google's JSON → the generated types before sending | Yes |
| 2 ↔ 6 | `from_wire` for pull | Yes |
| 2 ↔ 7 | `parse_money` for `pricing convert`; `money_text` for human lines | Yes |
| 2 ↔ 8 | `redacted` for orders, purchases, voided purchases | Yes; it repeats droidless-http's walk (finding 19) |
| 2 ↔ 11 | `to_wire("DeviceTierConfig", …, extra)` | Partly: `extra` drops `deviceTierConfigId` silently where D18 says the file has none (note 29) |
| 3 ↔ 4 | `CatalogFile`, `PlayDir.{products, subscriptions}`, `Part::{Products, Subscriptions}`, `in_edit` | Yes |
| 3 ↔ 5 | `Parts::all()` now holds the catalog; `store validate`'s `check` plus `catalog_findings` | No: every push and pull without `--only` reads the catalog (finding 4) |
| 3 ↔ 6 | `CatalogFile::to_yaml`, `owner()` keeping unowned files | Yes; serde-saphyr's serializer quotes `NO` (`ser/quoting.rs:211`) |
| 3 ↔ 7 | D21's line reads `PlayDir.subscriptions`/`products` for the file's `state` | Yes; `play/` must be optional there (note 27) |
| 4 ↔ 5 | `Catalog`, `read_catalog`, `CatalogStep`, `Step::Catalog`, `deactivations`, `notes`, the bodies | Partly: how Play's arrays and the file's merge (finding 2); where the misfit check runs (note 30) |
| 4 ↔ M4 push | `Step` gains `Catalog`; `push.rs:150` matches `Step` exhaustively | No: Task 4's Files omit `push.rs` (finding 9) |
| 4 ↔ 6 | `Remote.catalog` in `pull_plan`; Task 4's `pull_then_plan…` test uses `from_wire` | Yes |
| 4 ↔ 5 (test text) | `GET …/subscriptions?pageSize=…` (Task 4) vs `GET …/subscriptions` (Task 5) | No: one call, two texts (note 25) |
| 5 ↔ M5 provision | the `products` area: `PlaySeen` must carry the catalog plan; apply sends it | No: Files omit `observe.rs`/`mod.rs`; apply's prune and deactivations are open (finding 5) |
| 5 ↔ 6 | `commands/store_test.rs`; Task 6's `pull_then_push_sends_nothing…` runs Task 5's push | Yes |
| 5 ↔ 7 | D8's push question vs Task 7's single-item questions | Yes; the texts differ by design |
| 5 ↔ 13 | `docs/listing.md`, `docs/provision.md` | Yes |
| 6 ↔ 7 | `convert_region_prices`: pull's `1 USD` (D4) and `pricing convert` | Yes |
| 7 ↔ 9 | `commands/live_check.rs`: `catalog` (7) and `vitals` (9) checks | Yes; 9 adds the API branch (note 17) |
| 7–12 among themselves | `cli.rs`, `registry.rs`, `registry_test.rs`, `commands/mod.rs`: additive rows | Yes |
| 8 ↔ Global Constraints | "What asks first" (consume, revoke) vs D14's token on stdin | No (finding 3) |
| 9 ↔ droidless-http | D10's body `pageToken` vs `Play::all`'s query paging | No variant exists; Task 9 loops by hand (finding 16) |
| 10 ↔ core config ↔ 13 | `UserConfig.reports_bucket` from `reports.bucket`; `docs/config.md` row | Yes |
| 10 ↔ ledger L10 | the bucket's crate: plan D12 and `architecture.md:103` say droidless-play; the ledger says droidless-cloud | No (finding 10) |
| 12 ↔ store `web.rs` | `WebStep::refusal` (D20's form) vs the test text | Partly (finding 13) |
| 12 ↔ http hosts | `pubsub.googleapis.com` into `OTHER_HOSTS` | Yes |
| 12 ↔ 13 ↔ ledger L7 | the ledger says Task 13 amends the spec's credentials and workspace tables | No: Task 13's Files omit the spec (finding 8) |

## 2. Each task against itself

| Task | Agrees with itself? |
|---|---|
| 0 | Mostly. 0.1 matches `resumed_alike` and `GlobalArgs.{project, app, config}`. 0.2 adds a git call that shifts scripted runner answers (note 26). 0.3 and 0.4 match the code. 0.5 depends on `assert_cmd`'s timeout result (not checkable here). |
| 1 | Mostly. `Home::token` has no user in Task 1 (finding 14). The api-drift second compare shares one label (finding 7). |
| 2 | No. `to_wire_keeps_region_no_as_text_when_read_from_yaml` cannot pass with serde-saphyr's defaults (finding 1). `redacted_…_when_printed` fails test-naming (finding 6). Its Files omit `droidless-play/Cargo.toml` (finding 9). |
| 3 | No. `parse_yaml` turns `NO`, `yes`, `on` into booleans (finding 1). Its `Parts::all()` change reaches every store command (finding 4). D24's "a YAML number kept as its source text" cannot be done through a `Value` (note 15). |
| 4 | No. `Step::Catalog` breaks `push.rs`'s match, and `serde_json` is a dev-dependency (finding 9). The body merge is open for arrays (finding 2). D6's DRAFT is a plan error, not a finding; `INACTIVE_PUBLISHED`; `state` in bodies and masks (finding 18). |
| 5 | No. Provision's Files and its prune and deactivations (finding 5). The misfit check's place and wording (note 30). The after-commit text drops the fix (note 21). |
| 6 | Yes. D4's three sources, carried files and the ID check agree with the tests. |
| 7 | Mostly. `live_check_reads_the_catalog_when_run` fails test-naming (finding 6). D21's line needs `play/` optional (note 27). `pricing convert`'s JSON lacks `packageName` (note 24). |
| 8 | No. `purchases_revoke_sends_a_prorated_refund_when_asked_for_one` asks with the token on stdin, which `confirm` refuses (finding 3). `orders:batchget` vs the generated `:batchGet` (finding 11). `read_input` reads everything before the 4096-byte check (note 22). |
| 9 | Mostly. The body paging loop has no home (finding 16). The `%20` filter test (finding 12). `live_check_reads_crash_freshness_when_run` fails test-naming (finding 6). Freshness and anomalies JSON lack `packageName` (note 24). |
| 10 | Yes. The URLs match `segment`'s and form-urlencoding's output (`stats%2Finstalls%2F`). Only the ledger disagrees (finding 10). |
| 11 | Mostly. `recovery deploy`/`cancel` name no `--dry-run` (note 28). `extra` and `deviceTierConfigId` (note 29). |
| 12 | Mostly. Three test names end in `_when_run` (finding 6). "need" vs "needs" (finding 13). The registry row of `notifications setup` (note 28). |
| 13 | No. The spec amendment ledger L7 assigns it is missing (finding 8). `generated-api.md`, `architecture.md` and golden rule 14 are left saying one document (finding 20). |

## 3. Conflicts (task against task, Global Constraints, spec, ledger or code)

- **Task against the code it relies on:**
  - serde-saphyr's YAML 1.1 booleans against Review Focus 1 (1);
  - `push.rs`'s match and the crates' manifests (9);
  - the generated `:batchGet` (11);
  - form-urlencoding (12);
  - the dead `Home::token` (14);
  - the paging seam (16).
- **D14 against the Global Constraints' "What asks first"** and the spec's L319 (3).
- **D7 against D6 and Review Focus 2:** arrays in a patch body (2).
- **Task 3 against M4's commands:** `Parts::all()` (4).
- **D22 against the spec's "provision apply … never deletes"** (L443) and D8 (5).
- **The plan against lanekeep** (6) and against **api-drift's issue logic** (7).
- **Task 13 against ledger L7** (8). **D12 against ledger L10** (10).

## 4. What a reviewer would treat as a defect

- **Findings 1 and 2:** a catalog value sent changed, and a push that drops a base plan or a
  region Play has. Both are Review Focus items.
- **Finding 3:** a mandated test that cannot pass.
- **Finding 4:** a text-only `store push` that now fails on a monetization permission.
- **Finding 5:** a provision apply that deactivates without the question D8 requires.
- **Finding 6:** six test names lanekeep rejects.
- **Finding 7:** two drift reports merged into one issue.
- **Findings 11 and 12:** test texts the code cannot produce.
- **Finding 19:** a second copy of droidless-http's secret walk.

Nothing the plan mandates puts a secret on argv, and no test reaches the network.

## Proposed rulings

Severity counts: **0 plan-breaking, 10 must-amend, 20 minor** (findings 11–30).

1. **Must-amend.** Review Focus 1 (L148–151), D5 (L59), Task 2 test (L367), Task 3 Rules
   (L398–401).
   - **What is wrong:** serde-saphyr reads YAML 1.1 booleans by default (`strict_booleans:
     false`), and `droidless_core::parse_yaml` keeps the defaults. So an untyped
     `regionCode: NO` arrives as `false`, and so do `n`, `no` and `off`. `FieldShape::Value`
     cannot tell a string from a boolean, so `to_wire` cannot give `"NO"` back. The named test
     fails, and a Norwegian price is sent as `regionCode: false`.

   Ruling: catalog files (Task 3) and device tier YAML (Task 11) are read with serde-saphyr's
   `strict_booleans: true` (YAML 1.2 core booleans only), through one `pub fn
   parse_yaml_value(text, shown) -> Result<serde_json::Value>` in droidless-core beside
   `parse_yaml`, which Task 2's test also uses. A `yes` written for a boolean then stays the text
   `"yes"`, and Task 5's typed check refuses it before the edit — the YAML 1.1 reading is the
   Norway problem, and the spec forbids sending a value changed — cost: one helper in core, and
   `parse_yaml` stays as it is for `droidless.yml` and `app.yml`.

   Plan text:
   - Task 3 Rules: add "read with `droidless_core::parse_yaml_value` (strict booleans)".
   - Task 2's test reads "parsed by `parse_yaml_value`". Task 2's Files add
     `crates/droidless-core/src/config.rs`.
   - Add `catalog_file_keeps_region_no_as_text_when_loaded` to Task 3.
2. **Must-amend.** D7 (L61), Task 4 Rules (L458–460), Review Focus 2 (L153–156).
   - **What is wrong:** "the body Play's resource with the file's keys written over it", sent
     with `updateMask=basePlans`, replaces the whole `basePlans` array when the file's array is
     written over Play's. A base plan Play holds and the file lacks (`RemoteOnly` without
     `--prune`) is then dropped from the body. So is a `regionalConfigs` region the file does not
     list. That silently stops sales, the anti-goal Review Focus 2 guards. D6 matches arrays by ID
     for the comparison, but D7 never says the body is merged the same way.

   Ruling: the body is Play's resource with each file value merged in by D6's rule. A mapping is
   merged key by key. An array with an ID key is merged element by element on that key: the
   file's element is merged over Play's element with the same ID, and Play's elements without a
   file counterpart stay as Play holds them. Other arrays (and `phases`, by position) are
   replaced whole. A Play-only element leaves only through `--prune`'s delete endpoints, never
   by omission from a patch — "An absent key is not managed" (spec L421) applies inside arrays
   too — cost: the merge walks the same ID table as the comparison.

   Plan text: D7, after "written over it", add "merged per D6: arrays with an ID key element by
   element, Play's other elements kept". Task 4 Tests: add
   `plan_keeps_a_play_only_base_plan_in_the_body_when_prune_is_off` and
   `plan_keeps_a_region_the_file_omits_in_the_body_when_a_price_changes`.
3. **Must-amend.** D14 (L68), Global Constraints "What asks first" (L114–117), Task 8 tests
   (L603, L605).
   - **What is wrong:** `Interaction.terminal` is whether stdin is a terminal (`app.rs:16–22`).
     D14 requires stdin to be a pipe holding the token, so `confirm` always refuses
     (`interaction.rs:37`) and `consume` and `revoke` can never be answered at a prompt.
     `purchases_revoke_sends_a_prorated_refund_when_asked_for_one`, "asked first", cannot pass
     as written.
   - **The same for the passphrase:** a vault passphrase cannot be asked either
     (`passphrase.rs:56`).
   - **This is what the spec says:** "Without a terminal it is refused unless `--yes` is given"
     (L319).

   Ruling: `purchases consume` and `purchases revoke` keep their question, which a piped stdin
   always refuses with `[input] this would ask: <question> — pass --yes` (23). Their positive
   tests pass `--yes` and assert the body; `purchases_consume_is_exit_23_when_no_input_and_no_yes`
   stays. `docs/orders.md` says that these two need `--yes`, and that a vault must be unlocked
   (`droidless unlock`) or a system store used, since the token occupies stdin — the spec's rule
   already covers a run without a terminal, and the alternatives (a token file option, reading
   `/dev/tty`) add a secret-named option or a new seam — cost: an interactive user types `--yes`
   for an irreversible action. The question text still names what is ended.

   Plan text: D14, after "`consume` and `revoke` ask first", add "(stdin holds the token, so the
   question is always refused without `--yes`)". Rename the Task 8 test
   `purchases_revoke_sends_a_prorated_refund_when_yes_is_given`, asserting the body with `--yes`.
4. **Must-amend.** Task 3 Interfaces (L382, L396), D6 (L60), Task 5 (L498–499), Task 6 (L529).
   - **What is wrong:** `Part::ALL` gains the two catalog parts, so `Parts::all()`, which every
     `store push|pull|validate` without `--only` gets (`commands/store.rs:28,75`), now reads
     `onetimeproducts.list` and `subscriptions.list` on every push and pull.
   - **For an app with no products:** an app without the billing permission, or an account
     whose service account lacks a monetization permission, may answer 403 or 400 (not checkable
     here). Every text-only push would then fail. That is a regression of M4's command.
   - **The tests:** existing `store_test` runs without `--only` (`store_test.rs:242,255,504`)
     would also meet unscripted calls.

   Ruling: a catalog part is read, planned and pulled when `--only` names it, or when `play/`
   already holds its directory (`play/products/`, `play/subscriptions/`). Otherwise it is neither
   read nor reported. `docs/listing.md` says that the first `store pull --only
   products,subscriptions` brings them in — the spec's "An absent key is not managed" (L421)
   read at the directory level, and M4's commands keep working on apps with no monetization —
   cost: a Play-only product is not listed as remote-only until the directory exists or the
   part is named.

   Plan text:
   - Task 3 Interfaces: add "`Parts::reads(part, local)`: asked by name, or the directory
     exists".
   - Task 4's `read_catalog` takes it.
   - Tests in Task 5 (`push_reads_no_catalog_when_play_has_no_catalog_directory`) and Task 6
     (`pull_reads_no_catalog_when_neither_named_nor_present`).
5. **Must-amend.** D22 (L76), Task 5 Files and tests (L484–487, L514–516).
   - **Files:** provision reads Play in `provision/observe.rs` (`PlaySeen.store_plan`,
     `observe.rs:77`), and the plan is built from `Observed` (`provision/mod.rs`). Neither file is
     in Task 5's Files, so the products area has nothing to plan from.
   - **What apply may send:** D22 does not say whether apply prunes or deactivates. The spec
     says provision apply "never deletes or revokes" (L443). D8 says a deactivation is asked
     separately, and apply asks one general question.

   Ruling: Task 5's Files add `provision/{observe,mod}.rs`.
   - `observe_play` reads the catalog (finding 4's rule) outside the edit, and plans it with
     `prune: false`. Play-only items are `drift` with the fix `droidless store push --only
     products,subscriptions --prune`.
   - Apply refuses a catalog plan whose `deactivations() > 0`, as `listing` refuses drops
     (`apply.rs:197–208`): `[listing] the products area now deactivates <n> item(s) — run
     droidless store push --only products,subscriptions, which asks first` (20).

   — It keeps provision's "never deletes" and D8's question — cost: a deactivation in a file is
   applied only by `store push`.

   Plan text: D22, add "never `--prune`; a deactivation is refused with the fix above". Task 5
   Tests: add `provision_apply_refuses_a_deactivation_when_a_file_says_inactive`.
6. **Must-amend.** Tests at L575, L635, L745–747, L370.
   - **What is wrong:** lanekeep `test-naming` rejects a condition equal to `run` or `printed`.
     The five `…_when_run` names and `redacted_hides_purchase_tokens_at_any_depth_when_printed`
     fail.

   Ruling: rename (lengths in brackets) — lanekeep is the gate — cost: none.
   - `live_check_reads_the_catalog_when_the_account_has_one_subscription` (68);
   - `live_check_reads_crash_freshness_when_the_reporting_api_answers` (63);
   - `promo_codes_is_exit_24_with_its_checklist_when_there_is_no_console_session` (74);
   - `integrity_link_is_exit_24_with_its_checklist_when_there_is_no_console_session` (77);
   - `inbox_list_is_exit_24_with_its_checklist_when_there_is_no_console_session` (74);
   - `redacted_hides_purchase_tokens_at_any_depth_when_an_order_holds_two` (68).
7. **Must-amend.** Task 1 Files (L280).
   - **What is wrong:** "a second compare, the same summary form, its own issue title". But
     `api-drift.yml` finds the open issue by the label `api-drift` alone (L59) and comments
     there. A Reporting drift would be posted on an open Play-API drift issue (and the reverse),
     and the "no change since the last comment" check would compare the two documents'
     summaries.

   Ruling: the reporting compare is a second job (or a matrix entry) with its own label
   `api-drift-reporting` and its own concurrency group. Every `gh label create`, `gh issue list
   --label` and `gh issue create --label` in it uses that label, and the summary file names the
   document — the label is the issue's identity in this workflow — cost: one more label.
8. **Must-amend.** Task 13 Files (L754–765), ledger L7.
   - **What is wrong:** the ledger rules that "Task 13 amends the spec's credentials and
     workspace tables" for `notifications setup`'s use of the Cloud login. Task 13 lists no spec
     change. The spec would keep saying "`cloud bootstrap` only" (L472), and droidless-cloud
     "only what bootstrap needs" (L205), after M9 ships the contrary.

   Ruling: Task 13's Files add the spec.
   - Credentials table: "`cloud bootstrap` and `notifications setup`".
   - Workspace row: droidless-cloud gets "Resource Manager, Service Usage, IAM, Pub/Sub: what
     bootstrap and `notifications setup` need".

   It is committed with the docs and marked as amended by M9's ledger — it carries out a ruling
   already made, without ruling again — cost: none.
9. **Must-amend.** Task 4 Files (L423–424), Task 2 Files (L330–331).
   - **What is wrong:** Task 4 adds `Step::Catalog`, but `push.rs:150` matches `Step`
     exhaustively. So droidless-store does not compile at Task 4's commit unless `push.rs`
     changes, and it is not in Task 4's Files.
   - **The manifests:** Task 4's `Catalog` and `catalog_findings` use `serde_json::Value` in
     library code, where droidless-store has `serde_json` as a dev-dependency only. Task 2's test
     parses YAML in droidless-play, which has no `serde-saphyr`.

   Ruling: Task 4's Files add `crates/droidless-store/src/push.rs` (an arm that skips
   `Step::Catalog` inside the edit, with the dead-code note until Task 5) and
   `crates/droidless-store/Cargo.toml` (`serde_json` moves to `[dependencies]`). Task 2's test
   uses finding 1's core helper, so droidless-play needs no YAML crate. Both are workspace
   dependencies already approved — a task's commit compiles — cost: none.
10. **Must-amend.** D12 (L66), Global Constraints (L104–106), Task 10, against ledger L10.
    - **What is wrong:** the ledger's fourth ruling says "the report bucket (Cloud Storage) and
      Pub/Sub calls are written by hand in droidless-cloud". The plan puts the bucket in
      `droidless-play/src/bucket.rs`, sent by `Play` with the service account's `devstorage`
      scope, and `architecture.md:103` agrees ("planned: report buckets").
    - **What a reviewer would see:** reading the ledger, a reviewer would flag Task 10 for the
      wrong crate. The ledger's subject was the spec contradiction (no discovery document to
      generate from), not the crate.

    Ruling: no new ruling on that contradiction. The ledger gains one erratum line under L10:
    "the bucket's two calls are in droidless-play (`bucket.rs`, sent by `Play` with the service
    account), per D12 and `architecture.md`; only Pub/Sub is in droidless-cloud". — droidless-cloud
    holds the person's Cloud login, and the bucket is read with the API credential (AGENTS.md
    places "Sending a Play call" in droidless-play) — cost: none.
11. **Minor.** Task 8 test (L596). The generated call is `GET …/orders:batchGet?orderIds=…`
    (`generated/orders.rs:26`), not `:batchget`. Ruling: the test text reads `orders:batchGet` —
    the generated path is right — cost: none.
12. **Minor.** Task 9 test (L632). `Url::append_query` form-urlencodes, so `errorIssueId = abc`
    is `filter=errorIssueId+%3D+abc` in `Home::calls`. Ruling: the test text reads
    `filter=errorIssueId+%3D+abc` — Google reads `+` as a space in a query — cost: none.
13. **Minor.** D20 (L74), Task 12 test (L745). The template is "`<what> needs a Play Console
    session`", the test "promo codes need". Ruling: the cause is "`<what>` needs" with `<what>`
    a singular noun phrase ("the promo codes page", "Play Integrity", "the Console inbox"), and
    the test reads `[web] the promo codes page needs a Play Console session` — one template, no
    grammar branch — cost: none.
14. **Minor.** Task 1 (L280, L299). `Home::token` is added in Task 1, which has no CLI test using
    it. Clippy with `-D warnings` then fails on dead code in a test module, where `cfg_attr(not(test))`
    does not help. Ruling: `Home::token` moves to Task 9, its first user (the live-check test,
    which needs a publisher and a reporting token) — nothing dead at a commit — cost: none.
15. **Minor.** Global Constraints (L140), Task 3 Rules (L400–401).
    - `parse_yaml` is `droidless_core::parse_yaml` (public), not a crate-private function of
      droidless-manifest.
    - "A YAML number … kept as its source text" cannot be done through a `Value` (`1.10` reads
      as `1.1`).

    Ruling: the constraint names `droidless_core::parse_yaml` and finding 1's
    `parse_yaml_value`. `regionsVersion` is text when it is a YAML string (quoted or plain, as
    `2022/02` is), and a YAML number is the finding `regionsVersion is a number — quote it:
    regionsVersion: "<version>"` — no lossy guess — cost: a user quotes a numeric version.
16. **Minor.** D10 (L64), Task 9.
    - **What is wrong:** `query` sends its `pageToken` in the body. The generator marks paging
      only for a query `pageToken` (`methods.rs:614`), and `Paging` has no body variant. So
      `Play::all` cannot follow it, and the plan names no home for the loop.

    Ruling: `vitals.rs` holds `fn query_pages(play, set, body) -> Result<Vec<Value>>`. It sends
    `call_value` with `pageToken` set from each answer's `nextPageToken`, at most `PAGE_LIMIT`
    pages, and refuses a token that comes back, with `pages_by`'s error text — the generated call
    is still the one sent, so the Global Constraint holds — cost: one small loop beside
    droidless-http's.
17. **Minor.** Tasks 1, 7, 9 (live-check; `search_apps`).
    - `live_check.rs:76` checks every answer with the publisher `unknown_fields`, so a reporting
      answer would always look clean.
    - `search_apps` on the generated call must keep decoding pages into its own
      `SearchPage`/`ReportingApp`, or M3's shape-error test turns green-by-accident or red.

    Ruling: live-check's `read` picks `unknown_reporting_fields` when `call.api ==
    Api::Reporting` (Task 9), and Task 1 keeps `search_apps`' page type — each check uses its
    own document's shapes — cost: none.
18. **Minor.** D6 (L60), Task 4 test (L477).
    - D6 calls a DRAFT state that Play does not hold "the finding", but `store validate` reads
      nothing from Play. Task 4 rightly makes it a plan error.
    - The purchase option state `INACTIVE_PUBLISHED` (`types.rs:4273`) is not covered.
    - A `state`-only change would put `basePlans` in `updateMask` and send an unneeded patch.

    Ruling:
    - D6 says "a plan error (20)" for DRAFT. `INACTIVE_PUBLISHED`, like DRAFT, only matches
      Play.
    - `state` is left out of every patch body and of the mask computation, and is sent only
      through the activate and deactivate endpoints.

    — `state` "cannot be changed by updating the resource" — cost: none.
19. **Minor.** D15 (L69), Task 2. `droidless_http::trace::redact` (`trace.rs:314`) already walks
    a value and replaces secrets. It uses `is_secret_name`, which also hides `value`, so it is
    not usable as it stands. Ruling: droidless-http exposes `pub fn redact_where(value: &mut
    Value, secret: fn(&str) -> bool)`. The trace passes `is_secret_name`, and
    `droidless_play::redacted` passes `is_secret_field` — one walk, two predicates — cost: a
    signature in droidless-http.
20. **Minor.** Task 13 Files.
    - `AGENTS.md` golden rule 14 and its last "Where" row say generated code comes "from
      `api/androidpublisher-v3.json`".
    - `docs/generated-api.md` and `docs/architecture.md:103` ("the Reporting API's
      `apps.search`"; droidless-play-gen reads one document) describe M8's state.

    Ruling: Task 13 also updates golden rule 14 and that row (both pins), `docs/generated-api.md`
    (profiles, both documents, `pin-api`), and `architecture.md`'s droidless-play and
    droidless-play-gen rows — the docs clause binds at the end — cost: none.
21. **Minor.** D7 (L61), Task 5.
    - `the listing was committed, but <cause> — fix the cause, then …` drops Google's own fix
      (a 403's permission).
    - A data safety failure after the commit skips the catalog without saying so.
    - A catalog failure after some catalog requests succeeded, with nothing committed, keeps
      M3's error and does not say what was sent.

    Ruling:
    - The after-commit fix is "`<the cause's fix>`, then run droidless store push --only
      products,subscriptions".
    - The form's after-commit error gains "; products and subscriptions were not sent" when
      catalog steps were due.
    - A catalog failure after `n > 0` catalog requests adds "after <n> catalog change(s) were
      sent" to the cause.

    — the user learns what is on Play — cost: none.
22. **Minor.** D14 (L68), Task 8. `Context::read_input` reads stdin to its end before the
    4096-byte check, so a large pipe is held in memory. Ruling: `purchase_token` reads at most
    4097 bytes (`take`) and refuses more as `[usage] the purchase token on standard input is
    longer than 4096 bytes — pipe the token alone` (64) — bounded input — cost: none.
23. **Minor.** D20 (L74), Task 12. The refusal joins the steps with "; " after the one ` — `. A
    step text holding ` — ` would make two. Ruling: `WebStep::refusal` writes each step's ` — `
    as `: `, and `web_step_refusal_joins_the_steps_when_there_are_two` adds a step holding one —
    golden rule 8 — cost: none.
24. **Minor.** Global Constraints JSON (L122–123), D23 (L77), Task 9 JSON (L620). "`packageName`
    on every per-app command", but `pricing convert`, `vitals freshness`, `vitals anomalies`
    and `errors` print "Google's answer" as is. Ruling: per-app answers are wrapped as
    `{packageName, …Google's fields}` (freshness under `freshness`, anomalies under
    `anomalies`, errors under `issues`/`reports`, conversion under `conversion`) — the
    constraint binds — cost: none.
25. **Minor.** Task 4 test (L466) vs Task 5 test (L504). One call is written `GET
    …/subscriptions?pageSize=…` in one and `GET …/subscriptions` in the other. Ruling:
    `read_catalog` sends `pageSize=1000` (Google's maximum) on both lists, and both tests read
    `GET …/subscriptions?pageSize=1000` — fewer pages — cost: none.
26. **Minor.** Part 0.2 (L225–229). `empty_jni_libs` asking `checkout_root` runs `git rev-parse`
    through the build's runner, so existing scripted cargo build tests in `build_test.rs` get
    one more call to answer. Ruling: Part 0.2's Steps add "script `git rev-parse` in the existing
    cargo build tests, answering 128 (no checkout) where the test is not about it" — the
    scripted runner answers in order — cost: none.
27. **Minor.** D21 (L75), Task 7. D21's line needs `play/`, but a single-item command can run
    without a project. Ruling: the line is added only when `context.play_dir()` resolves and
    `load` finds the file; any failure to find `play/` is silent — D21 is a hint — cost: none.
28. **Minor.** Global Constraints (L128–130), D17 (L71), Task 12.
    - `notifications setup`'s registry row is not stated.
    - "`--dry-run` on every command that changes something" is not carried into D17 for
      `recovery deploy` and `recovery cancel`.

    Ruling: `notifications setup` is `MayAsk`, as `cloud bootstrap` is. `recovery create`,
    `deploy` and `cancel` take `--dry-run` (read, print, send nothing). — the constraint binds —
    cost: none.
29. **Minor.** D18 (L72), Task 11. `to_wire`'s `extra` leaves named keys out silently, but a
    device tier file holding `deviceTierConfigId` should be refused (Google assigns it). Ruling:
    Task 11 calls `to_wire` with no `extra` and reports a top-level `deviceTierConfigId` as the
    problem `deviceTierConfigId is set by Google — remove it` — no silent drop — cost: none.
30. **Minor.** Task 5 Rules (L495–498).
    - The typed check ("deserialized into the generated type before sending") runs only at
      push, so `store validate` passes a file push then refuses, such as `newSubscriberAvailability:
      "yes"` under finding 1.
    - serde's reason may quote the value.

    Ruling: `catalog_findings` also deserializes each file's wire JSON into its generated type,
    reporting the misfit as a finding. The reason goes through `parse_yaml`'s
    `without_quoted_value`, which droidless-core exposes as `pub fn unquoted_reason(&str) ->
    String` — validate finds what push refuses, and no value is echoed — cost: one
    deserialization per file at validate, one public function in core.
