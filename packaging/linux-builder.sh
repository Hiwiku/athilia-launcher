#!/bin/sh
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends libgtk-3-dev libwebkit2gtk-4.1-dev libdbus-1-dev libxdo-dev libssl-dev pkg-config dpkg-dev lintian file >/dev/null
cargo test --release --locked
cargo build --locked --release
BUILD="${CARGO_TARGET_DIR:-target}/release"
"$BUILD/athilia-launcher" --smoke-test
rm -rf .build/deb-root
mkdir -p .build/installers .build/deb-root/DEBIAN \
  .build/deb-root/opt \
  .build/deb-root/usr/bin \
  .build/deb-root/usr/share/applications \
  .build/deb-root/usr/share/icons/hicolor/256x256/apps \
  .build/deb-root/usr/share/lintian/overrides \
  .build/deb-root/usr/share/man/man1 \
  .build/deb-root/usr/share/doc/athilia-launcher
install -Dm755 "$BUILD/athilia-launcher" .build/deb-root/opt/athilia-launcher/athilia-launcher
ln -s /opt/athilia-launcher/athilia-launcher .build/deb-root/usr/bin/athilia-launcher
cp packaging/debian/athilia-launcher.desktop .build/deb-root/usr/share/applications/
cp packaging/assets/icon-256.png .build/deb-root/usr/share/icons/hicolor/256x256/apps/athilia-launcher.png
cp packaging/debian/control .build/deb-root/DEBIAN/control
cp packaging/debian/postinst .build/deb-root/DEBIAN/postinst
cp packaging/debian/postrm .build/deb-root/DEBIAN/postrm
cp packaging/debian/lintian-overrides .build/deb-root/usr/share/lintian/overrides/athilia-launcher
cp packaging/debian/athilia-launcher.1 .build/deb-root/usr/share/man/man1/
gzip -9n .build/deb-root/usr/share/man/man1/athilia-launcher.1
cp packaging/debian/copyright .build/deb-root/usr/share/doc/athilia-launcher/copyright
cp packaging/debian/changelog .build/deb-root/usr/share/doc/athilia-launcher/changelog
gzip -9n .build/deb-root/usr/share/doc/athilia-launcher/changelog
chmod 755 .build/deb-root/DEBIAN/postinst .build/deb-root/DEBIAN/postrm
chmod 755 .build/deb-root/opt/athilia-launcher/athilia-launcher
find .build/deb-root -type f -name '*.so*' -exec chmod 644 {} \;
find .build/deb-root -type f -exec chmod go-w {} \;
find .build/deb-root -type f ! -name '*.so*' ! -name athilia-launcher ! -path '*/DEBIAN/*' -exec chmod 644 {} \;
find .build/deb-root -type d -exec chmod 755 {} \;
chmod 644 .build/deb-root/usr/share/lintian/overrides/athilia-launcher .build/deb-root/usr/share/doc/athilia-launcher/* .build/deb-root/usr/share/man/man1/*
chmod 755 .build/deb-root/DEBIAN/postinst .build/deb-root/DEBIAN/postrm
VERSION=$(sed -n 's/^Version: //p' packaging/debian/control)
PACKAGE=".build/installers/athilia-launcher_${VERSION}_amd64.deb"
dpkg-deb --root-owner-group --build .build/deb-root "$PACKAGE"
lintian --no-tag-display-limit "$PACKAGE" || true
ls -lh "$PACKAGE"
