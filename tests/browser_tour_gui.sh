#!/usr/bin/env bash
# Russian browser screenshots. Fetch the server list, never join a game.
set -euo pipefail
bin=$(realpath "${1:-target/release/rivive}")
out=$(realpath -m "${2:-target/tour-browser}")
mkdir -p "$out"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS DBUS_SYSTEM_BUS_ADDRESS SESSION_MANAGER
for var in "${!XDG_@}"; do unset "$var"; done
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" \
    XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/share" XDG_STATE_HOME="$work/state" \
    XDG_CONFIG_DIRS="$work/config" XDG_DATA_DIRS="$work/data" XDG_SESSION_TYPE=x11 \
    ALSA_CONFIG_PATH="$work/alsa.conf"
cd "$work"
mkdir -p cfg/rivive
echo 'pcm.!default { type null }' >alsa.conf
echo '{"ru":true,"cl_menu_map":"","br_max_requests":0}' >cfg/rivive/settings.json
xvfb-run -n 235 -s '-screen 0 1280x800x24 -nolisten tcp' bash -seu -- "$bin" "$out" <<'GUI'
bin=$1
out=$2
"$bin" --name Runner >"$out/browser.log" 2>&1 &
game=$!
trap 'kill "$game" 2>/dev/null || true; wait "$game" || true' EXIT
win=$(timeout 60 xdotool search --sync --onlyvisible --name Rivive | head -1)
xdotool windowfocus "$win" windowmove "$win" 0 0
sleep 3
shot() {
    sleep .6
    import -window "$win" "$out/$1.png"
}
click() {
    xdotool mousemove --window "$win" "$2" "$3" sleep .15 click "${4:-1}"
    shot "$1"
}
input() {
    xdotool type --delay 35 "$2"
    shot "$1"
}
key() {
    xdotool key "$2"
    shot "$1"
}
shot start
key loading p
sleep 6
shot internet
click game-type 1200 405
input game-type-long DDRaceNetwork
click reset 1100 755
click friends 1200 200
click missing-name 1100 750
click name 1140 695
input name-edited TourRunner
click added 1100 750
click offline 1020 347
click confirm 1229 375
click cancel 1040 593
click remove 800 595
click removed 845 595
key back Escape
click players 1110 200
click scroll 1110 484 5
key details F6
click close-details 1040 83
click filters 1020 200
key advanced Tab
input search Tutorial
click apply 1000 703
click reset-search 1100 755
click regions 1100 575
click europe 325 650
click region 590 240
click mode 880 240
click reset-regions 810 80
click close-regions 1040 80
click types 1180 602
click type 1050 640
click reset-type 1050 640 2
click countries 1050 604
click country 1020 640
click reset-country 1020 640 2
click flag 1205 470
input flag-search ru
click select 980 700
click reset-flag 1100 755
click favorites 320 30
click lan 220 30
sleep 3
shot lan-ready
click internet-again 120 30
GUI
