# syntax=docker/dockerfile:1
#
# The colleagues' server's image (ADR 0033, section 8). Build it from the repository root, which
# holds the Cargo workspace:
#
#   docker build -f apps/server/Dockerfile -t ballaconme-server .
#
# GitHub Actions builds and pushes it on `server-v*` tags (.github/workflows/server-image.yml), so
# the virtual machine never compiles Rust. The image holds no secret and no content.

# The toolchain of rust-toolchain.toml, on the Debian release whose glibc the runtime image has.
ARG RUST_VERSION=1.100.1

FROM rust:${RUST_VERSION}-slim-bookworm AS build
WORKDIR /src
# The whole workspace (see .dockerignore): Cargo reads every member's manifest even when it
# builds one package. Only `server` and its dependencies are compiled.
COPY . .
# rust-toolchain.toml names the image's toolchain; this adds its components if missing.
RUN rustup show active-toolchain || rustup toolchain install
# The cache mounts keep the registry and the build between local builds; in CI the layer cache
# keeps the base images, and an unchanged tree is not built again.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    CARGO_PROFILE_RELEASE_STRIP=symbols \
    cargo build --release --locked --package server --bin ballaconme-server \
    && mkdir -p /out/data /out/backups \
    && cp target/release/ballaconme-server /out/

# distroless/cc: glibc, libgcc and CA certificates, no shell and no package manager. The
# `nonroot` variant runs as uid and gid 65532.
FROM gcr.io/distroless/cc-debian12:nonroot
LABEL org.opencontainers.image.title="ballaconme-server" \
      org.opencontainers.image.description="The colleagues' server of Ballaconme: shared analyses for invited teachers" \
      org.opencontainers.image.source="https://github.com/physio/ballaconme" \
      org.opencontainers.image.licenses="MIT"
COPY --from=build /out/ballaconme-server /usr/local/bin/ballaconme-server
# Owned by the server's user, so that a named volume mounted there starts writable. A bind mount
# must be made writable for uid 65532 on the host (see docs/server.md).
COPY --from=build --chown=65532:65532 /out/data /data
COPY --from=build --chown=65532:65532 /out/backups /backups
# glibc makes up to 8 malloc arenas per core; two keep the memory of a burst from staying held.
ENV BALLACONME_DATA_DIR=/data \
    BALLACONME_LISTEN=0.0.0.0:8080 \
    MALLOC_ARENA_MAX=2
USER 65532:65532
VOLUME ["/data"]
EXPOSE 8080
# A request for /robots.txt: no key, no data folder, no shell or curl needed. Every 2 s while it
# starts, then every minute.
HEALTHCHECK --interval=60s --timeout=10s --start-period=30s --start-interval=2s --retries=3 \
    CMD ["/usr/local/bin/ballaconme-server", "health"]
ENTRYPOINT ["/usr/local/bin/ballaconme-server"]
