# syntax=docker/dockerfile:1
# The BIM platform as a service (docs/platform.md, "In a container"), for amd64 and arm64: its server,
# built here from this source, with the page and the checks of a release. Built from the top of the
# repository:
#
#   docker buildx build -f packaging/platform/Dockerfile --platform linux/arm64 -t open-bim-platform .
#
# It answers inside the container alone (127.0.0.1:8771): a web server that signs people in stands
# beside it in the same network, as in compose.yaml.
FROM docker.io/library/rust:1.99-slim-bookworm AS server
WORKDIR /src
# (the crate stands on its own: with the lock file of the suite its parts keep their versions, and
# nothing else of the suite is fetched)
COPY crates/bim-platform/ Cargo.lock ./
RUN cargo build --release

FROM docker.io/library/debian:12-slim AS release
ARG TARGETARCH
# The release the page and the checks come from, with the SHA-256 GitHub gives for each download.
ARG RELEASE=2026.52.1
ARG PLATFORM_SHA256_AMD64=5307b60450e26800af6e91f46ce89ecd46e3a7c68a1c7cc277c39d1c8d4d564c
ARG PLATFORM_SHA256_ARM64=8f7b77a42afafb32ed5ff44cf74b60ab6816e48b2e8640938b7e8c40c20c86fb
ARG SUITE_SHA256_AMD64=48637a795193f0c31f36e0719ab28e51ee1f2a0aa58e0d036254643461a631c6
ARG SUITE_SHA256_ARM64=6eafb2e4609048e541327fc696f33daf936b3ed26fe68f5d40963abbfa4bf8d8
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl
RUN set -eu; \
    case "$TARGETARCH" in \
      amd64) arch=x64; platform=$PLATFORM_SHA256_AMD64; suite=$SUITE_SHA256_AMD64 ;; \
      arm64) arch=arm64; platform=$PLATFORM_SHA256_ARM64; suite=$SUITE_SHA256_ARM64 ;; \
      *) echo "no release for $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    get() { \
      curl -fsSL --retry 3 -o "/tmp/$1.tar.gz" "https://github.com/OpenAEC-Foundation/open-bim-suite/releases/download/v$RELEASE/$1_${RELEASE}_linux-$arch.tar.gz"; \
      echo "$2  /tmp/$1.tar.gz" | sha256sum -c --quiet; \
      mkdir -p "/tmp/$1"; \
      tar -xzf "/tmp/$1.tar.gz" -C "/tmp/$1" --strip-components 1; \
    }; \
    get open-bim-platform "$platform"; \
    get open-3d-viewer "$suite"; \
    mkdir /out; \
    mv /tmp/open-bim-platform/platform /tmp/open-bim-platform/LICENSE /tmp/open-3d-viewer/open-3d-viewer /out/

FROM docker.io/library/debian:12-slim
# what the suite needs to start, for the checks
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates libfontconfig1 libxkbcommon0 libwayland-client0 libx11-6 \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --uid 10001 --home-dir /tmp --no-create-home platform \
 && install -d -o 10001 -g 10001 -m 750 /data
COPY --from=release /out/ /opt/open-bim-platform/
COPY --from=server /src/target/release/open-bim-platform /opt/open-bim-platform/
COPY --chmod=755 packaging/platform/healthy.sh /opt/open-bim-platform/healthy
ENV HOME=/tmp XDG_CACHE_HOME=/tmp/cache XDG_CONFIG_HOME=/tmp/config \
    OPEN_BIM_PLATFORM_PROJECTS=/data/projects
USER 10001
WORKDIR /tmp
VOLUME /data
HEALTHCHECK --interval=15s --timeout=5s --start-period=20s CMD ["/opt/open-bim-platform/healthy"]
ENTRYPOINT ["/opt/open-bim-platform/open-bim-platform", "--no-browser", "--port", "8771"]
