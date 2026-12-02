# droidless documentation

droidless is not released yet, so these pages are for people who work on it.

- [The project README](../README.md): what droidless is.
- Using droidless: [install](install.md) (the installers, the checks, a manual install) and
  [uninstall](uninstall.md) (what to remove, and what droidless keeps).
- Releasing droidless: [maintainers](maintainers.md), how the nightly release, the first release
  and a failed night work.
- [Architecture](architecture.md): the crates and the direction of their dependencies.
- [The secret store](secrets.md): where your secrets are kept, the `secrets`, `unlock`, `lock` and
  `session` commands, credential helpers and the vault file.
- [Google credentials](credentials.md): the service account, its commands, `auth status`, and
  CI with workload identity.
- [The Cloud bootstrap](cloud.md): the project, the service account and the Play invitation.
- [The `api` command](api.md): one request to a Google Play API host.
- Changing an app on Play: [edits](edits.md) (every change is one edit and one commit),
  [apps](apps.md), [tracks and testers](tracks.md), [builds](builds.md), [reviews](reviews.md).
- [Releases](release.md): `next-build`, `upload`, `release create`, `promote`, `notes`, `status`,
  `rollout`, `testing share` and `release submit` with its pre-flight.
- [The SDK and the JDK](setup.md): which ones a build uses, `setup`, and `setup --download` with
  Google's licences.
- [Build and sign in Docker](docker.md): `--docker`, droidless's image, the SDK pack and the two
  containers; and [the systems](systems.md) droidless builds on.
- [Build, check and run](build.md): the stages, the project types, `prepare`, `build`, `check`, `run`,
  `inspect` and `clean`.
- Other project types: [overlays](overlays.md) (`--config`, the work copy, `env:` and `prepare.run`),
  [React Native and Expo](react-native.md), [Tauri](tauri.md) and [pure-Rust apps](cargo.md).
- [Signing](signing.md): the upload key, `sign`, and `signing enroll` and `rotate`.
- [Provision](provision.md): what the Google account lacks for a project, and the steps that
  supply it.
- [The listing as files](listing.md): the `play/` directory, and `store validate`, `pull` and
  `push`.
- [Products and subscriptions](monetization.md): the catalog files in `play/`, the single-item
  commands, and `pricing convert`.
- [Orders and purchases](orders.md): `orders`, `purchases` with the token on standard input, and
  `voided list`.
- [Android vitals and errors](vitals.md): `vitals` and `errors`, through the Reporting API.
- [Play's reports](reports.md): the report bucket, `reports list` and `reports download`.
- [App recovery and device tiers](recovery.md): `recovery` and `device-tiers`.
- [Notifications and the Console checklists](notifications.md): `notifications setup`, and
  `promo-codes`, `integrity` and `inbox`.
- [Users and grants](users.md): who has access to the developer account, and to which apps.
- [The generated Play APIs](generated-api.md): the two pins, `just gen-api`, the drift issues and
  `live-check`, for maintainers.
- [Security](security.md): who droidless defends against, and what each store and the unlock agent
  protect.
- [The user config](config.md): every key of `config.yml`, and the environment variables.
- [The design](superpowers/specs/2026-11-30-droidless-design.md): what droidless does and why.
- [Milestone 8's acceptance run](acceptance-m8.md): what the owner checks for the project types and
  overlays, and the results.
- [Milestone 9's acceptance run](acceptance-m9.md): what the owner checks for monetization and
  operations, and the results.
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
  [M7a, build and sign](superpowers/plans/2026-12-01-m7a-build-sign.md),
  [M7b, Docker](superpowers/plans/2026-12-01-m7b-docker.md),
  [M8, project types](superpowers/plans/2026-12-02-m8-project-types.md),
  [M9, monetization and operations](superpowers/plans/2026-12-02-m9-monetization.md) and
  [M10, distribution](superpowers/plans/2026-12-02-m10-distribution.md).
