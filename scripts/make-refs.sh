#!/usr/bin/env bash
# Renders reference images with anima's verify command for the named test
# wallpapers. anima runs inside the research sandbox, which can only write
# under $WALLPAPR_RESEARCH/out.
#
# Usage: scripts/make-refs.sh [--frames N] <name>...
# Output: $WALLPAPR_REFS/anima/<name>.png for N = 40 (the default),
#         $WALLPAPR_REFS/anima-f<N>/<name>.png otherwise.
set -euo pipefail

frames=40
if [[ "${1:-}" == "--frames" ]]; then
    frames="$2"
    shift 2
fi
if [[ $# -eq 0 ]]; then
    echo "usage: $0 [--frames N] <name>..." >&2
    exit 2
fi
: "${WALLPAPR_RESEARCH:?set WALLPAPR_RESEARCH}"
: "${WALLPAPR_TESTDATA:?set WALLPAPR_TESTDATA}"
: "${WALLPAPR_REFS:?set WALLPAPR_REFS}"

anima="$WALLPAPR_RESEARCH/anima/target/release/anima"
sandbox="$WALLPAPR_RESEARCH/sandbox.sh"
if [[ "$frames" == 40 ]]; then
    dest="$WALLPAPR_REFS/anima"
else
    dest="$WALLPAPR_REFS/anima-f$frames"
fi
mkdir -p "$dest"
if [[ -L "$dest" ]]; then
    echo "$dest is a symbolic link; refusing to write references through it" >&2
    exit 1
fi

status=0
for name in "$@"; do
    dir="$WALLPAPR_TESTDATA/$name"
    if [[ ! -f "$dir/project.json" ]]; then
        echo "$name: no such test wallpaper" >&2
        status=1
        continue
    fi
    # anima can write anywhere under out/, so the dump folder gets an
    # unpredictable name and the log stays outside what anima can write.
    mkdir -p "$WALLPAPR_RESEARCH/out/tmp"
    dump=$(mktemp -d "$WALLPAPR_RESEARCH/out/tmp/refs-$name-f$frames-XXXXXXXX")
    log=$(mktemp "${TMPDIR:-/tmp}/wallpapr-refs-$name-XXXXXXXX.log")
    if ! "$sandbox" "$anima" verify --kind scene --dir "$dir" --width 1280 --height 720 \
        --frames "$frames" --dump-dir "$dump" > "$log" 2>&1; then
        echo "$name: anima verify failed, see $log" >&2
        status=1
        continue
    fi
    shopt -s nullglob
    pngs=("$dump"/*.png)
    shopt -u nullglob
    if [[ ${#pngs[@]} -ne 1 || -L "${pngs[0]}" || ! -f "${pngs[0]}" ]]; then
        echo "$name: expected one regular PNG from anima in $dump (log: $log)" >&2
        status=1
        continue
    fi
    # Copy the bytes rather than moving the file anima made. No sandboxed
    # process can swap the file after the check: the sandbox has its own PID
    # namespace (--unshare-pid, --die-with-parent), so everything in it is
    # gone once anima's verify returns.
    # Replace the reference without following anything planted at its path:
    # noclobber opens it with O_EXCL, which fails on an existing link.
    rm -f -- "$dest/$name.png"
    (set -C; cat -- "${pngs[0]}" > "$dest/$name.png")
    rm -rf -- "$dump" "$log"
    echo "$name -> $dest/$name.png"
done
exit $status
