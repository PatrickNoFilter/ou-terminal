#!/usr/bin/env bash
# Build dist/ou-terminal_<version>_amd64.deb
set -euo pipefail
cd "$(dirname "$0")/.."

PKG=ou-terminal
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
ARCH=amd64
TARGET="${CARGO_TARGET_DIR:-target}/release"
DIST=dist
STAGE="$(mktemp -d)"
chmod 755 "$STAGE"
trap 'rm -rf "$STAGE"' EXIT

cargo build --release

install -Dm755 "$TARGET/$PKG" "$STAGE/usr/bin/$PKG"
install -Dm644 "$PKG.desktop" "$STAGE/usr/share/applications/$PKG.desktop"
install -Dm644 LICENSE "$STAGE/usr/share/doc/$PKG/copyright"
mkdir -p "$STAGE/DEBIAN"
cat > "$STAGE/DEBIAN/control" <<CONTROL
Package: $PKG
Version: $VERSION
Architecture: $ARCH
Maintainer: OU Linux <164853302+PatrickNoFilter@users.noreply.github.com>
Section: x11
Priority: optional
Depends: libc6, libgcc-s1, libx11-6, libxkbcommon0, libxkbcommon-x11-0, libgl1, libegl1, libwayland-client0, libwayland-cursor0, libwayland-egl1, libxcursor1, libxrandr2, libxi6
Recommends: xdg-utils
Description: OU Terminal - a Rust terminal for OU Linux
 A lightweight X11 terminal built in Rust with the OU theme palette.
CONTROL

mkdir -p "$DIST"
dpkg-deb --build --root-owner-group "$STAGE" "$DIST/${PKG}_${VERSION}_${ARCH}.deb"
echo "built $DIST/${PKG}_${VERSION}_${ARCH}.deb"
