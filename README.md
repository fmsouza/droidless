# droidless

droidless is one command-line tool for the whole life of an Android app on Google Play: it sets up
the account and the app, keeps the Play listing as files in your repository, builds and signs,
manages testing tracks, releases to production, and does all of that in scripts and in CI.

droidless is not released yet. To work on it, read [CONTRIBUTING.md](CONTRIBUTING.md) and the
[documentation](docs/README.md).

droidless keeps your secrets in your system's secret store or in an encrypted file, never in plain
files: see [the secret store](docs/secrets.md).

## Google software

droidless contains and distributes no Android SDK and no other Google software. You obtain the
Android SDK from Google yourself, accept its licence yourself, and point droidless at it.

droidless is not made or supported by Google.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option.
