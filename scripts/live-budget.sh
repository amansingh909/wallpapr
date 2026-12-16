#!/bin/bash
# Measures the GT-R scene live on every screen, the way the 2026-12-14 tests
# measured other players (scripts/measure.py, 60 seconds after a 20 second
# warm-up, 30 fps on AC).
#
#   live-budget.sh visible   wallpaprd, then anima, with the desktop
#                            uncovered (waits until wallpaprd says both
#                            screens are showing)
#   live-budget.sh covered   wallpaprd with windows covering every screen
#                            (waits until it says every screen is paused)
#
# Results are appended to $OUT (default /tmp/wallpapr-budget.txt). The
# anima part needs WALLPAPR_RESEARCH (the research folder with anima built
# and sandbox-live.sh).
set -euo pipefail
PART="${1:?visible or covered}"
: "${WALLPAPR_TESTDATA:?}" "${WALLPAPR_ASSETS:?}" "${WAYLAND_DISPLAY:?}" "${XDG_RUNTIME_DIR:?}"
OUT="${OUT:-/tmp/wallpapr-budget.txt}"
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
cargo build -q --release -p wallpaprd -p wallpapr-cli

ORIG_RUNTIME="$XDG_RUNTIME_DIR"
DISPLAY_SOCK="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
T=$(mktemp -d)
PID=""
cleanup() {
    [ -n "$PID" ] && kill "$PID" 2> /dev/null || true
    wait 2> /dev/null || true
    rm -rf "$T"
}
trap cleanup EXIT
log() { echo "$*" | tee -a "$OUT"; }

start_wallpaprd() {
    mkdir -p "$T/run" "$T/config/wallpapr" "$T/state" "$T/data"
    cat > "$T/config/wallpapr/config.toml" <<EOT
assets = "$WALLPAPR_ASSETS"
library = ["$WALLPAPR_TESTDATA"]
EOT
    XDG_RUNTIME_DIR="$T/run" WAYLAND_DISPLAY="$DISPLAY_SOCK" XDG_CONFIG_HOME="$T/config" \
        XDG_STATE_HOME="$T/state" XDG_DATA_HOME="$T/data" target/release/wallpaprd 2> "$T/daemon.log" &
    PID=$!
    for _ in $(seq 100); do
        [ -S "$T/run/wallpapr.sock" ] && break
        sleep 0.1
    done
    W set gtr > /dev/null
}
W() { XDG_RUNTIME_DIR="$T/run" target/release/wallpapr "$@"; }
stop_wallpaprd() {
    W quit > /dev/null || true
    wait "$PID" 2> /dev/null || true
    PID=""
}
# Waits up to $2 seconds until every screen's state has started with $1
# for 5 seconds in a row. (Right after start, before the first cover
# report arrives, every screen briefly says showing.)
wait_state() {
    local steady=0
    for _ in $(seq "$2"); do
        if W --json status | python3 -I -c '
import json, sys
s = json.load(sys.stdin)["data"]["screens"]
sys.exit(0 if s and all(x["state"].startswith(sys.argv[1]) for x in s) else 1)' "$1"; then
            steady=$((steady + 1))
            [ "$steady" -ge 5 ] && return 0
        else
            steady=0
        fi
        sleep 1
    done
    echo "timed out waiting for every screen to be: $1"
    W status
    return 1
}

case "$PART" in
visible)
    log "== $(date -Is) visible, GT-R on every screen"
    start_wallpaprd
    wait_state showing 1800
    sleep 20
    wait_state showing 5
    log "wallpaprd: $(scripts/measure.py 60 wallpaprd)"
    W status | tee -a "$OUT"
    stop_wallpaprd

    : "${WALLPAPR_RESEARCH:?}"
    R="$WALLPAPR_RESEARCH"
    rm -f "$R/out/tmp/run/anima.sock"
    "$R/sandbox-live.sh" "$R/anima/target/release/animad" > "$T/anima.log" 2>&1 &
    PID=$!
    for _ in $(seq 100); do
        [ -S "$R/out/tmp/run/anima.sock" ] && break
        sleep 0.1
    done
    "$R/sandbox-live.sh" "$R/anima/target/release/anima" set "$R/content/2055397595" > /dev/null
    sleep 20
    log "anima: $(scripts/measure.py 60 animad)"
    "$R/sandbox-live.sh" "$R/anima/target/release/anima" status --json 2> /dev/null |
        python3 -I -c '
import json, sys
try:
    s = json.load(sys.stdin)
    for m in s.get("monitors", []):
        print(f"  anima {m[\"name\"]} {m[\"size\"]} fps={m[\"fps\"]} paused={m[\"paused\"]} {m[\"title\"]}")
except Exception as e:
    print("  anima status unreadable:", e)' | tee -a "$OUT"
    kill "$PID" 2> /dev/null || true
    wait "$PID" 2> /dev/null || true
    PID=""
    ;;
covered)
    log "== $(date -Is) covered, GT-R on every screen"
    start_wallpaprd
    wait_state "paused: covered" 1800
    sleep 10
    log "wallpaprd covered: $(scripts/measure.py 60 wallpaprd)"
    W status | tee -a "$OUT"
    stop_wallpaprd
    ;;
*)
    echo "usage: $0 visible|covered"
    exit 2
    ;;
esac
