# syntax=docker/dockerfile:1
# The bizkit image: one static binary on scratch.
# Build from the repo root:
#   docker build -f deploy/Dockerfile -t bizkit .

ARG RUST_VERSION=1.100
ARG BUN_VERSION=1.4.4

# Debian, not Alpine: @solidjs/compiler ships no musl binary. This stage only makes static files.
FROM oven/bun:${BUN_VERSION}-slim AS web
WORKDIR /src/web
COPY web/package.json web/bun.lock ./
RUN bun install --frozen-lockfile
COPY web ./
RUN bun run build

FROM rust:${RUST_VERSION}-alpine AS server
ARG CARGO_BUILD_JOBS=6
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS} CARGO_INCREMENTAL=0 SQLX_OFFLINE=true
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
# scratch has no shell, so its folders, user and starting config are made here.
RUN mkdir -p /rootfs/etc /rootfs/tmp /rootfs/data /rootfs/usr/share/doc/bizkit \
 && chmod 1777 /rootfs/tmp \
 && echo 'bizkit:x:65532:65532::/data:/sbin/nologin' > /rootfs/etc/passwd \
 && echo 'bizkit:x:65532:' > /rootfs/etc/group \
 && printf 'listen: 0.0.0.0:8080\ndata_dir: /data\n' > /rootfs/data/bizkit.yaml \
 && chown -R 65532:65532 /rootfs/data \
 && cp LICENSE /rootfs/usr/share/doc/bizkit/

FROM scratch
ARG VERSION=dev
LABEL org.opencontainers.image.title="bizkit" \
      org.opencontainers.image.description="A small self-hosted hub for forms and webhook feeds" \
      org.opencontainers.image.source="https://github.com/hay-kot/bizkit" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.version="${VERSION}"
COPY --from=server /rootfs/ /
COPY --from=server /bizkit /usr/bin/bizkit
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
