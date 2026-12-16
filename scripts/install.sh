#!/bin/sh
# Installs Wallpapr: the service, the wallpapr command, the app, its
# launcher entry, icons, AppStream metadata and a systemd user service.
#
#   ./install.sh                     for you only, into ~/.local
#   sudo ./install.sh --prefix /usr/local
#
# Works from a release download (bin/ beside this script) or from a source
# checkout after `cargo build --release`. DESTDIR is honored for packaging.
# A list of every installed file goes to <prefix>/share/wallpapr/install-manifest.txt
# so uninstall.sh removes exactly those.
set -eu

usage() {
    cat <<'EOF'
Usage: install.sh [--prefix DIR] [--no-systemd]

  --prefix DIR   where to install (default: ~/.local)
  --no-systemd   do not reload systemd after installing
EOF
}

PREFIX="${PREFIX:-$HOME/.local}"
SYSTEMD=1
while [ $# -gt 0 ]; do
    case "$1" in
        --prefix) [ $# -ge 2 ] || { usage >&2; exit 2; }; PREFIX="$2"; shift 2 ;;
        --prefix=*) PREFIX="${1#*=}"; shift ;;
        --no-systemd) SYSTEMD=0; shift ;;
        -h|--help) usage; exit 0 ;;
        *) printf 'install.sh: unknown option %s\n\n' "$1" >&2; usage >&2; exit 2 ;;
    esac
done
DESTDIR="${DESTDIR:-}"
PREFIX="${PREFIX%/}"

HERE="$(cd "$(dirname "$0")" && pwd)"
if [ -x "$HERE/bin/wallpaprd" ]; then
    BIN="$HERE/bin"
    DIST="$HERE/dist"
elif [ -x "$HERE/../target/release/wallpaprd" ]; then
    BIN="$HERE/../target/release"
    DIST="$HERE/../dist"
    DOCS="$HERE/.."
else
    printf 'install.sh: no built binaries found. In a source checkout, run:\n  cargo build --release\n' >&2
    exit 1
fi
DOCS="${DOCS:-$HERE}"

APP_ID=io.github.amansingh909.Wallpapr
case "$PREFIX" in
    "$HOME"/*) UNIT_DIR="$PREFIX/share/systemd/user" ;;
    *) UNIT_DIR="$PREFIX/lib/systemd/user" ;;
esac

MANIFEST_DIR="$PREFIX/share/wallpapr"
LIST="$(mktemp)"
trap 'rm -f "$LIST"' EXIT

# put SRC DEST MODE: copies one file and records it.
put() {
    mkdir -p "$DESTDIR$(dirname "$2")"
    cp "$1" "$DESTDIR$2"
    chmod "$3" "$DESTDIR$2"
    printf '%s\n' "$2" >> "$LIST"
}

for b in wallpaprd wallpapr wallpapr-app; do
    put "$BIN/$b" "$PREFIX/bin/$b" 755
done

TMP_DESKTOP="$(mktemp)"
sed "s|^Exec=wallpapr-app$|Exec=$PREFIX/bin/wallpapr-app|" "$DIST/$APP_ID.desktop" > "$TMP_DESKTOP"
put "$TMP_DESKTOP" "$PREFIX/share/applications/$APP_ID.desktop" 644
rm -f "$TMP_DESKTOP"

put "$DIST/$APP_ID.metainfo.xml" "$PREFIX/share/metainfo/$APP_ID.metainfo.xml" 644

for icon in "$DIST"/icons/hicolor/*/apps/*; do
    rel="${icon#"$DIST"/icons/}"
    put "$icon" "$PREFIX/share/icons/$rel" 644
done

TMP_UNIT="$(mktemp)"
sed "s|@BINDIR@|$PREFIX/bin|" "$DIST/wallpaprd.service.in" > "$TMP_UNIT"
put "$TMP_UNIT" "$UNIT_DIR/wallpaprd.service" 644
rm -f "$TMP_UNIT"

for page in "$DIST"/man/*.1; do
    put "$page" "$PREFIX/share/man/man1/$(basename "$page")" 644
done

for doc in LICENSE THIRD_PARTY_NOTICES.md dependency-licenses.txt README.md; do
    if [ -f "$DOCS/$doc" ]; then
        put "$DOCS/$doc" "$PREFIX/share/doc/wallpapr/$doc" 644
    fi
done
put "$DIST/config.example.toml" "$PREFIX/share/doc/wallpapr/config.example.toml" 644

printf '%s\n' "$MANIFEST_DIR/install-manifest.txt" >> "$LIST"
mkdir -p "$DESTDIR$MANIFEST_DIR"
sort -u "$LIST" > "$DESTDIR$MANIFEST_DIR/install-manifest.txt"

if [ -z "$DESTDIR" ]; then
    if command -v gtk-update-icon-cache >/dev/null 2>&1 && [ -f "$PREFIX/share/icons/hicolor/index.theme" ]; then
        gtk-update-icon-cache -q -t -f "$PREFIX/share/icons/hicolor" || true
    fi
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database -q "$PREFIX/share/applications" || true
    fi
    if [ "$SYSTEMD" = 1 ] && command -v systemctl >/dev/null 2>&1; then
        case "$PREFIX" in
            "$HOME"/*) systemctl --user daemon-reload || true ;;
        esac
    fi
fi

printf 'Wallpapr is installed in %s.\n' "$PREFIX"
case ":$PATH:" in
    *":$PREFIX/bin:"*) ;;
    *) printf 'Note: %s/bin is not on your PATH, so the wallpapr command needs its full path.\n' "$PREFIX" ;;
esac
printf 'Open Wallpapr from your app launcher. To start it at login, turn on\n"Start Wallpapr when you log in" in its Settings.\n'
