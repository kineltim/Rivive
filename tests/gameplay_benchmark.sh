#!/usr/bin/env bash
# Compare one or two prebuilt clients in motion on Tutorial. All keyboard
# events stay inside a new Gamescope session with a disposable X11 display.
set -euo pipefail
ulimit -c 0
cd "$(dirname "$0")/.."
if (($# > 2)); then
    echo "Usage: bash $0 [client [other-client]]" >&2
    exit 2
fi
clients=("$(realpath "${1:-./rivive}")")
if (($# == 2)); then clients+=("$(realpath "$2")"); fi
server=$(realpath "${DDNET_SERVER:-../local-server/DDNet-Server}")
test -x "$server"
for binary in "${clients[@]}"; do test -x "$binary"; done
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
width=1920 height=1080 rate=3000 fullscreen=0
if [[ ${RIVIVE_BENCH_ULTRAWIDE:-0} == 1 ]]; then
    width=3440 height=1440 rate=144 fullscreen=2
fi
echo "Gamescope ${width}x${height} ${rate} Hz, gfx_fullscreen $fullscreen"

run() (
    mkdir "$work/$1"
    cd "$work/$1"
    mkdir -p cfg/rivive cache data
    trap 'tail -n 10 display.log server.log game.log >&2 || true' ERR
    if ((fullscreen)); then
        printf '%s\n' '{"gfx_fullscreen":2,"cl_default_zoom":6,"gfx_high_detail":1,"gfx_gl_texture_lod_bias":-500,"gfx_vsync":0,"gfx_refresh_rate":0,"cl_refresh_rate":0}' >cfg/rivive/settings.json
    else
        printf '%s\n' '{"gfx_screen_width":1920,"gfx_screen_height":1080,"gfx_fullscreen":0,"gfx_vsync":0,"gfx_refresh_rate":0,"cl_refresh_rate":0}' >cfg/rivive/settings.json
    fi
    printf '%s\n' 'gfx_vsync 0; gfx_refresh_rate 0; cl_refresh_rate 0; benchmark_quit 18 timings.txt' >cfg/rivive/go.cfg
    env -i HOME="$PWD" PATH="$PATH" XDG_RUNTIME_DIR="$PWD" XDG_CONFIG_HOME="$PWD/cfg" \
        XDG_DATA_HOME="$PWD/data" XDG_CACHE_HOME="$PWD/cache" LC_ALL=C \
        RIVIVE_BACKEND=Vulkan RIVIVE_REQUIRE_BACKEND=1 \
        timeout -k 3 55 gamescope --backend headless -W "$width" -H "$height" -w "$width" -h "$height" -r "$rate" \
        -- bash -seu -- "$2" "$server" "$width" "$height" "$fullscreen" >display.log 2>&1 <<'GUI'
unset WAYLAND_DISPLAY WAYLAND_SOCKET
test -n "$DISPLAY"
port=$(python3 -c 'import socket; s=socket.socket(type=socket.SOCK_DGRAM); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
"$2" 'sv_register 0' 'bindaddr 127.0.0.1' "sv_port $port" 'sv_map Tutorial' 'sv_motd ""' >server.log 2>&1 &
srv=$!
trap 'kill "$srv" ${game:-} 2>/dev/null || true; wait || true' EXIT
"$1" "127.0.0.1:$port" --maps "$(dirname "$2")/data/maps" --name Runner --no-http --no-cache --mute >game.log 2>&1 &
game=$!
win=$(timeout 15 xdotool search --sync --onlyvisible --pid "$game" --name 'Rivive - DDNet Rust' | head -1)
test -n "$win"
xdotool windowfocus "$win"
if (($5 == 0)); then xdotool windowsize "$win" "$3" "$4"; fi
for _ in {1..120}; do
    if grep -Fq "'Runner' entered" server.log; then break; fi
    sleep .1
done
grep -Fq "'Runner' entered" server.log
sleep 1
xdotool key F1
sleep .5
xdotool type --delay 35 'exec go.cfg'
xdotool key Return
sleep .25
xdotool key F1
xdotool getwindowgeometry "$win" | grep -Fq "Geometry: ${3}x${4}"
if (($5)); then xprop -id "$win" _NET_WM_STATE | grep -q _NET_WM_STATE_FULLSCREEN; fi
xdotool keydown d
sleep 1.65
for _ in {1..8}; do
    xdotool keydown space
    sleep .30
    xdotool keyup space keyup d keydown a
    sleep .80
    xdotool keyup a keydown d
    sleep .80
done
xdotool keyup d
wait "$game"
unset game
touch passed
GUI
    test -f passed
    grep -m1 'Rivive Vulkan:' game.log
    grep 'Rivive presentation:' game.log | tail -1
    for opt in gfx_vsync gfx_refresh_rate cl_refresh_rate; do
        grep -Eq " $opt +0$" game.log
    done
    grep -Eq 'benchmark_quit +18 s' game.log
    python3 - "$1" <<'PY' | tee -a "$work/log"
import statistics as stats, sys
elapsed = 0
frames = []
with open("timings.txt") as f:
    for line in f:
        dt = int(line.split()[1])
        if dt <= 0:
            sys.exit("Invalid frame interval")
        elapsed += dt
        if elapsed > 2_000_000:
            frames.append(dt)
if not 17_900_000 <= elapsed <= 18_100_000:
    sys.exit("Incomplete benchmark")
q = stats.quantiles(frames, n=100)
print(sys.argv[1], 1e6 / stats.mean(frames), q[94] / 1000, q[98] / 1000)
PY
)

umask 077
for n in {1..6}; do
    for ((i=0; i<${#clients[@]}; i++)); do
        idx=$((n % 2 == 1 ? i : ${#clients[@]} - 1 - i))
        run "$idx-$n" "${clients[idx]}"
    done
done
python3 - "$work/log" "${clients[@]}" <<'PY'
import statistics as stats, sys
with open(sys.argv[1]) as f:
    lines = f.readlines()
for i, path in enumerate(sys.argv[2:]):
    rows = [list(map(float, s.split()[1:])) for s in lines if s.startswith(f"{i}-")]
    if len(rows) != 6:
        sys.exit("Expected six runs per client")
    fps, p95, p99 = map(stats.median, zip(*rows))
    print(f"{path}: median {fps:.1f} FPS, p95 {p95:.3f} ms, p99 {p99:.3f} ms")
PY
