#!/bin/sh
# Сборка Arch Linux пакета (запускать от обычного пользователя, не root).
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
cargo test --release --locked
cargo build --locked --release
target/release/athilia-launcher --smoke-test
mkdir -p "$ROOT/dist"
( cd packaging/arch && PKGDEST="$ROOT/dist" makepkg -f --noconfirm )
package=$(cd packaging/arch && PKGDEST="$ROOT/dist" makepkg --packagelist)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
test -n "$version"
output="$ROOT/dist/Athilia-Launcher-$version-Arch-x86_64.pkg.tar.zst"
mv "$package" "$output"
sha256sum "$output"
