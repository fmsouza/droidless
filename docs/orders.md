# Orders and purchases

`orders`, `purchases` and `voided` read what buyers bought, and act on it: refund an order,
acknowledge, consume or revoke a purchase, push a renewal back.

```bash
droidless orders show GPA.1234-5678-9012-34567
droidless orders refund GPA.1234-5678-9012-34567 --dry-run
droidless purchases show subscription < token.txt
droidless purchases consume --product coins --yes < token.txt
droidless voided list --since 2026-11-15
```

Every command takes `--app` and `--json`.

**The service account needs "View financial data"** in Play Console › Users and permissions. A 403
says so in its fix: `… — <Google's fix>; the service account needs View financial data in Play
Console › Users and permissions` (exit 20).

**No purchase token is printed.** Google's answers carry purchase tokens (`purchaseToken`,
`linkedPurchaseToken`, …). droidless replaces every value under a key named like a secret with
`<redacted>`, in the human output and in `--json` alike, and `--verbose` hides them too. To find a
purchase again, use its order ID.

## `orders show`

```bash
droidless orders show GPA.1234-5678-9012-34567
droidless orders show GPA.1234-5678-9012-34567 GPA.2345-6789-0123-45678
```

Prints each order as Google sends it, as indented JSON, with its tokens hidden. One ID is
`orders.get`; two to 1000 are one `orders.batchget`. The same ID given twice is read once. More than
1000 is `[usage] 1001 order IDs are more than Google reads at once — pass at most 1000 order IDs to
one command` (exit 64). When Google returns none of the orders, it prints `No orders found.`; when
it returns some, it names the others on standard error: `Google returned no order for GPA.2.`

```json
{
  "packageName": "com.example.app",
  "orders": [
    {
      "orderId": "GPA.1234-5678-9012-34567",
      "state": "PROCESSED",
      "total": { "currencyCode": "USD", "units": "4", "nanos": 990000000 },
      "purchaseToken": "<redacted>"
    }
  ]
}
```

An order ID is letters, digits, `.`, `_` and `-`, at most 100. Anything else is refused before any
request: `[usage] x/y is not an order ID — pass an ID such as GPA.1234-5678-9012-34567` (exit 64).

## `orders refund`

```bash
droidless orders refund GPA.1234-5678-9012-34567 --dry-run
droidless orders refund GPA.1234-5678-9012-34567
droidless orders refund GPA.1234-5678-9012-34567 --revoke
```

Refunds an order. `--revoke` also ends the buyer's access to what the order bought, at once. It
asks first: `Refund order GPA.1234-5678-9012-34567 and revoke the purchased item? This cannot be
undone.` `--yes` answers it; without a terminal, or under `--no-input`, it is exit 23. Say no and
it prints `Kept order GPA.1234-5678-9012-34567.`

`--dry-run` reads the order and sends no refund: `Would refund order GPA.1234-5678-9012-34567: 4.99
USD, PROCESSED.` Its JSON holds the `total`, the `state` and the whole `order`. Google refuses to
refund an order older than three years.

```json
{
  "packageName": "com.example.app",
  "orderId": "GPA.1234-5678-9012-34567",
  "action": "refund",
  "revoke": true,
  "changed": true,
  "dryRun": false
}
```

## `purchases`: the token comes from standard input

A purchase is found by its purchase token, which is a secret. droidless never takes it as an
argument, where the shell history and the process list would keep it. **Pipe it in:**

```bash
droidless purchases show product < token.txt
droidless purchases show subscription < token.txt
droidless purchases acknowledge product --product coins < token.txt
droidless purchases acknowledge subscription --subscription pro < token.txt
droidless purchases consume --product coins --yes < token.txt
droidless purchases revoke --refund prorated --yes < token.txt
droidless purchases defer --by P30D < token.txt
```

droidless reads one token from standard input, without the spaces and line breaks around it, at
most 4096 bytes.

| Standard input | Answer (exit 64) |
|---|---|
| a terminal | `[usage] droidless reads the purchase token from standard input, which is a terminal — pipe it in: droidless purchases show product < token.txt` |
| empty | `[usage] there is no purchase token on standard input — pipe the token into droidless` |
| over 4096 bytes | `[usage] the purchase token on standard input is longer than 4096 bytes — pipe the token alone` |

Since standard input holds the token, droidless cannot ask anything there:

- **`consume` and `revoke` need `--yes`.** They end what the buyer has, so they ask first, and
  without `--yes` the question is refused: `[input] this would ask: Consume the purchase of product
  coins? The buyer can buy it again. — pass --yes` (exit 23).
- **The credential must not need a passphrase.** A key in droidless's vault needs the vault held
  open by [`droidless unlock`](secrets.md#staying-unlocked) first; a system store, or a key in the
  environment, needs nothing. Otherwise the vault's question is refused too (exit 23).

### The commands

| Command | Google's call | Asks |
|---|---|---|
| `show product` | `purchases.productsv2.getproductpurchasev2` | no |
| `show subscription` | `purchases.subscriptionsv2.get` | no |
| `acknowledge product --product <id>` | `purchases.products.acknowledge` | no |
| `acknowledge subscription --subscription <id>` | `purchases.subscriptions.acknowledge` | no |
| `consume --product <id>` | `purchases.products.consume` | `Consume the purchase of product <id>? The buyer can buy it again.` |
| `revoke --refund prorated\|full` | `purchases.subscriptionsv2.revoke` | `Revoke the subscription purchase with a prorated refund? The buyer loses access now.` |
| `defer --by <duration>` | `purchases.subscriptionsv2.get`, then `defer` with its `etag` | no |

- **Acknowledge** a purchase your app has not: Google refunds an unacknowledged purchase after three
  days.
- **Consume** a one-time product so the buyer can buy it again.
- **Revoke** ends a subscription at once and refunds it: `prorated` refunds the unused part of the
  period, `full` all of it.
- **Defer** pushes the next renewal back by `P<n>D`, `P<n>W`, `P<n>M` or `P<n>Y`. Anything else is
  `[usage] P1X is not a duration droidless sends — write it as P30D, P2W, P1M or P1Y` (exit 64).

`--dry-run`: `acknowledge`, `consume` and `revoke` send nothing, need no credential, and say
`Would consume the purchase of product coins.` `defer --dry-run` asks Google to check the deferral
without applying it (`validateOnly`), so Google's own answer is the dry run. A product or subscription ID is checked
before any request, as [the catalog commands](monetization.md#one-item-at-a-time) check it.

`show` prints the purchase as Google sends it, with its tokens hidden; `--json` is
`{packageName, purchase}`. The others:

```json
{
  "packageName": "com.example.app",
  "action": "consume",
  "subject": "the purchase of product coins",
  "changed": true,
  "dryRun": false
}
```

`revoke` and `defer` add Google's answer as `response`, its tokens hidden.

## `voided list`

```bash
droidless voided list
droidless voided list --since 2026-11-15 --subscriptions --partial
```

The purchases Google voided: refunded, charged back or cancelled. Google keeps them for 30 days.

- `--since <YYYY-MM-DD>`: only those voided on or after that day. A day more than 30 days back is
  `[usage] Google keeps voided purchases for 30 days — pass a date after <day>` (exit 64).
- `--subscriptions` lists subscription purchases too; `--partial` includes quantity-based partial
  refunds.

One line per voided purchase: the order, when it was voided, the reason, who voided it and the
quantity.

```text
GPA.1234-5678-9012-34567  2026-12-01T12:00:00Z  remorse  developer  1
```

The reason is Google's code by name (`other`, `remorse`, `not_received`, `defective`,
`accidental_purchase`, `fraud`, `friendly_fraud`, `chargeback`, `unacknowledged_purchase`), the
source `user`, `developer` or `google`; a code droidless does not know prints as its number. `No
voided purchases found.` when there are none. `--json` is `{packageName, voidedPurchases}`, Google's
entries with their tokens hidden.

## Exit codes

| Code | When |
|---|---|
| 0 | Done, dry run, or you declined the question. |
| 20 | `account`: no credential, or Google refused (a 403 names "View financial data"), or `defer` got no `etag`. |
| 23 | `input`: a question under `--no-input` or without a terminal, and always for `consume` and `revoke` without `--yes`; a vault passphrase that cannot be asked. |
| 64 | `usage`: an order, product or subscription ID that is not one; more than 1000 orders; no token, or a terminal, on standard input; a token over 4096 bytes; a duration droidless does not send; a `--since` that is not a date or is too old; no app. |
