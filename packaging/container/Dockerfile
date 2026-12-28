# Open BIM Suite as a service (docs/api.md): open-bim-headless of a release, as it was built, for
# amd64 and arm64. The folder it is built from holds amd64/ and arm64/, each with what is in that
# release's open-bim-headless_*_linux-*.tar.gz.
#
#   docker run --rm --read-only --tmpfs /tmp --memory 1g --cpus 2 -p 127.0.0.1:8765:8765 \
#     -e API_KEY_SHA256=... ghcr.io/openaec-foundation/open-bim-headless:2026.53.3
#
# It keeps nothing: the work folder is /tmp, which goes with the container.
# (on arm64 the renderer of Debian 12 does not know the half precision the shaders unpack)
FROM debian:13-slim
ARG TARGETARCH
# fonts for the drawings, and Mesa's renderer in software for a picture
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates libfontconfig1 libxkbcommon0 libwayland-client0 libx11-6 libvulkan1 mesa-vulkan-drivers \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --uid 10001 --home-dir /tmp --no-create-home suite
COPY ${TARGETARCH}/ /opt/open-bim-headless/
ENV HOME=/tmp XDG_CACHE_HOME=/tmp/cache XDG_CONFIG_HOME=/tmp/config XDG_RUNTIME_DIR=/tmp
USER 10001
WORKDIR /tmp
EXPOSE 8765
ENTRYPOINT ["/opt/open-bim-headless/open-bim-headless", "--host", "0.0.0.0", "--port", "8765", "--folder", "/tmp"]
