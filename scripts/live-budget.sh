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
# SCREENS="eDP-1 ..." plays the scene only on those screens (default: every
# screen); screens without a wallpaper are left out of every check.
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
    if [ -n "${SCREENS:-}" ]; then
        for s in $SCREENS; do W set gtr --screen "$s" > /dev/null; done
    else
        W set gtr > /dev/null
    fi
}
W() { XDG_RUNTIME_DIR="$T/run" target/release/wallpapr "$@"; }
stop_wallpaprd() {
    W quit > /dev/null || true
    wait "$PID" 2> /dev/null || true
    PID=""
}
# True when every screen that has a wallpaper is in a state starting with $1.
all_state() {
    W --json status | python3 -I -c '
import json, sys
s = [x for x in json.load(sys.stdin)["data"]["screens"] if x["state"] != "no wallpaper"]
sys.exit(0 if s and all(x["state"].startswith(sys.argv[1]) for x in s) else 1)' "$1"
}
# Waits up to $2 seconds until every screen's state has started with $1
# for 10 seconds in a row. (Cover reports can arrive some seconds after
# start, so a screen may say showing before it says covered.)
wait_state() {
    local steady=0
    for _ in $(seq "$2"); do
        if all_state "$1"; then
            steady=$((steady + 1))
            [ "$steady" -ge 10 ] && return 0
        else
            steady=0
        fi
        sleep 1
    done
    echo "timed out waiting for every screen to be: $1"
    W status
    return 1
}

# Measures wallpaprd for 60 seconds while checking every 2 seconds that
# every screen's state still starts with $1. Prints the result, or fails
# when a screen left that state during the minute.
measure_while() {
    scripts/measure.py 60 wallpaprd > "$T/measure.txt" &
    local m=$! held=1
    while kill -0 "$m" 2> /dev/null; do
        all_state "$1" || held=0
        sleep 2
    done
    wait "$m"
    [ "$held" = 1 ] && all_state "$1" && cat "$T/measure.txt"
}
# Waits for every screen to be in state $1, warms up, and measures one
# clean minute, starting over whenever a screen leaves the state.
clean_minute() {
    local deadline=$((SECONDS + 1800))
    while :; do
        [ "$SECONDS" -lt "$deadline" ] || { echo "gave up waiting for: $1"; exit 1; }
        wait_state "$1" 1800
        sleep "$2"
        all_state "$1" || continue
        if result=$(measure_while "$1"); then
            echo "$result"
            return 0
        fi
        echo "a screen left \"$1\" during the measurement; measuring again" >&2
    done
}

case "$PART" in
visible)
    log "== $(date -Is) visible, GT-R on every screen"
    start_wallpaprd
    result=$(clean_minute showing 20)
    log "wallpaprd: $result"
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
        print("  anima", m["name"], m["size"], "fps", m["fps"], "paused", m["paused"], m["title"])
except Exception as e:
    print("  anima status unreadable:", e)' | tee -a "$OUT"
    kill "$PID" 2> /dev/null || true
    wait "$PID" 2> /dev/null || true
    PID=""
    ;;
covered)
    log "== $(date -Is) covered, GT-R on every screen"
    start_wallpaprd
    result=$(clean_minute "paused: covered" 10)
    log "wallpaprd covered: $result"
    W status | tee -a "$OUT"
    stop_wallpaprd
    ;;
*)
    echo "usage: $0 visible|covered"
    exit 2
    ;;
esac
