# Android vitals and errors

`vitals` and `errors` read what Google measures of an app on users' devices: crash and ANR rates,
wakeups, slow starts, memory kills, and the error reports Google groups into issues. They only
read, through the [Play Developer Reporting API](https://developers.google.com/play/developer/reporting).

```bash
droidless vitals freshness crash
droidless vitals query crash
droidless vitals query anr --from 2026-11-01 --to 2026-12-01 --by versionCode
droidless vitals anomalies
droidless errors issues --days 7
droidless errors reports --issue <id>
```

Every command takes `--app` and `--json`.

## What the service account needs

- **"View app information"** for the app, in Play Console › Users and permissions.
- **The Play Developer Reporting API enabled** in the service account's Google Cloud project.
  [`cloud bootstrap`](cloud.md) enables it.

A 403 adds both to its fix: `… — <Google's fix>; the service account needs View app information in
Play Console, and the Play Developer Reporting API enabled in its Cloud project` (exit 20).

Google allows 10 requests a second by default. droidless sends one request at a time, and retries a
`429` as it does every request.

## The metric sets

| Set | Google's set | Default metrics |
|---|---|---|
| `crash` | `crashRateMetricSet` | `crashRate`, `userPerceivedCrashRate`, `distinctUsers` |
| `anr` | `anrRateMetricSet` | `anrRate`, `userPerceivedAnrRate`, `distinctUsers` |
| `excessive-wakeups` | `excessiveWakeupRateMetricSet` | `excessiveWakeupRate`, `distinctUsers` |
| `stuck-wakelocks` | `stuckBackgroundWakelockRateMetricSet` | `stuckBgWakelockRate`, `distinctUsers` |
| `slow-start` | `slowStartRateMetricSet` | `slowStartRate`, `distinctUsers` |
| `slow-rendering` | `slowRenderingRateMetricSet` | `slowRenderingRate20Fps`, `slowRenderingRate30Fps`, `distinctUsers` |
| `lmk` | `lmkRateMetricSet` | `userPerceivedLmkRate`, `distinctUsers` |
| `errors` | `errorCountMetricSet` | `errorReportCount`, `distinctUsers` |

The memory metric sets of the API are not among them; [`droidless api`](api.md) reaches them.

## `vitals freshness <set>`

How recent the set's data is: Google's `freshnessInfo`, one line per period.

```text
DAILY  2026-11-30
HOURLY  2026-11-30T22:00
```

`Google reports no data for this set yet.` when there is none. `--json` is
`{packageName, freshness}`, Google's whole answer.

## `vitals query <set>`

Reads the set's freshness first, then queries it.

- **One row per day**, in `America/Los_Angeles`, the one time zone Google supports for daily data;
  with `--hourly`, one row per hour, in UTC.
- **`--to <YYYY-MM-DD>`** is where the period ends, and **that day is not included**: Google's
  interval ends before it. By default it is the end of the freshest data Google has.
- **`--from <YYYY-MM-DD>`** is the first day. By default, 28 days before the end. A `--from` that
  is not before `--to` is `[usage] --from is not before --to — pass a --to after --from` (exit 64).
  Without `--to`, a `--from` that leaves no data before the end of Google's is `[usage] --from is
  not before the end of Google's data, 2026-11-30 — pass an earlier --from` (exit 64).
- **`--by <dimension>`**, repeated, slices the rows: Google's dimension names (`versionCode`,
  `apiLevel`, `countryCode`, `deviceModel`, …), passed as they are.
- **`--metric <name>`**, repeated, reads those metrics instead of the set's defaults.
- Pages of 10 000 rows, Google's largest, are followed to the end. A page token that comes back,
  or more pages than droidless follows, is an `[account]` error.

Each line is the day (or the hour), the dimensions' values, then the metrics' values, as Google
sends them:

```text
2026-11-29  US  0.012  1200
```

`No rows found.` when the query has none. With no daily data yet and no `--to`, it is `[account]
Google has no DAILY data for crash yet — pass --from and --to` (exit 20).

```json
{
  "packageName": "com.example.app",
  "metricSet": "crash",
  "period": "DAILY",
  "from": "2026-11-02",
  "to": "2026-11-30",
  "rows": []
}
```

`rows` holds Google's rows as Google sent them. `to` is the end Google was asked for, the day not
included.

## `vitals anomalies`

The anomalies Google found in the app's metrics, one line each: the anomaly, its metric set, the
metric and its value.

```text
a1  crashRateMetricSet  crashRate  0.09
```

`No anomalies found.` when there are none. `--json` is `{packageName, anomalies}`.

## `errors issues` and `errors reports`

```bash
droidless errors issues
droidless errors issues --days 7
droidless errors reports
droidless errors reports --issue <id> --days 90
```

- **`errors issues`** lists the groups of related error reports, each with how many reports and
  users it has:

  ```text
  abc  CRASH  42 reports  7 users  java.lang.NullPointerException
  ```

- **`errors reports`** lists the reports themselves, `--issue <id>` those of one issue:

  ```text
  r1  CRASH  2026-11-30T05:00:00Z  abc
  ```

- **`--days <n>`**, 1 to 365, reads the last `n` days (28 by default), ending today in Los Angeles.
  droidless works out today there with the United States' daylight saving rules, which are the ones
  `America/Los_Angeles` follows. Another number is `[usage] --days is 400 — pass a number from 1 to
  365` (exit 64).
- An issue ID is letters, digits, `_` and `-`, at most 200. Anything else is refused before any
  request: `[usage] x y is not an error issue ID — pass the ID droidless errors issues prints` (exit
  64).

`No error issues found.` and `No error reports found.` when there are none. `--json` is
`{packageName, issues}` and `{packageName, reports}`, with Google's entries.

## Exit codes

| Code | When |
|---|---|
| 0 | Done, also when Google has nothing to list. |
| 20 | `account`: no credential, Google refused (a 403 names the permission and the API), no data to end a query on, or paging that does not stop. |
| 64 | `usage`: a date that is not one, `--from` not before `--to` or the end of Google's data, a `--days` outside 1 to 365, an issue ID that is not one, a set that is not one, no app. |
