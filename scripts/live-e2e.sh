#!/bin/bash
# End-to-end check of wallpaprd on the running desktop. It shows the GT-R
# test scene on every screen for under a minute, then stops the daemon,
# which brings back COSMIC's own background. Needs WALLPAPR_LIVE=1 and the
# test data variables (WALLPAPR_TESTDATA, WALLPAPR_ASSETS).
set -euo pipefail

if [ "${WALLPAPR_LIVE:-}" != 1 ]; then
    echo "skipped: set WALLPAPR_LIVE=1 to run against the desktop"
    exit 0
fi
: "${WALLPAPR_TESTDATA:?}" "${WALLPAPR_ASSETS:?}" "${WAYLAND_DISPLAY:?}" "${XDG_RUNTIME_DIR:?}"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
cargo build -q --release -p wallpaprd -p wallpapr-cli -p wallpapr-verify

T=$(mktemp -d)
mkdir -p "$T/run" "$T/config/wallpapr" "$T/state" "$T/data" "$T/web"
cat > "$T/config/wallpapr/config.toml" <<EOF
assets = "$WALLPAPR_ASSETS"
library = ["$WALLPAPR_TESTDATA"]
fullscreen = "run"
maximized = "run"
covered = "run"
EOF
printf '%s\n' '{"title":"Web Test","type":"web","file":"index.html"}' > "$T/web/project.json"

DISPLAY_SOCK="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
export XDG_RUNTIME_DIR="$T/run" WAYLAND_DISPLAY="$DISPLAY_SOCK"
export XDG_CONFIG_HOME="$T/config" XDG_STATE_HOME="$T/state" XDG_DATA_HOME="$T/data"

target/release/wallpaprd 2> "$T/daemon.log" &
PID=$!
cleanup() {
    kill "$PID" 2> /dev/null || true
    wait "$PID" 2> /dev/null || true
}
trap cleanup EXIT

W() { target/release/wallpapr "$@"; }
# Sends one JSON request to the daemon and prints the JSON reply.
RAW() {
    python3 -I -c '
import json, socket, sys
s = socket.socket(socket.AF_UNIX)
s.connect(sys.argv[1])
s.sendall((sys.argv[2] + "\n").encode())
data = b""
while not data.endswith(b"\n"):
    chunk = s.recv(65536)
    if not chunk:
        break
    data += chunk
print(data.decode().strip())' "$T/run/wallpapr.sock" "$1"
}
V() { target/release/wallpapr-verify "$@"; }
ok() { echo "ok: $*"; }
fail() {
    echo "FAIL: $*"
    echo "--- daemon log"
    tail -30 "$T/daemon.log"
    exit 1
}

for _ in $(seq 100); do
    [ -S "$T/run/wallpapr.sock" ] && break
    sleep 0.1
done
[ -S "$T/run/wallpapr.sock" ] || fail "the daemon did not start"
ok "daemon started"

W set gtr > /dev/null || fail "set gtr"
sleep 3
W --json status > "$T/status.json"
python3 -I - "$T/status.json" <<'EOF' || fail "status after set"
import json, sys, pathlib
s = json.load(open(sys.argv[1]))["data"]
screens = s["screens"]
assert screens, s
assert all(x["state"] == "showing" for x in screens), screens
# Screens of the same shape (within 1%) share a render; other shapes each
# get their own.
assert None not in [x["instance"] for x in screens], screens
by_shape = []
for x in screens:
    w, h = x["size"]
    for shape, ids in by_shape:
        if abs((w / h) / shape - 1) <= 0.01:
            ids.add(x["instance"])
            break
    else:
        by_shape.append((w / h, {x["instance"]}))
assert all(len(ids) == 1 for _, ids in by_shape), by_shape
assert len({i for _, ids in by_shape for i in ids}) == len(by_shape), by_shape
node = pathlib.Path(s["gpu"]).name
vendor = pathlib.Path(f"/sys/class/drm/{node}/device/vendor").read_text().strip()
assert vendor != "0x10de", f"{node} is the NVIDIA GPU"
print("   ", ", ".join(f"{x['name']} {x['size'][0]}x{x['size'][1]} {x['fps']:.1f} fps" for x in screens), "on", s["gpu"])
EOF
ok "every screen shows GT-R, one render per screen shape, on a non-NVIDIA GPU"

python3 -I -c 'import json,sys; [print(x["name"], x["size"][0], x["size"][1]) for x in json.load(open(sys.argv[1]))["data"]["screens"]]' "$T/status.json" |
    while read -r name w h; do
        W snapshot "$name" "$T/$name.png" > /dev/null || fail "snapshot $name"
        V render gtr --width "$w" --height "$h" --out "$T/$name-ref.png" > /dev/null 2>&1 || fail "offscreen render $name"
        score=$(V score "$T/$name.png" "$T/$name-ref.png")
        case "$score" in
            *pass*) ok "$name snapshot matches the offscreen render ($score)" ;;
            *) fail "$name snapshot differs: $score" ;;
        esac
    done

# The beach draws its own detail: screens of different sizes must each get
# their own render, not a picture shrunk from the biggest one.
W set "$WALLPAPR_TESTDATA/beach" > /dev/null || fail "set beach"
sleep 3
W --json status > "$T/status-beach.json"
python3 -I - "$T/status-beach.json" <<'EOF' || fail "beach renders"
import json, sys
screens = json.load(open(sys.argv[1]))["data"]["screens"]
assert all(x["state"] == "showing" for x in screens), screens
sizes = {}
for x in screens:
    sizes.setdefault(tuple(x["size"]), set()).add(x["instance"])
assert all(len(v) == 1 for v in sizes.values()), sizes
assert len({i for v in sizes.values() for i in v}) == len(sizes), sizes
EOF
ok "the beach gets one render per screen size"
W set gtr > /dev/null || fail "set gtr again"
sleep 2

if ls -l "/proc/$PID/fd" 2> /dev/null | grep -E 'nvidia|renderD129' > /dev/null; then
    fail "the daemon opened an NVIDIA device"
fi
ok "no NVIDIA device open"

W pause > /dev/null || fail "pause"
W --json status | grep -q '"state": "paused: paused by you"' || fail "pause shows in status"
W resume > /dev/null || fail "resume"
sleep 1
W --json status | grep -q '"state": "showing"' || fail "resume shows in status"
ok "pause and resume"

if W set "$T/web" 2> "$T/web.err"; then fail "a web wallpaper was accepted"; fi
grep -q "web wallpapers are not supported yet" "$T/web.err" || fail "the web refusal names its reason: $(cat "$T/web.err")"
W --json status | grep -q '"title": "Nissan GT-R35"' || fail "GT-R kept after the refused set"
ok "unsupported wallpaper refused, GT-R kept"

FIRST=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["data"]["screens"][0]["name"])' "$T/status.json")
W clear --screen "$FIRST" > /dev/null || fail "clear --screen $FIRST"
W --json status | python3 -I -c '
import json, sys
s = {x["name"]: x["state"] for x in json.load(sys.stdin)["data"]["screens"]}
first = sys.argv[1]
assert s.pop(first) == "no wallpaper", s
assert all(v == "showing" for v in s.values()), s' "$FIRST" || fail "clearing one screen leaves the others"
ok "clear one screen ($FIRST) after setting every screen"

# Settings: read, change, read back; the file holds the change.
RAW '{"cmd":"settings"}' > "$T/settings.json"
python3 -I - "$T/settings.json" "$T/set.json" <<'EOF' || fail "settings read"
import json, sys
r = json.load(open(sys.argv[1]))
assert r["ok"] and r["data"]["fps"] == 30 and r["data"]["covered"] == "run", r
s = r["data"]
s["fps"] = 20
s["particle_speed"] = 0.5
json.dump({"cmd": "set_settings", "settings": s}, open(sys.argv[2], "w"))
EOF
RAW "$(cat "$T/set.json")" | grep -q '"ok":true' || fail "set_settings"
RAW '{"cmd":"settings"}' | python3 -I -c '
import json, sys
d = json.load(sys.stdin)["data"]
assert d["fps"] == 20 and d["particle_speed"] == 0.5, d' || fail "settings read back"
grep -q '^fps = 20$' "$T/config/wallpapr/config.toml" || fail "settings saved to the file"
RAW '{"cmd":"set_settings","settings":{"fsp":12}}' | grep -q '"ok":false' || fail "a misspelled setting was accepted"
W --json status | grep -q '"state": "showing"' || fail "still showing after the settings change"
ok "settings round trip"

# One wallpaper's own options: saved, listed in the state, then reset.
GTR=$(W --json status | python3 -I -c '
import json, sys
print(next(sc["wallpaper"] for sc in json.load(sys.stdin)["data"]["screens"] if sc["wallpaper"]))')
RAW "{\"cmd\":\"set_options\",\"wallpaper\":\"$GTR\",\"values\":{\"particle_speed\":0.3,\"effect_sizes\":{\"Smoke cloud\":2.0}}}" | grep -q '"ok":true' || fail "set_options"
grep -q '"particle_speed": 0.3' "$T/state/wallpapr/state.json" || fail "options saved to the state"
grep -q '"Smoke cloud": 2.0' "$T/state/wallpapr/state.json" || fail "effect size saved to the state"
W --json status | grep -q '"state": "showing"' || fail "still showing after set_options"
RAW "{\"cmd\":\"set_options\",\"wallpaper\":\"$GTR\",\"values\":{}}" | grep -q '"ok":true' || fail "reset options"
grep -q 'particle_speed' "$T/state/wallpapr/state.json" && fail "reset options left them in the state"
RAW '{"cmd":"set_options","wallpaper":"/nowhere","values":{"particle_speed":1.0}}' | grep -q '"ok":false' || fail "options for a wallpaper outside the library"
RAW "{\"cmd\":\"save_preset\",\"wallpaper\":\"$GTR\",\"preset\":{\"name\":\"Big smoke\",\"values\":{\"effect_sizes\":{\"Smoke cloud\":2.0}}}}" | grep -q '"ok":true' || fail "save a preset"
grep -q '"Big smoke"' "$T/data/wallpapr/presets.json" || fail "preset saved to the presets file"
RAW "{\"cmd\":\"delete_preset\",\"wallpaper\":\"$GTR\",\"name\":\"big smoke\"}" | grep -q '"ok":true' || fail "delete a preset"
W --json list | python3 -I -c '
import json, sys
assert any(e["screens"] for e in json.load(sys.stdin)["data"])' || fail "list names the screens showing a wallpaper"
ok "per-wallpaper options"

# Stop: with "stop" for both focus rules, every screen stops while a window
# has focus (the focused one's screen by one rule, the others by the other).
# The service must stay responsive and nearly idle while screens are
# stopped, and every screen must come back once the rules say run again.
rules() {
    RAW '{"cmd":"settings"}' | python3 -I -c '
import json, sys
s = json.load(sys.stdin)["data"]
s["focused"] = sys.argv[1]
s["unused_screen"] = sys.argv[1]
print(json.dumps({"cmd": "set_settings", "settings": s}))' "$1"
}
cpu_ticks() { awk '{print $14 + $15}' "/proc/$PID/stat"; }
W set gtr > /dev/null || fail "set gtr on every screen again"
RAW "$(rules stop)" | grep -q '"ok":true' || fail "stop rules saved"
sleep 3
STOPPED=$(W --json status | python3 -I -c '
import json, sys
print(sum(sc["state"].startswith("stopped") for sc in json.load(sys.stdin)["data"]["screens"]))')
if [ "$STOPPED" -eq 0 ]; then
    ok "stop: skipped (no window has focus)"
else
    BEFORE=$(cpu_ticks)
    sleep 3
    USED=$(( $(cpu_ticks) - BEFORE ))
    [ "$USED" -lt 30 ] || fail "the service used $USED CPU ticks in 3 s with $STOPPED screen(s) stopped"
    timeout 2 target/release/wallpapr status > /dev/null || fail "the service stopped answering with screens stopped"
    RAW "$(rules run)" | grep -q '"ok":true' || fail "run rules saved"
    sleep 4
    W --json status | python3 -I -c '
import json, sys
s = {sc["name"]: sc["state"] for sc in json.load(sys.stdin)["data"]["screens"]}
assert all(v == "showing" for v in s.values()), s' || fail "stopped screens came back"
    ok "stop: $STOPPED screen(s) stopped, service idle ($USED ticks in 3 s), all back after"
fi

W clear > /dev/null || fail "clear"
W --json status | grep -q '"state": "no wallpaper"' || fail "clear shows in status"
ok "clear"

W quit > /dev/null || fail "quit"
for _ in $(seq 20); do
    kill -0 "$PID" 2> /dev/null || break
    sleep 0.1
done
kill -0 "$PID" 2> /dev/null && fail "still running 2 s after quit"
[ -e "$T/run/wallpapr.sock" ] && fail "the socket file is left behind"
ok "quit"
rm -rf "$T"
echo "all checks passed"
