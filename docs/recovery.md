# App recovery and device tiers

`recovery` drafts, deploys and cancels app recovery actions: a remote in-app update that asks the
users of a bad version to update. `device-tiers` lists and creates device tier configs, which let a
bundle ship assets per class of device.

```bash
droidless recovery list --version-code 12
droidless recovery create --versions 12,13 --dry-run
droidless recovery deploy 7
droidless device-tiers list
droidless device-tiers create --file tiers.yml --dry-run
```

Every command takes `--app` and `--json`.

## `recovery list`

```bash
droidless recovery list --version-code 12
```

The recovery actions that target a version code. Google requires the code. One line each: the
action's ID, its status as Google sends it, and when it was made.

```text
7  RECOVERY_STATUS_DRAFT  2026-12-01T10:00:00Z
```

The statuses are Google's: `RECOVERY_STATUS_DRAFT`, `RECOVERY_STATUS_ACTIVE`,
`RECOVERY_STATUS_CANCELED`, `RECOVERY_STATUS_GENERATION_IN_PROGRESS`,
`RECOVERY_STATUS_GENERATION_FAILED`. `No recovery actions found.` when there are none. `--json` is
`{packageName, recoveryActions}`.

## `recovery create`

```bash
droidless recovery create --versions 12,13
droidless recovery create --range 10-14 --regions US,BR --sdks 30,31
droidless recovery create --versions 12 --all-users --dry-run
```

Drafts a remote in-app update for the versions given. **A draft reaches no user** until `recovery
deploy` sends it.

- **The versions:** `--versions <code,…>` or `--range <start>-<end>`, exactly one of them.
- **`--regions <CC,…>`:** only the users of these regions, as two upper-case letters.
- **`--sdks <n,…>`:** only the devices on these Android API levels, 1 to 100.
- **`--all-users`:** every user of the versions.

droidless sends what you give and lets Google read it. It does not refuse `--all-users` together
with `--regions` or `--sdks`; Google decides what the draft then targets. Since `create` only makes
a draft, read it with `recovery list` before you deploy it.

```text
Created recovery action 7 (RECOVERY_STATUS_DRAFT).
```

`--dry-run` prints the request it would send and sends nothing:

```text
Would create a recovery action:
{
  "remoteInAppUpdate": {
    "isRemoteInAppUpdateRequested": true
  },
  "targeting": {
    "versionList": {
      "versionCodes": [
        "12",
        "13"
      ]
    }
  }
}
```

Its JSON is `{packageName, action: "create", changed: false, dryRun: true, body}`; a real create's
is `{packageName, action: "create", changed: true, dryRun: false, recoveryAction}`, with Google's
answer. Adding targeting to an existing action (`addTargeting`) is not a command;
[`droidless api`](api.md) reaches it.

## `recovery deploy` and `recovery cancel`

```bash
droidless recovery deploy 7
droidless recovery cancel 7
```

Both ask first: `Deploy recovery action 7 to the users it targets? It cannot be undone.` and
`Cancel recovery action 7?`. `--yes` answers; without a terminal, or under `--no-input`, it is exit
23. Say no and it prints `Kept recovery action 7.`

`--dry-run` sends nothing and reads nothing: `Would deploy recovery action 7 (not checked: Play has
no read of one action).`

```json
{
  "packageName": "com.example.app",
  "recoveryActionId": "7",
  "action": "deploy",
  "changed": true,
  "dryRun": false
}
```

A version code is a whole number up to Play's highest; a recovery action ID is up to 20 digits.
Anything else is refused before any request: `[usage] twelve is not a version code — use a whole
number such as 12`, `[usage] 14-10 is not a range of version codes — write it as 10-14`, `[usage]
us is not a region code — use two upper-case letters such as US` (exit 64).

## `device-tiers list` and `show`

```bash
droidless device-tiers list
droidless device-tiers show 7
```

`list` prints the app's configs, newest first, with how many tiers and device groups each has:

```text
7  1 tier, 1 device group
5  2 tiers, 2 device groups
```

`show` prints one as Google sends it. `--json` is `{packageName, deviceTierConfigs}` and
`{packageName, deviceTierConfig}`.

## `device-tiers create`

```bash
droidless device-tiers create --file tiers.yml --dry-run
droidless device-tiers create --file tiers.yml
droidless device-tiers create --file tiers.json --allow-unknown-devices
```

**A device tier config can never be changed or deleted.** Play has no call for either. So `create`
asks first: `Create device tier config for com.example.app? It can never be deleted.` `--yes`
answers; without a terminal, or under `--no-input`, it is exit 23. Say no and it prints `Did not
create a device tier config.` Say yes and it prints `Device tier configs cannot be changed or
deleted afterwards.` on stderr, then sends the config.

The file is Google's [`DeviceTierConfig`](https://developers.google.com/android-publisher/api-ref/rest/v3/applications.deviceTierConfigs),
as JSON when its name ends `.json`, else as YAML (1.2), at most 1 MiB:

```yaml
deviceGroups:
  - name: high
    deviceSelectors:
      - deviceRam:
          minBytes: "8000000000"
deviceTierSet:
  deviceTiers:
    - deviceGroupNames: [high]
      level: 1
```

droidless checks it before anything is sent, and lists each problem:

- a key the pinned API does not list, or a value of the wrong kind, named by its path
  (`deviceGroups[].deviceSelector …`);
- `deviceTierConfigId is set by Google — remove it`;
- `deviceTierSet.deviceTiers[].level is not a whole number`;
- `deviceTierSet.deviceTiers[].level 0 is Play's fallback tier — start at 1`: Google defines tier 0
  itself.

Then: `[usage] tiers.yml is not a device tier config Google takes: 1 problem(s) — fix them` (exit
64). `--allow-unknown-devices` lets the config name devices Play's device catalog does not know.

`--dry-run` prints the warning and the request it would send, and sends nothing; its JSON is
`{packageName, action: "create", changed: false, dryRun: true, body}`. A create prints `Created
device tier config 9.`; its JSON is `{packageName, action: "create", deviceTierConfig, changed: true,
dryRun: false}`.

## Exit codes

| Code | When |
|---|---|
| 0 | Done, dry run, or you declined the question. |
| 10 | `config`: the config file cannot be read, is not UTF-8, or is not valid JSON or YAML. |
| 20 | `account`: no credential, or Google refused. |
| 23 | `input`: `deploy`, `cancel` or `device-tiers create` would ask under `--no-input` or without a terminal. Pass `--yes`. |
| 64 | `usage`: a version code, range, region, API level or ID that is not one; both `--versions` and `--range`, or neither; a config file over 1 MiB, or one Google would not take; no app. |
