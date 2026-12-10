# droidless documentation

- [The project README](../README.md): what droidless is.

## Using droidless

- [Get started](get-started.md): install, a service account, and a first command.
- [Install](install.md) (the installers, the checks, a manual install) and
  [uninstall](uninstall.md) (what to remove, and what droidless keeps).
- [The developer account and the service account](account.md): how the account, the Cloud
  project, the service account, its invitation and the users fit.
- [The listing as files](listing.md): the `play/` directory, and `store validate`, `pull` and
  `push`.
- [Build, check and run](build.md): the stages, the project types, `prepare`, `build`, `check`, `run`,
  `inspect` and `clean`.
- [Releases](release.md): `next-build`, `upload`, `release create`, `promote`, `notes`, `status`,
  `rollout`, `testing share` and `release submit` with its pre-flight.
- [Automate](automate.md): `--json`, `--no-input`, `--yes`, the exit codes, `session` and scripts.
- [CI](ci.md): a pinned and verified install, workload identity, and building apart from signing.
- [The Play Console steps](console.md): what `[web]` means and its risk, `auth login`, the
  commands that go through the Console, and what stays by hand.
- [Security](security.md): who droidless defends against, what each store and the unlock agent
  protect, the Play Console session, and how to verify a release.
- [The systems](systems.md): the release archives, and the systems droidless builds on.
- [Troubleshooting](troubleshooting.md): by symptom, from `command not found` to exit code 26.
- The command pages:
  - [The secret store](secrets.md): where your secrets are kept, the `secrets`, `unlock`, `lock`
    and `session` commands, credential helpers and the vault file.
  - [Google credentials](credentials.md): the service account, its commands, `auth status`, and
    CI with workload identity.
  - [The Cloud bootstrap](cloud.md): the project, the service account and the Play invitation.
  - [Users and grants](users.md): who has access to the developer account, and to which apps.
  - [The `api` command](api.md): one request to a Google Play API host.
  - Changing an app on Play: [edits](edits.md) (every change is one edit and one commit),
    [apps](apps.md), [tracks, testers and email lists](tracks.md), [builds](builds.md), [reviews](reviews.md).
  - [The SDK and the JDK](setup.md): which ones a build uses, `setup`, and `setup --download` with
    Google's licences.
  - [Build and sign in Docker](docker.md): `--docker`, droidless's image, the SDK pack and the two
    containers.
  - Other project types: [overlays](overlays.md) (`--config`, the work copy, `env:` and
    `prepare.run`), [React Native and Expo](react-native.md), [Tauri](tauri.md) and
    [pure-Rust apps](cargo.md).
  - [Signing](signing.md): the upload key, `sign`, and `signing enroll` and `rotate`.
  - [Provision](provision.md): what the Google account lacks for a project, and the steps that
    supply it.
  - [Products and subscriptions](monetization.md): the catalog files in `play/`, the single-item
    commands, and `pricing convert`.
  - [Orders and purchases](orders.md): `orders`, `purchases` with the token on standard input, and
    `voided list`.
  - [Android vitals and errors](vitals.md): `vitals` and `errors`, through the Reporting API.
  - [Play's reports](reports.md): the report bucket, `reports list` and `reports download`.
  - [App recovery and device tiers](recovery.md): `recovery` and `device-tiers`.
  - [Notifications and the Console checklists](notifications.md): `notifications setup`, and
    `promo-codes`, `integrity` and `inbox`.
  - [The user config](config.md): every key of `config.yml`, and the environment variables.

## Working on droidless

- [Architecture](architecture.md): the crates and the direction of their dependencies.
- [The generated Play APIs](generated-api.md): the two pins, `just gen-api`, the drift issues and
  `live-check`.
- [Releasing droidless](maintainers.md): how the nightly release, the first release and a failed
  night work.
- [The design](superpowers/specs/2026-11-30-droidless-design.md): what droidless does and why.
- The acceptance runs: what the owner checks for a milestone, and the results.
  [Milestone 6](acceptance-m6.md) (the Play Console steps),
  [milestone 8](acceptance-m8.md) (project types and overlays),
  [milestone 9](acceptance-m9.md) (monetization and operations) and
  [milestone 10](acceptance-m10.md) (distribution).
- [The Console session research](research/console-session.md): what Google's terms say about the
  web session, and what the Console's calls and forms look like.
- [The program](superpowers/program.md): the goal, how the build runs milestone by milestone, where
  it stands, and how an agent resumes it.
- The plans: [the roadmap](superpowers/plans/2026-11-30-roadmap.md), then one per milestone:
  [M0, the Console spike](superpowers/plans/2026-11-30-m0-console-spike.md),
  [M1, the foundation](superpowers/plans/2026-11-30-m1-foundation.md),
  [M2a, secrets](superpowers/plans/2026-11-30-m2a-secrets.md),
  [M2b, credentials](superpowers/plans/2026-11-30-m2b-credentials.md),
  [M3, the Play API client](superpowers/plans/2026-12-01-m3-play-api.md),
  [M4, listing as files](superpowers/plans/2026-12-01-m4-listing.md),
  [M5, release](superpowers/plans/2026-12-01-m5-release.md),
  [M6, the Play Console steps](superpowers/plans/2026-12-03-m6-console.md),
  [M7a, build and sign](superpowers/plans/2026-12-01-m7a-build-sign.md),
  [M7b, Docker](superpowers/plans/2026-12-01-m7b-docker.md),
  [M8, project types](superpowers/plans/2026-12-02-m8-project-types.md),
  [M9, monetization and operations](superpowers/plans/2026-12-02-m9-monetization.md) and
  [M10, distribution](superpowers/plans/2026-12-02-m10-distribution.md).
