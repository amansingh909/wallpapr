#!/bin/sh
# Builds the Debian package: target/debian/wallpapr_<version>-1_amd64.deb
# Needs cargo-deb: cargo install cargo-deb --locked
set -eu
cd "$(dirname "$0")/.."
cargo build --release --workspace
python3 scripts/dependency-licenses.py target/dist/dependency-licenses.txt
mkdir -p target/man
for page in dist/man/*.1; do
    gzip -9 -n -c "$page" > "target/man/$(basename "$page").gz"
done
cargo deb -p wallpapr-app --no-build "$@"
