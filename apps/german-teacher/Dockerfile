# Build german-teacher for the browser (wasm32-unknown-unknown) and serve the static bundle.
#
# Build from the repo root (this app depends on ../../crates/design-system via a path dependency,
# so the build context must include it too):
#   docker build -f apps/german-teacher/Dockerfile -t german-teacher-web .
#   docker run --rm -p 8080:80 german-teacher-web

FROM rust:1.100.0-slim-trixie AS builder
ARG TARGETARCH

# build-essential/pkg-config: some dependencies' build scripts need a C toolchain even when the
# final artifact targets wasm32. trunk itself is fetched as a prebuilt binary (matching
# tools.txt's pinned version) rather than `cargo install`ed: compiling it from source needs more
# RAM than a typical Docker build gets and gets OOM-killed during the final link step.
RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential pkg-config curl \
    && rm -rf /var/lib/apt/lists/* \
    && rustup target add wasm32-unknown-unknown \
    && case "$TARGETARCH" in \
         amd64) TRUNK_ARCH=x86_64-unknown-linux-musl ;; \
         arm64) TRUNK_ARCH=aarch64-unknown-linux-musl ;; \
         *) echo "unsupported TARGETARCH: $TARGETARCH" >&2; exit 1 ;; \
       esac \
    && curl -sSL "https://github.com/trunk-rs/trunk/releases/download/v0.22.2/trunk-${TRUNK_ARCH}.tar.gz" \
       | tar -xz -C /usr/local/bin trunk

WORKDIR /repo
COPY crates/design-system crates/design-system
COPY apps/german-teacher apps/german-teacher

WORKDIR /repo/apps/german-teacher
RUN trunk build --release

FROM nginx:1.27-alpine
COPY --from=builder /repo/apps/german-teacher/dist /usr/share/nginx/html
EXPOSE 80
