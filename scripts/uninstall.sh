#!/bin/sh
# Removes what install.sh installed, using its manifest, and stops Wallpapr.
# Only the files it lists, and the folders it says the install created, are
# removed. Your settings in ~/.config/wallpapr and ~/.local/state/wallpapr
# are kept.
#
#   ./uninstall.sh                   from ~/.local
#   sudo ./uninstall.sh --prefix /usr/local
set -eu

usage() {
    cat <<'EOF'
Usage: uninstall.sh [--prefix DIR] [--no-systemd]

  --prefix DIR   where Wallpapr was installed (default: ~/.local)
  --no-systemd   do not stop or disable the service through systemd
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
        *) printf 'uninstall.sh: unknown option %s\n\n' "$1" >&2; usage >&2; exit 2 ;;
    esac
done
DESTDIR="${DESTDIR:-}"
PREFIX="${PREFIX%/}"
MANIFEST="$DESTDIR$PREFIX/share/wallpapr/install-manifest.txt"

if [ ! -f "$MANIFEST" ]; then
    printf 'uninstall.sh: no Wallpapr install found in %s (no %s)\n' "$PREFIX" "$MANIFEST" >&2
    exit 1
fi

if [ -z "$DESTDIR" ]; then
    if [ "$SYSTEMD" = 1 ] && command -v systemctl >/dev/null 2>&1 && [ "$(id -u)" != 0 ]; then
        systemctl --user stop wallpaprd.service 2>/dev/null || true
        # The app writes this file when "Start Wallpapr when you log in" is on.
        login_unit="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/wallpaprd.service"
        if [ -f "$login_unit" ] && grep -qxF "ExecStart=$PREFIX/bin/wallpaprd" "$login_unit"; then
            systemctl --user disable wallpaprd.service 2>/dev/null || true
            rm -f "$login_unit"
        fi
    fi
    # Started by the app rather than systemd: ask it to quit.
    if [ -x "$PREFIX/bin/wallpapr" ] && [ "$(id -u)" != 0 ]; then
        "$PREFIX/bin/wallpapr" quit >/dev/null 2>&1 || true
    fi
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
cp "$MANIFEST" "$TMP/manifest"
: > "$TMP/dirs"
while IFS= read -r path; do
    case "$path" in
        "$PREFIX"/*) ;;
        *) printf 'uninstall.sh: skipping %s, outside %s\n' "$path" "$PREFIX" >&2; continue ;;
    esac
    case "$path" in
        */../*|*/..|*/./*|*/.|*//*)
            printf 'uninstall.sh: skipping %s, not a plain path\n' "$path" >&2; continue ;;
    esac
    case "$path" in
        */) printf '%s\n' "${path%/}" >> "$TMP/dirs" ;;
        *) rm -f "$DESTDIR$path" ;;
    esac
done < "$TMP/manifest"

# The folders the install created, deepest first, when they are empty.
sort -ru "$TMP/dirs" | while IFS= read -r dir; do
    rmdir "$DESTDIR$dir" 2>/dev/null || true
done

if [ -z "$DESTDIR" ]; then
    if command -v update-desktop-database >/dev/null 2>&1 && [ -d "$PREFIX/share/applications" ]; then
        update-desktop-database -q "$PREFIX/share/applications" || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1 && [ -f "$PREFIX/share/icons/hicolor/index.theme" ]; then
        gtk-update-icon-cache -q -t -f "$PREFIX/share/icons/hicolor" || true
    fi
    if [ "$SYSTEMD" = 1 ] && command -v systemctl >/dev/null 2>&1; then
        case "$PREFIX" in
            "$HOME"/*) systemctl --user daemon-reload 2>/dev/null || true ;;
        esac
    fi
fi

printf 'Wallpapr is removed from %s. Your settings in ~/.config/wallpapr are kept.\n' "$PREFIX"
if [ "$(id -u)" = 0 ]; then
    printf 'If "Start Wallpapr when you log in" was on, turn it off in each user session too:\n  systemctl --user disable wallpaprd.service\n  rm ~/.config/systemd/user/wallpaprd.service\n'
fi
