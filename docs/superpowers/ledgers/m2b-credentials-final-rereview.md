# M2b (credentials) — final fix wave re-review

Range `76215a0..f624426` (6 commits). Read in one pass: the contract, `m2b-credentials-final-review.md`
("Fix now", I1, M1, M2, M3, M5, M7, M11, D1), the controller's rulings at the end of
`m2b-credentials.md` (I1 and D1 bind), `final-fix-report.md`, the diff file, and the source at HEAD
wherever a path left the diff (`commands/auth.rs` `kind_of`/`in_file`/`status`, `commands/cloud.rs`
`without_login`, `droidless-http/src/{hosts,message}.rs`, every `api_error` caller,
`droidless-core/src/{fs,env}.rs`). No test was run: the report names the covering tests with their
red and green, and nothing in the code raised a doubt they leave open. The working tree was not
changed apart from this file.

## Finding verdicts

- **I1. The rescue text leads to an entry that `revoke` removes and does not revoke** — ADDRESSED.
  - Half 1: `secrets import` of kind `service-account` records the fields from a full parse,
    `crates/droidless-cli/src/commands/secrets.rs:254` → `service_account_fields` (`:639`) →
    `auth::account_in` (`commands/auth.rs:76`): `ServiceAccountKey::parse` → `Account::of_key`, or
    `ExternalAccount::parse` → `type: external_account` alone, the same code `auth service-account
    import` uses; errors go through `in_file` (path, nothing of the file). The file's fields are
    `extend`ed over `--field`s of the same name. Tests: `secrets_test.rs`
    `import_records_the_accounts_fields_when_the_file_is_a_service_account_key`,
    `import_records_only_the_type_when_the_file_is_a_workload_identity`,
    `import_is_a_config_error_naming_the_file_when_a_service_account_key_is_broken` (asserts no
    `LEAK`, store empty).
  - Half 2, per the ruling: only `type: external_account` is removed alone (`auth.rs:317`); an entry
    with `clientEmail` and `keyId` is revoked from them (`:318-324`); any other entry is read
    (`:356`, `read_key` `:444`): an `external_account` secret is only removed, a key is parsed with
    `ServiceAccountKey::parse` and revoked as usual, anything else is
    `[account] the stored entry <name> holds no service account key droidless can read — delete the
    key in the Google Cloud console and run droidless secrets rm <name>` (exit 20, entry kept,
    nothing sent; the parse error is dropped, so nothing of the secret is quoted; one ` — `).
    `revoke` was already `MayAsk`. Tests: `auth_test.rs`
    `revoke_reads_the_stored_key_and_deletes_it_at_google_when_the_entry_names_no_key`,
    `revoke_only_removes_an_entry_naming_no_key_when_it_holds_a_workload_identity`,
    `revoke_is_an_account_error_and_keeps_an_entry_naming_no_key_when_it_holds_no_key`,
    `revoke_reads_no_secret_when_an_entry_naming_no_key_is_revoked_in_a_dry_run`.
  - The scenario end to end: `cloud_test.rs`
    `revoke_deletes_the_key_at_google_when_it_was_stored_by_the_rescue_command` parses the printed
    rescue fix, runs that `secrets import`, then `revoke --yes` sends the `DELETE` to
    `…/serviceAccounts/<email>/keys/ab12` and the entry is gone.
  - Docs: the `credentials.md` warning paragraph is dropped and the revoke section says how an
    unnamed entry is handled; `secrets.md` (service-account entry and rescue-file paragraphs).
  - The fixer's concerns, judged:
    - A broken key is now refused at `secrets import` (was stored). Correct: it could neither be
      used nor revoked; the refusal is `[config]`, names the path, quotes nothing. Intended by the
      finding ("from the parse `check_service_account` already does").
    - An entry with `clientEmail` + `keyId` and no `type` is now revoked at Google. Consistent with
      the ruling (only `external_account` is removed alone). Such an entry can only come from a
      pre-fix `secrets import` with hand-given `--field`s; the question names the key and the
      email. See N2.

- **M1. "Several" in `auth status --json`; the resolver's error is not `[config]`** — ADDRESSED.
  - `"several": several` in the document (`commands/auth.rs:682`), always present, `[]` unless
    several fit with no developer (`:625`, `:643`). The resolver's error is `Stage::Usage`
    (`crates/droidless-secrets/src/resolve.rs:117`), so `api` exits 64.
  - Tests: `resolve_is_a_usage_error_naming_the_entries_when_several_developers_have_one`,
    `status_names_the_entries_in_several_when_several_fit_and_no_developer_is_given`,
    `status_gives_an_empty_several_when_one_credential_is_found`,
    `api_is_a_usage_error_naming_the_entries_when_several_fit_and_no_developer_is_given` (exit 64,
    nothing sent).
  - Docs: `api.md` exit-64 row; `credentials.md` JSON example, bullet and the error with exit 64;
    `secrets.md`.

- **M2. Bootstrap's closed-store fix** — ADDRESSED.
  - `commands/cloud.rs:57`: without `--github` under `DROIDLESS_NO_SECRET_STORE=1`, `closed_store()`
    (`:157`): `[account] the secret store is closed here (DROIDLESS_NO_SECRET_STORE=1) — run it
    where droidless may open the store, or use droidless cloud bootstrap --github` (one ` — `).
    `--github` still plans (guard test). Tests:
    `bootstrap_says_to_run_where_the_store_opens_when_the_store_is_closed`,
    `bootstrap_plans_the_federation_when_the_store_is_closed_and_github_is_given`. Docs: `cloud.md`
    paragraph and exit-20 row.
  - The dry run that refuses: acceptable. Before the wave `bootstrap --dry-run` already stopped there
    (`has_entry` opened the store and failed with the generic text); only `create --dry-run` changes,
    because `always_new_key` short-circuited `has_entry`. Under a closed store the real run cannot
    succeed (`bootstrap` cannot even tell whether a key is wanted, since it cannot list the store),
    so a dry run that stops with the real run's error and fix predicts it faithfully. The finding
    offered this option ("give bootstrap its own fix"). It differs from the no-login dry run (exit 0
    with the steps by hand), which has a by-hand route to print; documented in `cloud.md`.

- **M3. The 401 fix by host** — ADDRESSED.
  - `crates/droidless-http/src/google.rs:89` → `unauthorized` (`:106`): an `API_HOSTS` host keeps
    "check it with droidless auth status"; every other host (the Cloud hosts) gets "your Google
    Cloud login was refused; run gcloud auth application-default login again, or give a fresh
    DROIDLESS_GCLOUD_ACCESS_TOKEN". `is_api_host` (`:101`) is shared with the 403 branch (`:130`).
    Every `api_error` caller checked: `droidless-cloud` (`lib.rs:140`, `:175`; `plan.rs:209`;
    `apply.rs`; `federation.rs:196`) are Cloud hosts; `api.rs:63` and `paging.rs:25` are API hosts;
    `external_account.rs:457` takes only the cause and sets its own fix, so the federation path is
    untouched. Test `api_error_says_to_log_in_to_cloud_again_when_a_cloud_host_answers_401` (one
    ` — `). Docs: `cloud.md` "401: the login was refused".
  - The token from `DROIDLESS_GCLOUD_ACCESS_TOKEN` still resent once unchanged after a 401:
    acceptable. The finding's "now" item was the text ("Pick the 401 fix by host"); the resend is
    bounded (one retry, `client.rs`), costs one request, and the new fix tells the user to give a
    fresh token. Not a defect worth a behaviour change in this wave.

- **M5. The federation token file** — ADDRESSED.
  - Relative refused at parse: `crates/droidless-google-auth/src/external_account.rs:174`,
    `[config] this workload identity file names its token file by a relative path — give
    credential_source.file as an absolute path`. Since `secrets import` and `auth service-account
    import` both parse, a relative path is refused at import as well as at use.
  - Regular file at read: `external_account.rs:333` → `droidless_core::fs::read_secret_file`
    (`crates/droidless-core/src/fs.rs:54`): `std::fs::metadata` (a `stat`, which opens nothing) is
    checked before `File::open`, so a FIFO with no writer or a terminal is refused without blocking;
    the opened file's metadata is checked again. `metadata` follows symlinks, so a projected token
    behind a symlink (Kubernetes) still reads. `read_secret` is unchanged, rightly: `NAME_FILE` and
    `secrets import --file <(…)` read pipes. A swap of the path between `stat` and `open` could still
    block, but needs write access to the token's directory; out of the finding's scope.
  - Tests: `fs_test.rs` `read_secret_file_holds_the_bytes_when_the_path_is_a_regular_file`,
    `read_secret_file_is_a_config_error_when_the_path_is_not_a_regular_file` (a directory,
    `/dev/null`); `external_account_test.rs`
    `parse_is_a_config_error_when_the_token_file_path_is_relative`,
    `token_is_a_config_error_that_sends_nothing_when_the_token_file_is_not_a_regular_file`. A FIFO
    is untested, but takes the same pre-open branch as `/dev/null` (a character device). Windows
    fixtures use `C:\run\token`; not run on Windows (CI's leg will).
  - Docs: `credentials.md` "Another CI system: a token file", both errors.

- **M7. `create` names the key it replaces** — ADDRESSED.
  - `commands/cloud.rs:52-61` (`stored_entry`, `replacing` at `:168`), the plan line (`:273`) and the
    result (`:135`, `:317`): `…stored as <name>, replacing the stored key <keyId>, which stays valid
    at Google until you delete it.`; without a `keyId` the same without it; a workload identity
    entry says `replacing the stored workload identity file`. Bootstrap without `create` keeps
    `Wanted::Nothing`. The no-login path makes no key, so it has nothing to name. Test
    `create_names_the_replaced_key_in_the_plan_and_the_result_when_the_store_has_one`. Docs:
    `credentials.md` "Making a new key".
  - Text only, not `--json`: the finding asked for the plan line and the result, both text. The
    plan line is a message (stderr), so a `--json` real run still shows it; a `--json --dry-run`
    does not. See N3.

- **M11 and D1. Docs** — ADDRESSED.
  - `docs/architecture.md:47`: what exists, and "planned: rate limit, resumable and multipart
    upload".
  - `docs/security.md:246-250`: "Errors hide the same things" is gone, replaced by the errors' own
    rule; the 200 and 300 limits match `token.rs:43` and `google.rs:10`/`operation.rs:11`. The new
    rule claims one thing too many; see N1.
  - `docs/security.md:266`: "Wiping is best-effort", as the D1 ruling says (response, TLS and JSON
    parse copies unwiped; an hour at most; the hardening; long-lived secrets never through a
    `Value`).

## New breakage in the fix diff

- **N1 (Minor, docs). `security.md:247` says errors quote "never a query"; a refused URL is quoted
  with its query.** `Url::parse` refuses with `without_userinfo(text)`, the whole URL less its user
  part (`crates/droidless-http/src/message.rs:51-60`); `droidless api` passes the user's target
  through it, and `credential_url` (`external_account.rs`) a federation file's URL. That is the
  routed M6 (M3), so the gap is known, but the security doc now states its opposite. One clause:
  "never a query, except in a URL droidless refuses, which is quoted less its user part (until M3)".
  Ledger with M6.
- **N2 (Minor). `revoke` trusts hand-given fields over the secret.** An entry with `clientEmail` and
  `keyId` but no `type` (only a pre-fix `secrets import … --field keyId=…` makes one) is revoked by
  those fields without reading the secret, so a typo deletes another key of that account at Google.
  The question names key and email, `--yes` skips it. Within the ruling; noted for the ledger.
- **N3 (Minor). The replaced key is not in `create`'s `--json`,** and a `--json --dry-run` prints no
  plan text, so a JSON reader cannot see it. A `replaces: {"keyId": …}` field would close it; not
  asked by M7.
- **N4 (Minor, text).** `revoke --dry-run` of an unnamed entry says "Would read the key …, delete it
  at Google" even when the secret turns out to be a workload identity file (only removed); the dry
  run reads no secret, so it cannot know. Acceptable; "if it holds a key" would be exact.

No Critical or Important breakage. Every new error has exactly one ` — ` (`closed_store`,
`read_key`, the relative-path refusal, `read_secret_file`, `unauthorized`, the `Usage` resolver
error), checked by the tests listed above.

## Out-of-scope observations

None.

## Verdict

**Fix round: all findings addressed, no new Critical/Important breakage.** I1, M1, M2, M3, M5, M7,
M11 and D1 are ADDRESSED. N1 to N4 are Minor and go to the ledger; N1 (one clause of
`security.md`) is the cheapest to take now, otherwise with M6 in M3.
