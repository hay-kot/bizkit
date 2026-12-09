# syntax=docker/dockerfile:1
# The bizkit image: one static binary on scratch.
# Build from the repo root:
#   docker build -f deploy/Dockerfile -t bizkit .
#
# Releases skip the Rust stage: goreleaser builds the static binaries and builds
# the image with --build-arg BIN_SOURCE=prebuilt, so each platform's binary is
# copied in and the image holds the same binary as the archive.

ARG RUST_VERSION=1.100
ARG BUN_VERSION=1.4.4
ARG BIN_SOURCE=build

FROM oven/bun:${BUN_VERSION}-slim AS web
WORKDIR /src/web
COPY web/package.json web/bun.lock ./
RUN bun install --frozen-lockfile
COPY web ./
RUN bun run build

FROM rust:${RUST_VERSION}-alpine AS build
ARG CARGO_BUILD_JOBS=6
# Empty values mean a local build: bizkit then reports the crate version.
ARG BUILD_VERSION=
ARG BUILD_COMMIT=
ARG BUILD_DATE=
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS} CARGO_INCREMENTAL=0 SQLX_OFFLINE=true \
    BUILD_VERSION=${BUILD_VERSION} BUILD_COMMIT=${BUILD_COMMIT} BUILD_DATE=${BUILD_DATE}
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
# bizkit-web embeds web/dist at compile time, so it must be here before cargo runs.
COPY --from=web /src/web/dist web/dist
# On Alpine the host target is musl, which links statically, so the binary
# runs on scratch. That covers the C in bundled SQLite and QuickJS too.
RUN --mount=type=cache,id=bizkit-cargo,target=/usr/local/cargo/registry \
    --mount=type=cache,id=bizkit-target,target=/src/target \
    cargo build --release --locked -p bizkit \
 && cp target/release/bizkit /bizkit

# goreleaser puts each platform's binary at <os>/<arch>/bizkit in the context.
FROM scratch AS prebuilt
ARG TARGETPLATFORM
COPY ${TARGETPLATFORM}/bizkit /bizkit

# Only the stage that BIN_SOURCE names gets built.
FROM ${BIN_SOURCE} AS binary

# scratch has no shell, so its folders, user and starting config are made here.
# Its output is plain files, so it runs on the build machine: building the
# arm64 image on an amd64 runner then needs no emulation.
FROM --platform=$BUILDPLATFORM alpine:3 AS rootfs
COPY LICENSE /LICENSE
RUN mkdir -p /rootfs/etc /rootfs/tmp /rootfs/data /rootfs/usr/share/doc/bizkit \
 && chmod 1777 /rootfs/tmp \
 && echo 'bizkit:x:65532:65532::/data:/sbin/nologin' > /rootfs/etc/passwd \
 && echo 'bizkit:x:65532:' > /rootfs/etc/group \
 && printf 'listen: 0.0.0.0:8080\ndata_dir: /data\n' > /rootfs/data/bizkit.yaml \
 && chown -R 65532:65532 /rootfs/data \
 && cp /LICENSE /rootfs/usr/share/doc/bizkit/

FROM scratch
ARG BUILD_VERSION
ARG BUILD_COMMIT
ARG BUILD_DATE
LABEL org.opencontainers.image.title="bizkit" \
      org.opencontainers.image.description="A small self-hosted hub for forms and webhook feeds" \
      org.opencontainers.image.source="https://github.com/hay-kot/bizkit" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.version="${BUILD_VERSION:-dev}" \
      org.opencontainers.image.revision="${BUILD_COMMIT:-unknown}" \
      org.opencontainers.image.created="${BUILD_DATE:-unknown}"
COPY --from=rootfs /rootfs/ /
COPY --from=binary /bizkit /usr/bin/bizkit
USER 65532:65532
ENV CONFIG_FILE=/data/bizkit.yaml
# A new named volume starts as a copy of /data and gets the bizkit.yaml above.
# A bind mount starts empty: put a bizkit.yaml with "listen: 0.0.0.0:8080" and
# "data_dir: /data" in it first, or the server listens on loopback only.
VOLUME /data
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=10s --start-period=5s --retries=3 CMD ["/usr/bin/bizkit", "healthcheck"]
ENTRYPOINT ["/usr/bin/bizkit"]
CMD ["serve"]
