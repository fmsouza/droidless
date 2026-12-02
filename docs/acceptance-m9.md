# Milestone 9 acceptance: monetization and operations

Milestone 9: products, subscriptions and offers as files and as single-item commands, prices,
orders, purchases and voided purchases, Android vitals and errors, Play's reports, app recovery,
device tiers, real-time developer notifications, and the Console checklists.

The owner runs these, against the test app only, and records each result here in a pull request of
its own. **Every write runs first with `--dry-run`.** The commands are in
[products and subscriptions](monetization.md), [orders and purchases](orders.md),
[vitals](vitals.md), [reports](reports.md), [recovery and device tiers](recovery.md) and
[notifications](notifications.md). Nothing here was run by droidless's own CI or by the agent that
wrote the milestone: its tests script every answer and reach no network.

| # | Criterion | Result |
|---|---|---|
| H1 | CI green on the four runners; `just gen-api-check` green with both documents; `api-drift.yml` run once by hand: no issue for either document; `live-check` ok, `catalog` and `vitals` included (D26). | |
| H2 | `pricing convert 4.99 USD`: record the regions version Google answers (D4). | |
| H3 | A subscription from files: `play/subscriptions/droidless_test.yml` with one auto-renewing monthly base plan priced in the US and one free-trial offer; `store push --only subscriptions --dry-run`, then `store push`; `subscriptions show droidless_test`. Record whether one `patch?allowMissing=true` created the subscription with its base plan (D7), and whether a second base plan added later through `patch` with `updateMask=basePlans` is accepted. | |
| H4 | `store pull --only subscriptions`, then `git diff play/` is empty and `store push` sends nothing (D6). | |
| H5 | Deactivation: `state: INACTIVE` on the base plan; push asks (D8); answer yes; `subscriptions show` reads `INACTIVE`. Then `--prune` of the offer: record Google's answer to deleting an offer that was active. | |
| H6 | Only if the test app's bundle holds the billing permission: a one-time product from a file, pull, push sends nothing; record whether a product made earlier through `inappproducts` (if any) appears in `products list` (D1). Otherwise not checked. | |
| H7 | `vitals freshness crash`, `vitals query crash`, `vitals anomalies`, `errors issues`: record the answers (likely empty for the test app) and any 403 (D9). | |
| H8 | `reports list --bucket <the owner's bucket>`, then `reports download` of one file if any: record the names seen against D12's folders and the file's encoding. | |
| H9 | `orders show` of an order ID if the owner has one (a licence tester purchase), else not checked; `voided list` (expected empty). | |
| H10 | `recovery list --version-code <the internal build>`; `recovery create --versions <code> --dry-run`; a real create and `cancel` only with the owner's yes; record the statuses seen. | |
| H11 | `device-tiers list`; `device-tiers create --dry-run --file <a two-tier sample>`; a real create only with the owner's yes (configs cannot be deleted, D18). | |
| H12 | `notifications setup --cloud-project <p> --dry-run`, then for real with the owner's yes; the owner does the Console step and Send Test Message; record whether 409 or 200 came back for an existing topic and whether the grant was needed. | |
| H13 | `promo-codes`, `integrity show`, `inbox list` exit 24 with their checklists; the M8 carried hint fix: a failing `run --project <dir> --app <pkg> --to check` prints a hint with both. | |
| H14 | `orders show` with many order IDs is one `batchGet` GET, its IDs in the URL: about 34 KB for 1000. Record whether Google accepts a URL that long. | |

## Steps

Run from the repository root, with `droidless` built (`cargo build -p droidless-cli`), against the
test app (`--app <test app>`), with the service account invited to it.

1. **H1.** Read CI's last run on the milestone's pull request, and its `hygiene` job for
   `gen-api-check`. In the Actions tab, run `api-drift.yml` (`workflow_dispatch`): both legs
   (`api-drift`, `api-drift-reporting`) open no issue. Then `droidless live-check --app <test app>
   --developer <id>`: every check `ok`, `catalog` and `vitals` among them.
2. **H2.** `droidless pricing convert 4.99 USD`. Record the last line, `regions version …`.
3. **H3.** In a scratch checkout of a project for the test app, write
   `play/subscriptions/droidless_test.yml` as in [the example](monetization.md#a-subscription),
   with `regionsVersion` from H2, one base plan `monthly` (`P1M`, `price: 4.99 USD` in `US`) and one
   `trial` offer (`P7D`, `free: {}`). `droidless store push --only subscriptions --dry-run`, then
   `droidless store push --only subscriptions`. Record the requests with `--verbose`: the first
   `PATCH …/subscriptions/droidless_test?allowMissing=true…` and Google's answer. Then add a second
   base plan `yearly` to the file and push again; record whether Google took the patch with
   `updateMask=basePlans`. `droidless subscriptions show droidless_test --json`.
4. **H4.** `droidless store pull --only subscriptions`, then `git diff play/` (nothing), then
   `droidless store push --only subscriptions --dry-run` (`Nothing to send.`).
5. **H5.** Set `state: INACTIVE` on the `monthly` base plan. `store push --only subscriptions`
   asks `Deactivate 1 base plan(s), offer(s) or purchase option(s), which new buyers then cannot
   buy?`; answer yes. `subscriptions show droidless_test` reads `INACTIVE`. Then write
   `offers: []` on that base plan and run `store push --only subscriptions --prune`; record what
   Google answers to the deletion of an offer that was active.
6. **H6.** Only if the test app's bundle declares `com.android.vending.BILLING`: write
   `play/products/droidless_coins.yml` as in [the example](monetization.md#a-one-time-product),
   push it (`--dry-run` first), pull, and push again (`Nothing to send.`). If a product was made
   earlier through `inappproducts`, record whether `droidless products list` shows it.
7. **H7.** `droidless vitals freshness crash`, `vitals query crash`, `vitals anomalies`,
   `droidless errors issues`. Record each answer, and the text of any 403.
8. **H8.** Copy the bucket's URI from Play Console › Download reports. `droidless reports list
   --bucket <it>`; record the folders and names seen against [the kinds table](reports.md#reports-list),
   in particular the per-app names' shape (`_<package>_` then six digits). `reports download` of one
   statistics file; record its encoding (`file <name>`; UTF-16 expected).
9. **H9.** With an order ID from a licence tester's purchase: `droidless orders show <id>`; record
   that no purchase token is printed. `droidless voided list`.
10. **H10.** `droidless recovery list --version-code <the internal build's code>`;
    `droidless recovery create --versions <code> --dry-run`. Only with the owner's yes: the same
    without `--dry-run`, `recovery list` again, `recovery cancel <id>`, `recovery list` again.
    Record each status.
11. **H11.** `droidless device-tiers list`; write a two-tier sample as in
    [the example](recovery.md#device-tiers-create) with a second tier at `level: 2`;
    `droidless device-tiers create --file <it> --dry-run`. Only with the owner's yes, without
    `--dry-run`: it can never be deleted.
12. **H12.** `droidless notifications setup --cloud-project <p> --dry-run --verbose`. Only with the
    owner's yes, without `--dry-run`. The owner does the Console step and Send Test Message. Run
    it once more with `--verbose`; record whether making the existing topic answered 409 or 200,
    and whether the grant was needed the first time.
13. **H13.** `droidless promo-codes`, `droidless integrity show`, `droidless inbox list`: each exits
    24 and prints its checklist. Then, in a project whose build fails at `check`, `droidless run
    --project <dir> --app <pkg> --to check`: the resume hint names both `--project` and `--app`.
14. **H14.** `droidless orders show` with 1000 order IDs (the owner's IDs repeated with made-up
    ones of the same shape is enough; Google answers for the ones it has): record whether Google
    accepts the URL or answers 414 or 400.

## Not checked

- Purchases and refunds without a real order: `orders refund`, `purchases show`, `acknowledge`,
  `consume`.
- `purchases defer` and `purchases revoke`: there is no live subscription.
- `recovery deploy`: it reaches users.
- Windows against the real account (M10).
