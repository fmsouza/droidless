# Play's reports

Play writes monthly reports for the whole developer account (installs, crashes, ratings, reviews,
store performance, subscriptions, sales, earnings, invoices) into a Google Cloud Storage bucket
of its own. `reports` lists them and downloads one, as Play wrote it.

```bash
droidless reports list --bucket pubsite_prod_rev_01234567890987654321
droidless reports list --kind installs --app com.example.app
droidless reports download stats/installs/installs_com.example.app_202611_overview.csv
```

## Finding the bucket

No API names the bucket. In Play Console, open **Download reports** (Statistics, or Financial),
and choose **Copy Cloud Storage URI**. It looks like `gs://pubsite_prod_rev_01234567890987654321/`
(the page may also show one like `gs://pubsite_prod_0123456789/`).

Give it to droidless with `--bucket`, or once in [`config.yml`](config.md#keys):

```yaml
reports:
  bucket: gs://pubsite_prod_rev_01234567890987654321
```

`--bucket` wins over `reports.bucket`. droidless drops a `gs://` and a trailing `/`; what is left
must be `pubsite_prod_` and then lower-case letters, digits and `_`.

| Bucket | Answer (exit 64) |
|---|---|
| none given | `[usage] droidless does not know your report bucket — pass --bucket, or set reports.bucket in config.yml` |
| not a Play report bucket | `[usage] my-bucket is not a Play report bucket — copy the Cloud Storage URI from Play Console › Download reports` |

## What the service account needs

droidless reads the bucket with the service account, with read-only access to Cloud Storage
(`devstorage.read_only`). Play gives an account the bucket through Play Console › Users and
permissions:

- the statistics reports (installs, crashes, ratings, store performance, reviews) need **"View app
  information"** set to Global;
- the financial reports (subscriptions, sales, earnings, invoices) need **"View financial data"**
  set to Global.

A 403 says both in its fix (exit 20).

## `reports list`

```bash
droidless reports list
droidless reports list --kind earnings
droidless reports list --kind installs --app com.example.app
```

Lists the reports in the bucket, one line each: the name, its size in bytes and when it was last
written.

```text
stats/installs/installs_com.example.app_202611_overview.csv  2048  2026-12-01T10:00:00.000Z
```

`--kind` lists one folder of the bucket:

| `--kind` | Folder | Per app |
|---|---|---|
| `installs` | `stats/installs/` | yes |
| `crashes` | `stats/crashes/` | yes |
| `ratings` | `stats/ratings/` | yes |
| `store-performance` | `stats/store_performance/` | yes |
| `reviews` | `reviews/` | yes |
| `subscriptions` | `financial-stats/subscriptions/` | yes |
| `sales` | `sales/` | no: the whole account |
| `earnings` | `earnings/` | no: the whole account |
| `invoices` | `invoice_billing_reports/` | no: the whole account |

With a per-app kind and an app known (`--app`, `droidless.yml` or `play/app.yml`), only that app's
reports are listed. Play names a per-app report `<kind>_<package>_<YYYYMM>_…`, so droidless keeps a
name when both hold:

- `_<package>_` is followed by six digits, the month. A package may hold `_` itself, so
  `installs_com.a_b_202611_…` is the report of `com.a_b`, not of `com.a`;
- no `.` comes before `_<package>_` in the file's name.

A subscriptions report is named `subscriptions_<package>_<product>_<YYYYMM>_…`, with a product ID
between the package and the month, so for it the one rule is that the name starts with
`subscriptions_<package>_`. **A product ID has no mark that ends it**, so the list for `com.a` can
still hold a report of `com.a_b` (`subscriptions_com.a_b_<product>_…`). Read the names when one of
your packages is another one with `_` and more added.

Without `--kind`, or with an account-wide kind, every report is listed. `No reports found.` when
there are none.

```json
{
  "bucket": "pubsite_prod_rev_01234567890987654321",
  "prefix": "stats/installs/",
  "objects": [
    {
      "name": "stats/installs/installs_com.example.app_202611_overview.csv",
      "size": "2048",
      "updated": "2026-12-01T10:00:00.000Z"
    }
  ]
}
```

`prefix` is the folder listed, empty without `--kind`.

## `reports download`

```bash
droidless reports download stats/installs/installs_com.example.app_202611_overview.csv
droidless reports download sales/salesreport_202611.zip --out november.zip
droidless reports download sales/salesreport_202611.zip --bucket pubsite_prod_rev_01234567890987654321
```

Downloads one report, by the name `reports list` printed, **as Play wrote it**: droidless does not
convert it. It takes `--bucket` as `reports list` does, else `reports.bucket` of the config.

- **The statistics reports are CSV files in UTF-16**, not UTF-8. A spreadsheet opens them; for
  other tools convert them first, for example with `iconv -f UTF-16 -t UTF-8`.
- The sales and earnings reports are ZIP archives.

Without `--out` the file is the name's last part, in the current directory. **The file must not
exist:** `[config] november.zip exists — choose another --out, or move it away` (exit 10). A name
with an empty, `.` or `..` part, or a backslash, is refused before any request (exit 64), and so is
a last part that is not a plain file name on every system (a `:`, a control character): pass
`--out`.

```text
Downloading to installs_com.example.app_202611_overview.csv…
Downloaded 2048 bytes to installs_com.example.app_202611_overview.csv.
```

```json
{
  "bucket": "pubsite_prod_rev_01234567890987654321",
  "object": "stats/installs/installs_com.example.app_202611_overview.csv",
  "path": "installs_com.example.app_202611_overview.csv",
  "bytes": 2048
}
```

## Exit codes

| Code | When |
|---|---|
| 0 | Done, also when the bucket has nothing to list. |
| 10 | `config`: the file to write exists, or cannot be written. |
| 20 | `account`: no credential, or Google refused (a 403 names the permissions). |
| 64 | `usage`: no bucket, a bucket that is not Play's, a report name that is not one, a last part that needs `--out`, an `--app` that is not a package name. |
