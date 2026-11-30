# droidless developer tasks. `just check` is the gate CI runs.

set shell := ["bash", "-euo", "pipefail", "-c"]

default: check

# Install git hooks.
setup:
    lefthook install

fmt:
    cargo fmt --all

# Everything CI checks, in the order a failure is cheapest to find.
check: fmt-check lint test lanekeep typos deny machete docs

fmt-check:
    cargo fmt --all -- --check

lint:
    cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked

test:
    cargo nextest run --workspace --all-features --locked

lanekeep:
    lanekeep check --format agent
    ./lanekeep/selftest.sh

typos:
    typos

deny:
    cargo deny check

# Dependencies a crate declares but never uses.
machete:
    cargo machete

# Every relative link resolves, and docs/README.md reaches every page, at any depth under docs/.
docs:
    shopt -s globstar && python3 -I scripts/check-doc-links.py --index docs/README.md README.md AGENTS.md CONTRIBUTING.md SECURITY.md docs/**/*.md

# The version the next release will get, from conventional commits since the last tag.
next-version:
    git cliff --bumped-version

changelog:
    git cliff --unreleased
