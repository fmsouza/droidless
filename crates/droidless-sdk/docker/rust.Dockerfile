# droidless's rust kit (M8 D14): Rust, its targets and cargo-ndk, on the image below it
# (droidless's build image, or its node kit). droidless builds it on the user's machine with
# `docker build -`, this file on stdin and no build context, and never publishes it. A test fails
# when this file names anything of Google's SDK; cargo-ndk drives the SDK pack's tools and holds
# none of them.
ARG BASE
FROM ${BASE}
ARG RECIPE
ARG RUSTUP_VERSION
ARG RUSTUP_INIT_SHA256_LINUX_X64
ARG IMAGE_RUST
ARG RUST_TARGETS
ARG CARGO_TOOL_VERSION
LABEL org.opencontainers.image.title="droidless rust kit"
LABEL io.github.fmsouza.droidless.recipe=${RECIPE}
# As the official rust image.
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
# A C compiler and libc's headers: build scripts are linked for this system.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl gcc libc6-dev \
    && rm -rf /var/lib/apt/lists/*
# The pinned rustup-init, checked against its pinned SHA-256 before it runs; then cargo-ndk.
RUN set -eu; \
    curl -fsSL -o /tmp/rustup-init \
        "https://static.rust-lang.org/rustup/archive/${RUSTUP_VERSION}/x86_64-unknown-linux-gnu/rustup-init"; \
    echo "${RUSTUP_INIT_SHA256_LINUX_X64}  /tmp/rustup-init" | sha256sum -c -; \
    chmod +x /tmp/rustup-init; \
    /tmp/rustup-init -y --no-modify-path --profile minimal --default-toolchain ${IMAGE_RUST} --target ${RUST_TARGETS}; \
    rm /tmp/rustup-init; \
    cargo install cargo-ndk --version ${CARGO_TOOL_VERSION} --locked; \
    rm -rf /usr/local/cargo/registry /usr/local/cargo/git; \
    mkdir -m 1777 /usr/local/cargo/registry /usr/local/cargo/git; \
    chmod -R a+rwX /usr/local/rustup; \
    chmod 1777 /usr/local/cargo; \
    rustc --version
