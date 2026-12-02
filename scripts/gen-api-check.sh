#!/usr/bin/env bash
# Regenerates the Play API surface from the pins into a temporary directory and compares it with
# the committed one: nothing under crates/droidless-play/src/generated is edited by hand. The
# Reporting API goes into its reporting/ directory, as just gen-api writes it.
set -euo pipefail
cd "$(dirname "$0")/.."

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

cargo run -q -p droidless-play-gen --locked -- generate api/androidpublisher-v3.json "$tmp"
cargo run -q -p droidless-play-gen --locked -- generate api/playdeveloperreporting-v1beta1.json "$tmp/reporting"
rustfmt --edition 2024 --config-path rustfmt.toml "$tmp"/*.rs "$tmp"/reporting/*.rs
if ! diff -r -u "$tmp" crates/droidless-play/src/generated; then
  echo "the generated code differs from what api/androidpublisher-v3.json and api/playdeveloperreporting-v1beta1.json give: run just gen-api, and never edit it by hand" >&2
  exit 1
fi
