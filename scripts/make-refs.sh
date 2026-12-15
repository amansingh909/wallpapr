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

status=0
for name in "$@"; do
    dir="$WALLPAPR_TESTDATA/$name"
    if [[ ! -f "$dir/project.json" ]]; then
        echo "$name: no such test wallpaper" >&2
        status=1
        continue
    fi
    dump="$WALLPAPR_RESEARCH/out/tmp/refs-$name-f$frames-$$"
    rm -rf "$dump"
    mkdir -p "$dump"
    if ! "$sandbox" "$anima" verify --kind scene --dir "$dir" --width 1280 --height 720 \
        --frames "$frames" --dump-dir "$dump" > "$dump.log" 2>&1; then
        echo "$name: anima verify failed, see $dump.log" >&2
        status=1
        continue
    fi
    shopt -s nullglob
    pngs=("$dump"/*.png)
    shopt -u nullglob
    if [[ ${#pngs[@]} -ne 1 ]]; then
        echo "$name: expected one PNG from anima, got ${#pngs[@]} (log: $dump.log)" >&2
        status=1
        continue
    fi
    mv "${pngs[0]}" "$dest/$name.png"
    rm -rf "$dump" "$dump.log"
    echo "$name -> $dest/$name.png"
done
exit $status
