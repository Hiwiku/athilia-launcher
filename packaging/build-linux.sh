#!/bin/sh
# Сборка Rust + .deb выполняется в чистом Debian 12, без root на хосте.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
test -f "$ROOT/Cargo.toml" && test -f "$ROOT/packaging/linux-builder.sh" || exit 1
mkdir -p "$ROOT/.build/installers"
exec podman run --rm \
  -v "$ROOT":/work \
  -e CARGO_TARGET_DIR=/tmp/target -w /work \
  docker.io/library/rust:bookworm \
  sh packaging/linux-builder.sh
