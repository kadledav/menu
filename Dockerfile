# menu: a static musl binary on distroless "static" (no shell, no package
# manager, no libc), running as 65532:65532.
#
# Every input is pinned and dated by tools/dep-age.py: base images by tag and
# digest, Debian packages by exact version, crates by Cargo.lock. The image is
# built natively for linux/amd64 and linux/arm64 (no emulation):
#   docker build -t menu .
# (with Podman add --format docker, which keeps the HEALTHCHECK).

# The Rust release matches rust-toolchain.toml, which stays out of the build
# context so that rustup installs nothing else.
FROM rust:1.99.0-slim-trixie@sha256:2752b332db73fdbb7dc576f06c82ed1f312005784ef913d7e04a28f5f55dc581 AS build

# musl toolchain for the static build (the bundled SQLite is C), from a fixed
# snapshot of the Debian archive. The dry run proves that apt installs exactly
# these three pinned packages. To update, change the snapshot and all pins
# together.
RUN echo 'deb [check-valid-until=no] https://snapshot.debian.org/archive/debian/20261101T000000Z trixie main' > /etc/apt/sources.list \
 && rm -f /etc/apt/sources.list.d/debian.sources \
 && apt-get update \
 && test "$(apt-get install -s --no-install-recommends musl=1.2.5-3.1~deb13u1 musl-dev=1.2.5-3.1~deb13u1 musl-tools=1.2.5-3.1~deb13u1 | grep -c '^Inst ')" = 3 \
 && apt-get install -y --no-install-recommends musl=1.2.5-3.1~deb13u1 musl-dev=1.2.5-3.1~deb13u1 musl-tools=1.2.5-3.1~deb13u1 \
 && rm -rf /var/lib/apt/lists/*

ARG TARGETARCH
ENV CC_x86_64_unknown_linux_musl=musl-gcc \
    CC_aarch64_unknown_linux_musl=musl-gcc
RUN case "$TARGETARCH" in \
      amd64) echo x86_64-unknown-linux-musl ;; \
      arm64) echo aarch64-unknown-linux-musl ;; \
      *) echo "unsupported TARGETARCH '$TARGETARCH'" >&2; exit 1 ;; \
    esac > /rust-target \
 && rustup target add "$(cat /rust-target)"

WORKDIR /src
COPY Cargo.toml Cargo.lock build.rs ./
COPY src src
COPY web web
RUN target="$(cat /rust-target)" \
 && cargo build --release --locked --target "$target" \
 && install -D -m 0755 "target/$target/release/menu" /out/menu \
 && mkdir -p /out/data

FROM gcr.io/distroless/static-debian13:nonroot@sha256:25ac8f0c3b2334a9eb05452266bd4697864a8c8ef0ef71e5e6480d7f92868329

# The licence label is kept in sync by tools/licenses.py --check.
LABEL org.opencontainers.image.title="menu" \
      org.opencontainers.image.description="Dinner picker, week plan and shopping list" \
      org.opencontainers.image.source="https://github.com/kadledav/menu" \
      org.opencontainers.image.licenses="MIT AND Apache-2.0 AND BSD-3-Clause AND Zlib AND Unicode-3.0 AND Apache-2.0 WITH LLVM-exception"

COPY --from=build /out/menu /menu
COPY LICENSE THIRD-PARTY-NOTICES.txt /licenses/
# The exact crate versions in the binary, for SBOM tools.
COPY Cargo.lock /usr/share/doc/menu/Cargo.lock
# A fresh named volume takes this ownership; a bind mount keeps the host's.
COPY --from=build --chown=65532:65532 /out/data /data

# The root filesystem may be read-only: SQLite's temporary files go to the
# data directory too.
ENV SQLITE_TMPDIR=/data
USER 65532:65532
VOLUME /data
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/menu", "healthcheck"]
ENTRYPOINT ["/menu"]
