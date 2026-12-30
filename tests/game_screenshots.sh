#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
bin=$(realpath "${1:-target/release/rivive}")
server=$(realpath "${DDNET_SERVER:-../local-server/DDNet-Server}")
out=$(realpath -m "${2:-target/tour-game}")
mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work"/{cfg/rivive,data/rivive/demos,cache,state,run,config-dirs,data-dirs}
chmod 700 "$work/run"
cp tests/fixtures/ddnet7_81a2cb137.demo "$work/data/rivive/demos/Тренировка.demo"
cp tests/fixtures/Tutorial.map "$work/data/rivive/demos/"
cp tests/gui_ready.sh "$work/"
cd "$work"
echo '{"ru":true,"cl_menu_map":"","ui_page":7}' >cfg/rivive/settings.json
echo 'pcm.!default { type null }' >alsa.conf
env -i PATH="$PATH" HOME="$work" XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/cfg" \
    XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state" \
    XDG_CONFIG_DIRS="$work/config-dirs" XDG_DATA_DIRS="$work/data-dirs:/usr/share" \
    ALSA_CONFIG_PATH="$work/alsa.conf" LC_ALL=C LIBGL_ALWAYS_SOFTWARE=1 LP_NUM_THREADS=3 RIVIVE_BACKEND=gles \
    xvfb-run -n "${XVFB_SERVER:-236}" -s '-screen 0 1280x800x24 -noreset -nolisten tcp' bash -seu -- "$bin" "$server" "$out" <<'GUI'
out=$3
source gui_ready.sh
port=$(python3 -c 'import socket;s=socket.socket(type=socket.SOCK_DGRAM);s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
"$2" 'sv_register 0' 'bindaddr 127.0.0.1' "sv_port $port" 'sv_map Tutorial' 'sv_motd ""' >"$out/server.log" 2>&1 &
srv=$!
trap 'kill "$srv" ${game:-} 2>/dev/null || true; wait || true' EXIT
start() {
    "$@" --name Runner >"$out/client-$#.log" 2>&1 &
    game=$!
    win=$(timeout 20 xdotool search --sync --onlyvisible --name Rivive | head -1)
    xdotool windowfocus "$win" windowmove "$win" 0 0
    wait_for_frame "$win" "$game"
    sleep 1
}
press() { xdotool key "$1"; sleep .4; }
shot() { sleep .5; magick import -window "$win" "$out/$1.png"; }
visit() {
    menu_click "$2" "${4:-29}" "${3:-1}"
    menu_move 3 400
    shot "$1"
}
sleep 1
kill -0 "$srv"
start "$1" "127.0.0.1:$port"
for attempt in {1..100}; do
    if grep -q 'entered the game' "$out/server.log"; then break; fi
    kill -0 "$game"
    sleep .1
done
grep -q 'entered the game' "$out/server.log"
shot hud
# DDNet caps viewport height at floor(4 * width / 5), anchored at the top.
xdotool windowsize --sync "$win" 641 780
shot narrow
test "$(magick "$out/narrow.png" -crop 641x268+0+512 -format '%[fx:maxima]' info:)" = 0
test "$(magick "$out/narrow.png" -crop 641x1+0+511 -format '%[fx:maxima>0]' info:)" = 1
xdotool windowsize --sync "$win" 1280 800
shot restored
test "$(magick "$out/restored.png" -crop 1280x1+0+799 -format '%[fx:maxima>0]' info:)" = 1
# DDNet's race defaults use equals for spectate_next.
press F1
xdotool type --delay 25 "bind equals +statboard"
press Return
press F1
for pair in Tab:scoreboard equal:stats e:emotes; do
    xdotool keydown "${pair%:*}"
    shot "${pair#*:}"
    xdotool keyup "${pair%:*}"
    sleep .4
done
for pair in t:chat y:team-chat i:converse slash:chat-command F1:local-console F2:remote-console ctrl+F1:controls F9:volume g:ghost-menu; do
    press "${pair%:*}"
    shot "${pair#*:}"
    press Escape
done
press ctrl+F9
shot hud-options
press F3
shot hud-nameplates
press Escape
press v
shot vote-menu
visit vote-menu-players 650 1 85
press Escape
press ctrl+shift+d
shot debug
press ctrl+shift+g
shot graphs
press ctrl+shift+g
press ctrl+shift+d
press F1
for item in tile quad cluster; do
    xdotool type --delay 25 "dbg_render_${item}_clips 1"
    press Return
    press F1
    shot "clips-$item"
    press F1
    xdotool type --delay 25 "dbg_render_${item}_clips 0"
    press Return
done
press F1
press Escape
visit game 75
visit players 194
visit server 330
visit servers 470
visit ghosts 608
visit vote 738
visit vote-kick 650 1 85
visit vote-spectate 1050 1 85
menu_click 1187 29
visit player 1180 1 238
press F7
shot dummy
press F7
visit tee 1180 1 286
visit appearance 1180 1 334
visit bindings 1180 1 382
visit graphics 1180 1 430
visit sound 1180 1 478
visit ddnet 1180 1 526
press Escape
shot from-settings
press Escape
shot reopened-settings
visit return 75
menu_click 330 75
sleep 1
press Escape
shot paused
kill "$game"
wait "$game" || true
start "$1"
press d
shot library
press F6
shot details
press Escape
press F2
shot rename
press Escape
press Delete
shot delete
press Escape
press F4
shot export
press F2
xdotool type --delay 35 Clip
mkdir -p data/rivive/videos
echo original >data/rivive/videos/Clip.mp4
press Return
shot export-exists
grep -qx original data/rivive/videos/Clip.mp4
press Escape
mkdir -p data/rivive/demos/Архив
press F5
press Home
press F2
shot rename-folder
press Escape
press Delete
shot delete-folder
press Escape
press Return
shot folder
kill "$game"
wait "$game" || true
start "$1" --play "$PWD/data/rivive/demos/Тренировка.demo" --maps "$PWD/data/rivive/demos"
press period
press Escape
shot playback
press Home
visit clip-start 660 1 753
press End
visit clip-end 693 1 753
press 5
visit clip-dialog 727 1 753
press Escape
GUI
