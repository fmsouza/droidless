# droidless's build image (D2): Eclipse Temurin's JDK and nothing else. droidless builds it on the
# user's machine with `docker build -`, this file on stdin and no build context, and never
# publishes it. A test fails when this file names anything of Google's SDK.
ARG BASE
FROM ${BASE}
ARG RECIPE
LABEL org.opencontainers.image.title="droidless build"
LABEL io.github.fmsouza.droidless.recipe=${RECIPE}
# The Gradle cache's mount point, writable by any user, so a new named volume is too.
RUN mkdir -m 1777 /gradle
ENV GRADLE_USER_HOME=/gradle
WORKDIR /work
