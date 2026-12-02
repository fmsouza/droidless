# droidless's node kit (M8 D14): Node.js and corepack, on the image below it (droidless's build
# image). droidless builds it on the user's machine with `docker build -`, this file on stdin and
# no build context, and never publishes it. A test fails when this file names anything of Google's
# SDK.
ARG BASE
FROM ${BASE}
ARG RECIPE
ARG NODE_VERSION
ARG NODE_SHA256_LINUX_X64
LABEL org.opencontainers.image.title="droidless node kit"
LABEL io.github.fmsouza.droidless.recipe=${RECIPE}
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl xz-utils \
    && rm -rf /var/lib/apt/lists/*
# The pinned tarball, checked against its pinned SHA-256 before it is unpacked.
RUN set -eu; \
    file="node-v${NODE_VERSION}-linux-x64.tar.xz"; \
    curl -fsSL -o "/tmp/${file}" "https://nodejs.org/dist/v${NODE_VERSION}/${file}"; \
    echo "${NODE_SHA256_LINUX_X64}  /tmp/${file}" | sha256sum -c -; \
    tar -xJf "/tmp/${file}" -C /usr/local --strip-components=1 --no-same-owner; \
    rm "/tmp/${file}"; \
    corepack enable; \
    node --version
# npm's cache and corepack's package managers: the mount point of a named volume, writable by any
# user, so a new volume is too. corepack never waits on a terminal.
ENV npm_config_cache=/npm COREPACK_HOME=/npm/corepack COREPACK_ENABLE_DOWNLOAD_PROMPT=0
RUN mkdir -m 1777 /npm
