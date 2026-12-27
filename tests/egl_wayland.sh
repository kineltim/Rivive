#!/usr/bin/env bash
# Validate actual EGL presentation against an isolated 30 Hz Wayland output.
# A software renderer may be too slow to exceed 30 FPS, so check the frame
# callbacks as well as printing throughput.
set -euo pipefail
cd "$(dirname "$0")/.."
bin=$(realpath "${1:-./rivive}")
maps=$PWD/tests/fixtures
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
unset DISPLAY WAYLAND_SOCKET WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER RIVIVE_BACKEND
export XDG_RUNTIME_DIR="$work" HOME="$work" XDG_CONFIG_HOME="$work/cfg" \
    XDG_DATA_HOME="$work/share" XDG_CACHE_HOME="$work/cache"
cd "$work"
mkdir -p cfg/rivive
for api in OpenGL 'OpenGL ES'; do
    for vsync in 1 0; do
        printf '{"gfx_backend":"%s","gfx_vsync":%s,"gfx_refresh_rate":0,"cl_refresh_rate":0,"cl_refresh_rate_inactive":0,"gfx_fullscreen":2}\n' \
            "$api" "$vsync" >cfg/rivive/settings.json
        timeout 20 weston -B headless --renderer="${WESTON_RENDERER:-gl}" --refresh-rate=30000 \
            --shell=kiosk-shell.so --width=640 --height=360 --no-config -S test-wl --log="$work/weston.log" \
            -- env WAYLAND_DEBUG=client timeout 6 "$bin" --mute --maps "$maps" \
            --play "$maps/ddnet7_81a2cb137.demo" >client.log 2>&1 || {
                status=$?
                if [[ $status != 124 ]]; then tail client.log weston.log; exit "$status"; fi
            }
        grep -F "Rivive $api:" client.log
        mode=Immediate
        if [[ $vsync == 1 ]]; then mode=Fifo; fi
        grep -F "Rivive presentation: $mode," client.log
        python3 - "$vsync" <<'PY'
import re, sys
log = open("client.log").read()
commits = re.findall(r'wl_surface[#@](\d+)\.commit\(', log)
assert len(commits) > 30, "no sustained presentation"
surface = max(set(commits), key=commits.count)
callbacks = len(re.findall(r'wl_surface[#@]' + surface + r'\.frame\(', log))
print(f"{commits.count(surface)} submitted frames, {callbacks} frame callbacks")
assert (callbacks > 0) == bool(int(sys.argv[1])), "unexpected vsync pacing"
PY
    done
done
