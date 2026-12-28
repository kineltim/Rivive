#!/usr/bin/env bash
# Start Tutorial from the empty LAN page, disconnect and rejoin the same server.
# Usage: tests/lan_local_gui.sh [binary] [screenshot-prefix]
set -euo pipefail
cd "$(dirname "$0")/.."
binary=$(realpath "${1:-./rivive}")
DDNET_SERVER=$(realpath "${DDNET_SERVER:-../local-server/DDNet-Server}")
export DDNET_SERVER gui_ready="$PWD/tests/gui_ready.sh"
test -x "$binary" && test -x "$DDNET_SERVER" || exit 1
capture=
if test -n "${2:-}"; then capture=$(realpath -m "$2"); fi
export capture

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
unset DISPLAY XAUTHORITY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
for var in "${!XDG_@}"; do unset "$var"; done
export HOME="$work" TMPDIR="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg"
export XDG_DATA_HOME="$work/data" XDG_CACHE_HOME="$work/cache" LC_ALL=C ALSA_CONFIG_PATH="$work/alsa.conf"
printf 'pcm.!default { type null }\n' >"$ALSA_CONFIG_PATH"
mkdir -p "$XDG_CONFIG_HOME/rivive"
printf '{"cl_refresh_rate":60,"ui_page":7,"br_max_requests":0}\n' >"$XDG_CONFIG_HOME/rivive/settings.json"

network=()
if unshare -Urn ip link set lo up 2>/dev/null; then
    network=(unshare -Urn sh -ec 'ip link set lo up; exec "$@"' sh)
else
    echo 'Network namespaces unavailable, using the host loopback interface' >&2
fi
timeout -k 3s 75s "${network[@]}" xvfb-run -n "${XVFB_SERVER:-317}" \
    -s '-screen 0 1440x900x24 -noreset -nolisten tcp' bash -seu -- "$binary" <<'GUI'
# Some xvfb-run versions still run the command if the display was occupied.
pgrep -P "$PPID" -x Xvfb >/dev/null
source "$gui_ready"
setsid "$1" --mute --bindaddr 127.0.0.1 --no-cache --no-http >game.log 2>&1 &
game=$!
cleanup() {
    # On failure the client may still own a DDNet-Server child.
    kill -- "-$game" 2>/dev/null || true
    wait "$game" 2>/dev/null || true
    tail -30 game.log >&2
}
trap cleanup EXIT
trap 'exit 1' TERM INT HUP
for attempt in {1..100}; do
    win=$(xdotool search --onlyvisible --name 'Rivive - DDNet Rust' | head -1)
    if test -n "$win"; then break; fi
    sleep .1
done
test -n "$win"
xdotool windowfocus "$win" windowmove "$win" 0 0 windowsize "$win" 1280 800
wait_for_frame "$win" "$game"
press() { xdotool key "$1"; sleep .32; }
console() { xdotool type --delay 25 -- "$1"; press Return; }
snap() {
    if test -n "$capture"; then magick import -window "$win" "${capture%.png}-$1.png"; fi
}
status_dump() {
    # A previous Online line must never satisfy the next check.
    rm -f data/rivive/dumps/local_*.txt
    console clear
    console status
    console net_stats
    console dump_local_console
    cat data/rivive/dumps/local_*.txt >status.txt
}
join() {
    press p
    sleep 1.4
    snap "$1"
    menu_click 500 395
    sleep 2
    press F1
    for attempt in {1..5}; do
        status_dump
        if grep -E '^Online +127[.]0[.]0[.]1:[1-9][0-9]* +Tutorial +' status.txt; then
            endpoint=$(awk '/^Online / {print $2}' status.txt)
            return 0
        fi
    done
    cat status.txt >&2
    return 1
}

sleep 1
join start
first=$endpoint
server=$(pgrep -P "$game" -x DDNet-Server)
console disconnect
status_dump
grep -Fx 'Disconnected' status.txt
press F1
kill -0 "$server"
join rejoin
test "$endpoint" = "$first"
test "$(pgrep -P "$game" -x DDNet-Server)" = "$server"
client_port=$(awk '/^UDP main / {print $3}' status.txt)
test -n "$client_port"
press F1
press Escape
menu_click 470 29
menu_click 160 60
sleep 1.4
snap pause
menu_click 500 416
snap confirm
press Escape
snap cancelled
# Close the pause menu before entering commands in F1.
press Escape
press F1
status_dump
grep -F "Online   $first   Tutorial" status.txt
test "$(awk '/^UDP main / {print $3}' status.txt)" = "$client_port"
press F1
press Escape
menu_click 470 29
menu_click 160 60
menu_click 500 416
press Return
sleep 2
press F1
status_dump
grep -F "Online   $first   Tutorial" status.txt
new_port=$(awk '/^UDP main / {print $3}' status.txt)
test -n "$new_port"
test "$client_port" != "$new_port"
test "$(pgrep -P "$game" -x DDNet-Server)" = "$server"
console exit
wait "$game"
if kill -0 "$server" 2>/dev/null; then
    echo 'Local server still running after client exit' >&2
    exit 1
fi
trap - EXIT
GUI
