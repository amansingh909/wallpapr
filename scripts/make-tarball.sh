#!/bin/sh
# Packs the release download: target/dist/wallpapr-<version>-<arch>-linux.tar.gz
# Run after `cargo build --release --workspace` (scripts/build-deb.sh does it).
set -eu
cd "$(dirname "$0")/.."
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
NAME="wallpapr-$VERSION-$(uname -m)-linux"
OUT=target/dist
rm -rf "${OUT:?}/$NAME" "$OUT/$NAME.tar.gz"
mkdir -p "$OUT/$NAME/bin" "$OUT/$NAME/dist"
for b in wallpaprd wallpapr wallpapr-app; do
    cp "target/release/$b" "$OUT/$NAME/bin/"
done
cp -r dist/icons dist/man dist/scenes "$OUT/$NAME/dist/"
cp dist/io.github.amansingh909.Wallpapr.desktop dist/io.github.amansingh909.Wallpapr.metainfo.xml \
    dist/wallpaprd.service.in dist/config.example.toml "$OUT/$NAME/dist/"
cp scripts/install.sh scripts/uninstall.sh README.md LICENSE THIRD_PARTY_NOTICES.md CHANGELOG.md "$OUT/$NAME/"
python3 scripts/dependency-licenses.py "$OUT/$NAME/dependency-licenses.txt" >/dev/null
tar -C "$OUT" --owner=0 --group=0 --sort=name -czf "$OUT/$NAME.tar.gz" "$NAME"
printf '%s\n' "$OUT/$NAME.tar.gz"
