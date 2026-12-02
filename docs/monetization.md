# Products and subscriptions

droidless keeps an app's one-time products and subscriptions as files in `play/`, next to
[the listing](listing.md), and sends them with `store push`. It also reads and changes one item at
a time on Play, and asks Google what a price is in every region.

```bash
droidless store pull --only products,subscriptions
droidless store push --only subscriptions --dry-run
droidless store push --only subscriptions
droidless subscriptions list
droidless subscriptions deactivate pro --base-plan monthly
droidless pricing convert 4.99 USD
```

> **Before your first push of a one-time product:** droidless sends one-time products through
> Google's new one-time products API (`monetization.onetimeproducts`), never through the older
> `inappproducts` API. Google says a product created or changed through the new API **can no
> longer be managed through `inappproducts`**. If your own backend still writes products through
> `inappproducts`, the first push that changes a product takes that path away for it, for good.
> The plan says so: whenever a push would change a product Play already holds, it ends with
> `Note: one-time products are sent through Google's new one-time products API; a product it
> changes can no longer be managed through the older inappproducts API`.

## The files

```text
play/
  products/
    premium.yml
  subscriptions/
    pro.yml
```

- **`products/<productId>.yml`** is one one-time product. **`subscriptions/<productId>.yml`** is
  one subscription, with its base plans and their offers. The file name is the ID: a product ID is
  lower-case letters, digits, dots and underscores, starting with a letter or a digit; a
  subscription ID is the same, at most 40 characters. Any other name is a validate error.
- Only `.yml` files, in lower case, are read. A `.yaml` file there, or one ending in `.YML` or
  another case, is a validate error (`is not read: droidless reads .yml files — rename it`), so a
  push stops before `--prune` could delete the item it holds. Other files are kept as they are.
- Each file is Google's own resource, written as YAML, with Google's own field names: the
  [`Subscription`](https://developers.google.com/android-publisher/api-ref/rest/v3/monetization.subscriptions)
  and [`OneTimeProduct`](https://developers.google.com/android-publisher/api-ref/rest/v3/monetization.onetimeproducts)
  pages of Google's reference describe every key. A key that the pinned API does not list is a
  validate error (`basePlans[].regionalConfig is not a field of BasePlan`).

### When the files are read

A catalog part (`products`, `subscriptions`) is read, compared and pulled only when `--only` names
it, or when `play/` already holds its directory. Without either, it is not read and not reported,
so an app without products sees no change in `store push` and `store pull`, and a product that only
Play holds is not listed until the directory exists or you name the part.

So the first pull is `store pull --only products,subscriptions`. It writes one file per item Play
holds. If Play holds none of a part, no directory is made (pull carries no empty directory); name
the part with `--only` until there is a file.

### A subscription

```yaml
regionsVersion: "2022/02"
listings:
  - languageCode: en-US
    title: Pro
    benefits: [No ads]
basePlans:
  - basePlanId: monthly
    state: ACTIVE
    autoRenewingBasePlanType:
      billingPeriodDuration: P1M
    regionalConfigs:
      - regionCode: US
        newSubscriberAvailability: true
        price: 4.99 USD
    offers:
      - offerId: trial
        state: ACTIVE
        phases:
          - duration: P7D
            recurrenceCount: 1
            regionalConfigs:
              - regionCode: US
                free: {}
        regionalConfigs:
          - regionCode: US
            newSubscriberAvailability: true
        targeting:
          acquisitionRule:
            scope:
              thisSubscription: {}
```

It is Google's `Subscription` with three changes:

- `packageName`, `productId` and `archived` are left out. The file name is the ID. A file that
  holds one of them is a validate error (`productId is set by the file name — remove it`).
- `regionsVersion` is a top-level key ([below](#regionsversion)).
- Each base plan holds its offers as `offers:`, each Google's `SubscriptionOffer` without
  `packageName`, `productId` and `basePlanId`, which are validate errors there too.

A base plan **without an `offers` key** does not manage its offers: Play's stay as they are. A base
plan with `offers: []` manages them, so an offer that only Play holds is listed under `On Play
only`, and `--prune` deletes it. In the same way, a file without `basePlans` does not manage the
base plans.

### A one-time product

```yaml
regionsVersion: "2022/02"
listings:
  - languageCode: en-US
    title: Premium
purchaseOptions:
  - purchaseOptionId: buy
    state: ACTIVE
    buyOption:
      legacyCompatible: true
    regionalPricingAndAvailabilityConfigs:
      - regionCode: US
        price: 0.99 USD
        availability: AVAILABLE
```

It is Google's `OneTimeProduct` without `packageName`, `productId` and Play's own `regionsVersion`
output, plus the top-level `regionsVersion` key; `packageName` or `productId` in the file is a
validate error, as for a subscription. Purchase options are Google's: `buyOption` or
`rentOption`, `regionalPricingAndAvailabilityConfigs`, `newRegionsConfig`, `state`. One-time product
offers (discounts, pre-orders) are not managed: pull writes none and push never sends one.

### `regionsVersion`

Google requires a regions version on every create and update, and push never guesses it. Every
catalog file holds it as text:

```yaml
regionsVersion: "2022/02"
```

- A file without it is a validate error: `has no regionsVersion — add regionsVersion:
  "<version>"; droidless pricing convert 1 USD prints the current one`.
- A YAML number is an error too (`regionsVersion is a number — quote it: regionsVersion:
  "<version>"`), since a number cannot give back the text you wrote (`1.10` reads as `1.1`). Quote
  it, or write it plain when it is not a number (`2022/02` is text).
- Pull keeps the version of the file it replaces. For a new file it takes Play's version of a
  one-time product, else the one a single `pricing convert 1 USD` answers: one call per pull, only
  when a file needs it.

An old version can make Google refuse a price in a region added since. Google's message names it.

### Prices

A price is text: an amount, a space and an upper-case currency code.

```yaml
price: 4.99 USD
```

`4.99 USD` is sent as Google's `{currencyCode: USD, units: "4", nanos: 990000000}`. Pull writes a
price back as the shortest decimal, with at least two decimals when it has a fraction: `4.90 EUR`,
`5 JPY`, `0 USD`, `0.000000001 USD`. Every field that Google types as money holds text (`price`,
`usdPrice`, `eurPrice` and the others); a money object written out in full
(`{currencyCode, units, nanos}`) is accepted too.

A number (`price: 4.99`), a comma (`4,99 EUR`), a sign or a lower-case code is a validate error:
`<key> is not a price droidless reads — write it as 4.99 USD`.

The files are read as YAML 1.2, so `yes`, `no` and `on` are text, not booleans. A `yes` written for
a boolean field is a validate error, never sent changed.

### Errors in a file

A file that is not YAML, whose top level is not a mapping, or that is over 1 MiB, is a `[config]`
error that names it (exit 10), as `play/app.yml` is. Everything else is a `store validate` finding,
and an error finding stops `store push` before it reads anything from Google (`[listing] play/ has 1
problem(s)`, exit 20): a file name that is not an ID, a base plan, offer or purchase option ID that
is not lower-case letters, digits and hyphens (at most 63), a key the pinned API does not list, a
value of the wrong kind, a price, a state droidless does not know, a missing `regionsVersion`, or
the same ID twice in one list.

```text
error  play/subscriptions/pro.yml  basePlans[].regionalConfig is not a field of BasePlan
error  play/subscriptions/pro.yml  basePlans[monthly].regionalConfigs[US].newSubscriberAvailability does not fit Subscription: …
```

## How push compares and sends

`store push` reads Play's catalog before it opens the edit, so one question covers all of it. Its
diff shows each item:

```text
Changes to com.example.app:
~ subscriptions subscriptions/pro
    basePlans[monthly].regionalConfigs[US].price: "4.99 USD" -> "5.99 USD"
    listings[en-US].title: "Old" -> "Pro"
~ subscriptions subscriptions/pro/monthly/trial
    state: "INACTIVE" -> "ACTIVE"
On Play only (kept; --prune deletes them):
  products products/coins
Dry run: nothing was sent.
```

### What is compared

- **Only what the file holds.** A key you leave out keeps Play's value, so Google's defaults
  (`resubscribeState`, `prorationMode`, a `newSubscriberAvailability` of `false`) never show as
  changes.
- **Lists are matched by their ID, whatever their order:** `listings` by `languageCode`,
  `regionalConfigs` and `regionalPricingAndAvailabilityConfigs` by `regionCode`, `basePlans` by
  `basePlanId`, `offers` by `offerId`, `purchaseOptions` by `purchaseOptionId`. `phases` match by
  position. Other lists compare whole.
- **Prices compare by value:** `5 USD` is Play's `{units: "5"}`.
- A change names the leaf that differs: `listings[en-US].title`,
  `basePlans[monthly].regionalConfigs[US].price`. A price shows as price text, other text bare in
  quotes, anything else as compact JSON.
- So a pull followed by a push sends nothing.

### `state`

`state` is managed, but never through a patch: Google changes it only through its activate and
deactivate calls.

- `ACTIVE` and `INACTIVE` are sent through those calls.
- `INACTIVE` on a base plan, offer or purchase option that is not on sale (a `DRAFT`, or a
  purchase option `INACTIVE_PUBLISHED`) leaves it as it is: Google deactivates only an active item.
- `DRAFT` and `INACTIVE_PUBLISHED` can only match what Play holds. Anything else stops the push:
  `[listing] play/subscriptions/pro.yml: basePlans[monthly].state DRAFT cannot be set: Play holds
  ACTIVE — write ACTIVE or INACTIVE` (exit 20).

### What is sent

The catalog is **outside the edit**. Push sends it after the edit's commit and after the data
safety form, one request per item, in this order:

1. products: the patch, then the purchase option states (`purchaseOptions.batchUpdateStates`);
2. subscriptions (patch), then offers (patch);
3. base plan activations, offer activations, offer deactivations, base plan deactivations;
4. with `--prune`, the deletions: offers, base plans, subscriptions, products.

Every create and update is a `patch` with `allowMissing=true`, so a missing item is created. It
carries the file's `regionsVersion.version`, and an `updateMask` of the top-level fields that
differ. The body is Play's resource with your file's keys written over it, list items merged by
their ID; an item only Play holds stays as Play holds it, and leaves only through `--prune`.

**A price change reaches new subscribers only.** Moving existing subscribers to a new price
(Google's price migration) is not part of droidless; use [`droidless api`](api.md).

### What push asks first

A deletion, as for the listing, and a **deactivation**: a base plan, offer or purchase option going
from `ACTIVE` to `INACTIVE` stops new buyers.

| The plan… | The question |
|---|---|
| deletes only | `Delete 2 item(s) that exist only on Play?` |
| deactivates only | `Deactivate 1 base plan(s), offer(s) or purchase option(s), which new buyers then cannot buy?` |
| does both | `Delete 2 item(s) that exist only on Play, and deactivate 1 base plan(s), offer(s) or purchase option(s)?` |

`--yes` answers it. Without a terminal, or under `--no-input`, it is exit 23 and nothing is sent.

Google deletes only a draft base plan or offer, and a subscription that never had a published base
plan. Push does not check that first: Google's refusal is the error, after the question.

### When a send fails

- Before anything is sent, Google's error is the error, as for the listing.
- A failure after some catalog requests went through says how many: `[account] … answered 400,
  after 1 catalog change(s) were sent — …`.
- After the listing's commit: `[account] the listing was committed, but <cause> — <Google's fix>,
  then run droidless store push --only products,subscriptions` (exit 20). Google's own fix stays,
  so a 403 still names its permission.
- When the data safety form fails, with or without a commit before it, its error adds `; products
  and subscriptions were not sent`. Run `droidless store push` again to send both.

### The JSON

`store push --json` adds two keys to the listing's document ([the listing](listing.md#store-push)):
`catalogSent`, how many catalog requests were sent, and `notes`, the plan's notes (the one-time
products warning above). A catalog change has `part` `products` or `subscriptions` and a `subject`
of `products/<id>`, `subscriptions/<id>`, `subscriptions/<id>/<basePlanId>` or
`subscriptions/<id>/<basePlanId>/<offerId>`.

```json
{
  "action": "update",
  "part": "subscriptions",
  "subject": "subscriptions/pro",
  "fields": [
    { "name": "basePlans[monthly].regionalConfigs[US].price", "from": "4.99 USD", "to": "5.99 USD" }
  ]
}
```

## `store pull`

Pull writes Play's items into the catalog parts it reads, as files of the shape above. It writes
Google's whole resource, without the keys left out above and without fields the pinned API does
not know: those are a warning (`Play's subscription pro has fields droidless does not know (…);
they were not pulled — run droidless live-check`). A file that already says the same, whatever the
order of its lists, keeps its bytes. A rewritten file **loses its comments**.

A file whose item Play no longer holds is removed, after pull's question. An item whose ID cannot
name a file, or whose file would pass 1 MiB, is not pulled, with a warning.

## One item at a time

These commands act on Play at once, without `play/`. Each takes `--app`, `--json` and
`--dry-run` where it changes something. `--dry-run` sends nothing and needs no credential.

```bash
droidless products list
droidless products show premium
droidless products activate premium --option buy
droidless products deactivate premium --option buy
droidless products delete premium
droidless subscriptions list
droidless subscriptions show pro
droidless subscriptions activate pro --base-plan monthly
droidless subscriptions deactivate pro --base-plan monthly
droidless subscriptions delete pro
droidless offers list --subscription pro
droidless offers list --subscription pro --base-plan monthly
droidless offers show trial --subscription pro --base-plan monthly
droidless offers activate trial --subscription pro --base-plan monthly
droidless offers deactivate trial --subscription pro --base-plan monthly
droidless offers delete trial --subscription pro --base-plan monthly
```

- `list` prints one line per item: for products and subscriptions the ID, the first listing's
  title and the state of each purchase option or base plan; for offers the subscription, the base
  plan, the offer and its state.

  ```text
  pro  Pro  monthly: ACTIVE, yearly: DRAFT
  ```

  `offers list` reads every base plan unless `--base-plan` names one.
- `show` prints the same line; `--json` holds Google's whole resource.
- `activate` asks nothing. `deactivate` and `delete` ask first:
  `Deactivate base plan monthly of pro? New subscribers then cannot buy it.`,
  `Deactivate purchase option buy of premium? New buyers then cannot buy it.`,
  `Deactivate offer trial of base plan monthly of pro? New subscribers then cannot get it.`,
  `Delete one-time product premium? It cannot be undone.`,
  `Delete subscription pro? Google allows it only if no base plan was ever published, and it cannot be undone.`,
  `Delete offer trial of base plan monthly of pro? It cannot be undone.`
- The answer is `Activated base plan monthly of pro.`, `Would deactivate …` under `--dry-run`, or
  `Kept …` when you say no.
- **`play/` may disagree.** When the change is done and `play/` holds a file that lists the item in
  another state, the command adds `play/subscriptions/pro.yml still says ACTIVE; the next store push
  sets it back`. Change the file too. When `play/` cannot be found the line is left out.

```json
{
  "packageName": "com.example.app",
  "subject": "base plan monthly of pro",
  "action": "deactivate",
  "changed": true,
  "dryRun": false
}
```

The `list` and `show` documents are `{packageName, products}`, `{packageName, product}`,
`{packageName, subscriptions}`, `{packageName, subscription}`, `{packageName, offers}` and
`{packageName, offer}`, with Google's resources.

An ID is checked before any request: `[usage] Pro is not a subscription ID: lower-case letters,
digits, . and _, at most 40 — pass the ID that droidless subscriptions list prints` (exit 64).

## `pricing convert`

```bash
droidless pricing convert 4.99 USD
droidless pricing convert 4.99 USD --tax-category <code>
```

One `convertRegionPrices` request: what a price before tax is in every region Play sells in, by
Google's exchange rates and taxes of today. `--tax-category` sends a product tax category code.

```text
DE  5.49 EUR  (tax 0.87 EUR)
US  4.99 USD  (tax 0 USD)
other regions  4.99 USD  4.50 EUR
regions version 2022/02
```

One line per region, then the prices of the other regions (in USD and EUR), then the current
regions version: the value to write as `regionsVersion`. `--json` is
`{packageName, conversion}`, `conversion` being Google's answer. A price droidless cannot read is
`[usage] 4,99 EUR is not a price — write it as 4.99 USD` (exit 64).

## What droidless does not manage

Each of these is reachable through [`droidless api`](api.md):

- one-time product offers (discounts and pre-orders);
- moving existing subscribers to a new base plan price (price migration);
- external transactions (`externaltransactions`);
- `orders.reviewrefund`.

The app's own price and its countries are the `pricing` and `availability` parts of
[the listing](listing.md#the-web-parts), which only the Play Console holds.

## Exit codes

| Code | When |
|---|---|
| 0 | Done, nothing to do, dry run, or you declined the question. |
| 10 | `config`: a catalog file is not YAML, not a mapping or over 1 MiB. |
| 20 | `listing`: a catalog file has an error, or a `state` cannot be set. `account`: no credential, or Google refused a request; after the commit the error says the listing was committed. |
| 23 | `input`: a deletion or deactivation would ask under `--no-input` or without a terminal. Pass `--yes`. |
| 64 | `usage`: an ID that is not one, a price droidless cannot read, no app. |
