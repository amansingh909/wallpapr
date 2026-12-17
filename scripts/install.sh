#!/bin/sh
# Installs Wallpapr: the service, the wallpapr command, the app, its
# launcher entry, icons, manual pages, AppStream metadata and a systemd user
# service.
#
#   ./install.sh                     for you only, into ~/.local
#   sudo ./install.sh --prefix /usr/local
#
# Works from a release download (bin/ beside this script) or from a source
# checkout after `cargo build --release`. DESTDIR is honored for packaging.
# Every file installed, and every folder created, is listed in
# <prefix>/share/wallpapr/install-manifest.txt as it happens, so
# uninstall.sh removes exactly those, even after an interrupted install.
# Running it again upgrades in place, also while Wallpapr is running.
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

# The prefix ends up in the launcher entry and the systemd unit, which do
# not take relative paths or spaces and give other characters a meaning.
case "$PREFIX" in
    /*) ;;
    *) printf 'install.sh: the prefix must be an absolute path, not %s\n' "$PREFIX" >&2; exit 2 ;;
esac
case "$PREFIX" in
    *[!A-Za-z0-9/._+-]*)
        printf 'install.sh: the prefix may only hold letters, digits and / . _ + -, not %s\n' "$PREFIX" >&2
        exit 2 ;;
esac

HERE="$(cd "$(dirname "$0")" && pwd)"
if [ -x "$HERE/bin/wallpaprd" ]; then
    BIN="$HERE/bin"
    DIST="$HERE/dist"
    DOCS="$HERE"
elif [ -x "$HERE/../target/release/wallpaprd" ]; then
    BIN="$HERE/../target/release"
    DIST="$HERE/../dist"
    DOCS="$HERE/.."
else
    printf 'install.sh: no built binaries found. In a source checkout, run:\n  cargo build --release\n' >&2
    exit 1
fi

APP_ID=io.github.amansingh909.Wallpapr
case "$PREFIX" in
    "$HOME"/*) UNIT_DIR="$PREFIX/share/systemd/user" ;;
    *) UNIT_DIR="$PREFIX/lib/systemd/user" ;;
esac

MANIFEST="$PREFIX/share/wallpapr/install-manifest.txt"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# record LINE: adds a line to the manifest (files as paths, folders the
# install created with a trailing /), keeping what an earlier install wrote.
record() {
    printf '%s\n' "$1" >> "$DESTDIR$MANIFEST"
}

# make_dir DIR: creates DIR and records each folder inside the prefix
# that did not exist yet.
make_dir() {
    missing=""
    d="$1"
    while [ ! -d "$DESTDIR$d" ]; do
        case "$d" in
            "$PREFIX"|"$PREFIX"/*) missing="$d/
$missing" ;;
        esac
        d="$(dirname "$d")"
    done
    mkdir -p "$DESTDIR$1"
    printf '%s' "$missing" | while IFS= read -r m; do
        if [ -n "$m" ]; then
            record "$m"
        fi
    done
}

make_dir "$(dirname "$MANIFEST")"
record "$MANIFEST"

# put SRC DEST MODE: installs one file and records it. The old file is
# removed first, so a binary that is running can be replaced.
put() {
    make_dir "$(dirname "$2")"
    rm -f "$DESTDIR$2"
    cp "$1" "$DESTDIR$2"
    chmod "$3" "$DESTDIR$2"
    record "$2"
}

for b in wallpaprd wallpapr wallpapr-app; do
    put "$BIN/$b" "$PREFIX/bin/$b" 755
done

sed "s|^Exec=wallpapr-app$|Exec=$PREFIX/bin/wallpapr-app|" "$DIST/$APP_ID.desktop" > "$TMP/desktop"
put "$TMP/desktop" "$PREFIX/share/applications/$APP_ID.desktop" 644

put "$DIST/$APP_ID.metainfo.xml" "$PREFIX/share/metainfo/$APP_ID.metainfo.xml" 644

for icon in "$DIST"/icons/hicolor/*/apps/*; do
    rel="${icon#"$DIST"/icons/}"
    put "$icon" "$PREFIX/share/icons/$rel" 644
done

sed "s|@BINDIR@|$PREFIX/bin|" "$DIST/wallpaprd.service.in" > "$TMP/unit"
put "$TMP/unit" "$UNIT_DIR/wallpaprd.service" 644

for page in "$DIST"/man/*.1; do
    put "$page" "$PREFIX/share/man/man1/$(basename "$page")" 644
done

for doc in LICENSE THIRD_PARTY_NOTICES.md dependency-licenses.txt README.md; do
    if [ -f "$DOCS/$doc" ]; then
        put "$DOCS/$doc" "$PREFIX/share/doc/wallpapr/$doc" 644
    fi
done
put "$DIST/config.example.toml" "$PREFIX/share/doc/wallpapr/config.example.toml" 644

# The scenes that come with Wallpapr, each file recorded like the rest.
# Scenes an earlier install put there go first, so one no longer shipped
# does not stay behind; the ones shipped now are put back below.
SCENES_DIR="$PREFIX/share/wallpapr/scenes"
if [ -f "$DESTDIR$MANIFEST" ]; then
    : > "$TMP/kept"
    : > "$TMP/old-dirs"
    while IFS= read -r path; do
        case "$path" in
            */../*|*/..|"$SCENES_DIR"/) printf '%s\n' "$path" >> "$TMP/kept" ;;
            "$SCENES_DIR"/*/) printf '%s\n' "${path%/}" >> "$TMP/old-dirs" ;;
            "$SCENES_DIR"/*) rm -f "$DESTDIR$path" ;;
            *) printf '%s\n' "$path" >> "$TMP/kept" ;;
        esac
    done < "$DESTDIR$MANIFEST"
    sort -ru "$TMP/old-dirs" | while IFS= read -r dir; do
        rmdir "$DESTDIR$dir" 2>/dev/null || true
    done
    cp "$TMP/kept" "$DESTDIR$MANIFEST"
fi
if [ -d "$DIST/scenes" ]; then
    find "$DIST/scenes" -type f | sort > "$TMP/scenes"
    while IFS= read -r f; do
        put "$f" "$PREFIX/share/wallpapr/scenes/${f#"$DIST"/scenes/}" 644
    done < "$TMP/scenes"
fi

sort -u "$DESTDIR$MANIFEST" > "$TMP/manifest"
cp "$TMP/manifest" "$DESTDIR$MANIFEST"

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
if [ -z "$DESTDIR" ] && command -v pgrep >/dev/null 2>&1 && pgrep -u "$(id -u)" -x wallpaprd >/dev/null 2>&1; then
    printf 'Wallpapr is running: restart it to use this version, with\n  systemctl --user restart wallpaprd\nor `wallpapr quit` and open the app again.\n'
else
    printf 'Open Wallpapr from your app launcher. To start it at login, turn on\n"Start Wallpapr when you log in" in its Settings.\n'
fi
