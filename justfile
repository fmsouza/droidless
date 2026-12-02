# droidless developer tasks. `just check` is the gate CI runs.

set shell := ["bash", "-euo", "pipefail", "-c"]

default: check

# Install git hooks.
setup:
    lefthook install

fmt:
    cargo fmt --all

# Everything CI checks, in the order a failure is cheapest to find.
check: fmt-check lint test test-scripts lanekeep typos deny machete docs gen-api-check package-check

fmt-check:
    cargo fmt --all -- --check

lint:
    cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked

test:
    cargo nextest run --workspace --all-features --locked

# The release scripts' tests: every scripts/tests/*.test.sh, the Python tests, and shellcheck when
# it is installed (CI always runs it). Where /bin/bash is macOS's bash 3.2, each test also runs under it,
# as CI's macOS leg does.
test-scripts:
    for t in scripts/tests/*.test.sh; do bash "$t"; done
    if [ -x /bin/bash ] && /bin/bash -c '[ "${BASH_VERSINFO[0]}" -lt 4 ]'; then for t in scripts/tests/*.test.sh; do /bin/bash "$t"; done; fi
    if compgen -G 'scripts/tests/test_*.py' > /dev/null; then python3 -I -m unittest discover -s scripts/tests -p 'test_*.py'; fi
    if command -v shellcheck > /dev/null; then shellcheck scripts/*.sh scripts/tests/*.sh; fi

# The contract suite against this machine's real secret store. It writes and removes test entries.
test-system-store:
    DROIDLESS_TEST_SYSTEM_STORE=1 cargo nextest run -p droidless-secrets --locked --all-features --run-ignored only -E 'test(/system_store/)'

lanekeep:
    lanekeep check --format agent
    ./lanekeep/selftest.sh

typos:
    typos

deny:
    cargo deny check

# droidless-core packages with droidless-sys, its only workspace dependency (M10 D17): every file
# it compiles in, versions.env among them, is inside the two crates (M10 D14).
package-check:
    cargo package -p droidless-sys -p droidless-core --locked --allow-dirty

# Dependencies a crate declares but never uses.
machete:
    cargo machete crates

# Every relative link resolves, and docs/README.md reaches every page, at any depth under docs/.
docs:
    python3 -I scripts/check-doc-links.py --index docs/README.md README.md AGENTS.md CONTRIBUTING.md SECURITY.md $(find docs -name '*.md' | sort)

# Regenerate crates/droidless-play/src/generated from the pinned discovery documents: the Play
# Developer API at its top, the Reporting API in its reporting/ directory.
gen-api:
    cargo run -q -p droidless-play-gen --locked -- generate api/androidpublisher-v3.json crates/droidless-play/src/generated
    cargo run -q -p droidless-play-gen --locked -- generate api/playdeveloperreporting-v1beta1.json crates/droidless-play/src/generated/reporting
    rustfmt --edition 2024 --config-path rustfmt.toml crates/droidless-play/src/generated/*.rs crates/droidless-play/src/generated/reporting/*.rs

# The generated code is what the pin gives: regenerate into a temporary directory and compare.
gen-api-check:
    ./scripts/gen-api-check.sh

# Pin Google's current androidpublisher v3 and playdeveloperreporting v1beta1 discovery documents
# (public, no credential), then regenerate.
pin-api:
    curl -fsS --proto '=https' --create-dirs -o target/androidpublisher-live.json 'https://androidpublisher.googleapis.com/$discovery/rest?version=v3'
    cargo run -q -p droidless-play-gen --locked -- canonical target/androidpublisher-live.json api/androidpublisher-v3.json
    curl -fsS --proto '=https' --create-dirs -o target/playdeveloperreporting-live.json 'https://playdeveloperreporting.googleapis.com/$discovery/rest?version=v1beta1'
    cargo run -q -p droidless-play-gen --locked -- canonical target/playdeveloperreporting-live.json api/playdeveloperreporting-v1beta1.json
    just gen-api

# The version the next release will get, from conventional commits since the last tag.
next-version:
    git cliff --bumped-version

changelog:
    git cliff --unreleased
