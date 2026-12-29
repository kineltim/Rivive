#!/usr/bin/env bash
# Run only a private copy of the binary, on a dedicated X server and profile.
set -euo pipefail
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
binary=$(realpath "${1:?pass a private copy of rivive}")
gui_ready=$(realpath "$(dirname "$0")/gui_ready.sh")
server=$(realpath "${DDNET_SERVER:?set DDNET_SERVER}")
test -x "$binary" && test -x "$server"
work=$(mktemp -d "$(dirname "$binary")/.editor-tabs.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
mkdir -p data/rivive/maps runtime tmp
chmod 700 runtime
printf 'pcm.!default { type null }\n' >alsa.conf
env -i PATH="$PATH" DDNET_SERVER="$server" HOME="$work" TMPDIR="$work/tmp" \
    XDG_RUNTIME_DIR="$work/runtime" XDG_CONFIG_HOME="$work/cfg" XDG_CACHE_HOME="$work/cache" \
    XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state" XDG_DATA_DIRS="$work/share" XDG_CONFIG_DIRS="$work/etc" \
    ALSA_CONFIG_PATH="$work/alsa.conf" RIVIVE_BACKEND=gles LIBGL_ALWAYS_SOFTWARE=1 LP_NUM_THREADS=3 \
    xvfb-run -n 262 -s '-screen 0 1440x900x24 -noreset -nolisten tcp' timeout -k 3s 100s bash -seu -- "$binary" "$gui_ready" <<'GUI'
set -o pipefail
source "$2"
"$1" --name Runner --mute >game.log 2>&1 &
game=$!
cleanup() {
    if [[ $? != 0 ]]; then tail -50 game.log; tail -50 server.log 2>/dev/null || true; fi
    if kill -0 "$game" 2>/dev/null; then
        pkill -P "$game" -x DDNet-Server 2>/dev/null || true
        kill "$game" 2>/dev/null || true
    fi
    if [[ -n ${host:-} ]]; then kill "$host" 2>/dev/null || true; fi
}
trap cleanup EXIT
trap 'echo "Failed at GUI line $LINENO: $BASH_COMMAND" >&2' ERR
for attempt in {1..120}; do
    win=$(xdotool search --onlyvisible --name 'Rivive - DDNet Rust' | head -1 || true)
    [[ -n $win ]] && break
    sleep .1
done
test -n "$win"
xdotool windowfocus "$win"
wait_for_frame "$win" "$game"
sleep .5
press() { xdotool key "$1"; sleep .28; }
click() { menu_click "$@"; }
console() { xdotool type --delay 32 -- "$1"; press Return; }
alpha=data/rivive/maps/alpha.map
beta=data/rivive/maps/beta.map
press F1
console 'editor_new alpha 36 16'
press ctrl+s
cp "$alpha" original.map
click 524 424
press ctrl+n
console beta
click 599 424
press ctrl+F4
press Escape
press ctrl+Tab
press ctrl+s
! cmp -s original.map "$alpha" || exit 1
cp "$alpha" painted.map
press ctrl+shift+Tab
press ctrl+s
! cmp -s "$alpha" "$beta" || exit 1
press ctrl+z
press ctrl+s
cmp original.map "$beta"
press ctrl+F4
press ctrl+z
press ctrl+s
cmp original.map "$alpha"
press ctrl+y
press ctrl+o
xdotool type --delay 35 -- beta
sleep .7
press Return
click 390 12
press ctrl+s
cmp painted.map "$alpha"
press shift+F5
xdotool type --delay 35 -- beta
sleep .7
press Return
sleep 3
press F1
console status
console dump_local_console
grep -hE '^Online +.*beta +Runner' data/rivive/dumps/local_*.txt
console disconnect
click 665 424
press F5
sleep 3
press F1
console status
console dump_local_console
grep -hE '^Online +.*RiviveTest +Runner' data/rivive/dumps/local_*.txt
console disconnect
press ctrl+s
! cmp -s painted.map "$alpha" || exit 1
press Escape
port=$(python3 -c 'import socket; s=socket.socket(type=socket.SOCK_DGRAM); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
cat >data/rivive/storage.cfg <<'CFG'
add_path $CURRENTDIR
add_path $DATADIR
CFG
cat >data/rivive/autoexec_server.cfg <<CFG
sv_register 0
bindaddr 127.0.0.1
sv_sixup 0
sv_map alpha
sv_port $port
sv_test_cmds 1
sv_rcon_password private
CFG
(cd data/rivive && exec "$DDNET_SERVER") >server.log 2>&1 &
host=$!
sleep 1
press F1
console "connect 127.0.0.1:$port"
sleep 2
console 'rcon_auth private'
sleep .6
console 'ed_auto_map_reload 0'
console 'editor alpha'
# A separate document comes from the live server, even when the editor
# already has a tab for the local source file with the same name.
click 38 12
click 90 84
press ctrl+s
cmp "$alpha" data/rivive/maps/alpha_edit.map
click 38 12
click 90 228
press ctrl+shift+l
press ctrl+s
cmp "$alpha" data/rivive/maps/alpha_edit1.map
press ctrl+F4
# Closing the last tab selects its left neighbour (beta). Edit alpha again.
click 390 12
click 730 424
press ctrl+s
cp "$alpha" offline.map
press F1
console 'ed_auto_map_reload 1'
press F1
click 770 424
press ctrl+s
! cmp -s offline.map "$alpha" || exit 1
sleep 2
press Escape
press ctrl+shift+e
press ctrl+Tab
click 715 424
press ctrl+F4
press Return
press ctrl+shift+e
press F1
console status
console dump_local_console
grep -hE "^Online +127.0.0.1:$port +alpha +Runner" data/rivive/dumps/local_*.txt
test "$(grep -c "rcon='hot_reload'" server.log)" = 1
test "$(grep -c 'player has entered the game' server.log)" = 2
test "$(sed -n 's/^.*player has entered the game\. //p' server.log | sort -u | wc -l)" = 1
if grep -q 'client dropped' server.log; then exit 1; fi
console 'cl_editor 1'
click 820 424
press F1
console disconnect
press F1
press Escape
press F1
console quit
kill -0 "$game"
press ctrl+s
press Escape
press F1
console quit
wait "$game"
GUI
