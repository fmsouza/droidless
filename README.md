# droidless

droidless is one command-line tool for the whole life of an Android app on Google Play: it sets up
the account and the app, keeps the Play listing as files in your repository, builds and signs,
manages testing tracks, releases to production, and does all of that in scripts and in CI.

## Install

The first release waits on the maintainer, so the commands below find nothing yet. Until it is out,
[build droidless from source](docs/install.md#build-from-source). Once it is out:

```bash
curl -fsSL https://github.com/fmsouza/droidless/releases/latest/download/install.sh | sh   # Linux, macOS
irm https://github.com/fmsouza/droidless/releases/latest/download/install.ps1 | iex       # Windows
droidless --help
```

[Install](docs/install.md) has the options and how to check a download. Then
[get started](docs/get-started.md): from nothing to a first command against your Play developer
account. Read the [documentation](docs/README.md), and [CONTRIBUTING.md](CONTRIBUTING.md) to work
on droidless.

droidless keeps your secrets in your system's secret store or in an encrypted file, never in plain
files: see [the secret store](docs/secrets.md).

## Google software

droidless contains and distributes no Android SDK and no other Google software. You obtain the
Android SDK from Google yourself, accept its licence yourself, and point droidless at it.

droidless is not made or supported by Google.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option.
