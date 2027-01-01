#!/usr/bin/env bash
# Two launches, a disposable DDNet profile and a mapless 0.7 recording.
set -euo pipefail
cd "$(dirname "$0")/.."
binary=$(realpath "${1:-./rivive}")
export gui_ready="$PWD/tests/gui_ready.sh"
export fixture="$PWD/tests/fixtures/ddnet7_81a2cb137.demo"
map="$PWD/tests/fixtures/Tutorial.map"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
for var in "${!XDG_@}"; do unset "$var"; done
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" XDG_DATA_HOME="$work/data"
export XDG_CACHE_HOME="$work/cache" LC_ALL=C ALSA_CONFIG_PATH="$work/alsa.conf"
printf 'pcm.!default { type null }\n' >"$ALSA_CONFIG_PATH"
mkdir -p data/ddnet/{demos/auto/race,downloadedmaps,presets,skins} data/rivive/demos
cp "$fixture" data/ddnet/demos/auto/race/Solo.demo
cp "$fixture" data/ddnet/demos/Twin.demo
cp "$fixture" data/ddnet/presets/Ignore.DEMO
printf 'Rivive' >data/rivive/demos/Twin.demo
printf 'local' >data/rivive/ddnet-saves.txt
printf 'source' >data/ddnet/ddnet-saves.txt
printf 'player_name "Wrong"\n' >data/ddnet/presets/other.cfg
printf 'snd_volume 5\n' >data/ddnet/autoexec.cfg
printf 'snd_volume 42; exec presets/other.cfg; quit\n' >data/ddnet/autoexec_client.cfg
sha=$(sha256sum "$map" | cut -d' ' -f1)
cp "$map" "data/ddnet/downloadedmaps/Tutorial_$sha.map"
cat >data/ddnet/settings_ddnet.cfg <<'PROFILE'
player_name "Profile"
dummy_name "Buddy"
player_country 643
ui_server_address "127.0.0.1:8317"
gfx_fullscreen 0
cl_show_welcome 0
cl_skip_start_menu 0
cl_auto_demo_record 0
cl_auto_race_record 0
cl_video_recorder_fps 1
cl_video_preset 0
cl_video_sound_enable 0
cl_antiping 1
cl_antiping_players 2
inp_mousesens 321
br_indicate_finished 0
add_friend "Alice" "One"
add_favorite 127.0.0.1:8303
unbindall
bind a "+left"
bind w "+toggle cl_dummy_hammer 1 0"
bind space "+jump"
bind f10 "screenshot"
quit
PROFILE
find data/ddnet -type f -print0 | sort -z | xargs -0 sha256sum >source.sha
timeout -k 3s 115s xvfb-run -a -n "${XVFB_SERVER:-486}" -s '-screen 0 1440x900x24 -noreset -nolisten tcp' bash -seu -- "$binary" <<'GUI'
source "$gui_ready"
start() {
    "$1" --no-http >game.log 2>&1 &
    game=$!
    trap 'kill "$game" 2>/dev/null || true; cat game.log' EXIT
    win=$(xdotool search --sync --onlyvisible --name 'Rivive - DDNet Rust' |head -1)
    xdotool windowfocus "$win"
    wait_for_frame "$win" "$game"
    sleep .6
}
press() { xdotool key "$1"; sleep .3; }
console() { xdotool type --delay 25 -- "$1"; press Return; }
wait_for_log() {
    for _ in {1..100}; do
        grep -Fq -- "$1" game.log && return 0
        kill -0 "$game" || return 1
        sleep .1
    done
    echo "Missing client output: $1" >&2
    return 1
}
stop() { console exit; wait "$game"; trap - EXIT; }
start "$1"
cmp data/ddnet/settings_ddnet.cfg cfg/rivive/settings_ddnet.cfg
cmp data/ddnet/presets/other.cfg cfg/rivive/presets/other.cfg
test "$(cat data/rivive/ddnet-saves.txt)" = local
cmp data/ddnet/ddnet-saves.txt data/rivive/ddnet-original/ddnet-saves.txt
test ! -e data/rivive/demos/auto/race/Solo.demo
test ! -e data/rivive/presets/Ignore.DEMO
test ! -e cfg/rivive/presets/Ignore.DEMO
press d
sleep .7
# The two Twin entries sort together. Rivive wins ties. The last row is
# DDNet's valid recording. File actions must leave the library open.
press End
sleep .5
press F2
press Delete
if test "${DDNET_VIDEO_CHECK:-0}" = 1; then
    press F4
    press Left
    press Left
    press F2
    xdotool type --delay 35 External
    press Return
    for attempt in {1..200}; do
        test ! -s data/rivive/videos/External.mp4 || break
        sleep .2
    done
    ffprobe -v error -select_streams v -show_entries stream=width,height -of csv=p=0 data/rivive/videos/External.mp4 | grep -Fx 640,360
    press Escape
fi
press Return
# Loading the map and shaders can span several input events on software
# renderers. Only open F1 once the imported F10 binding has saved a frame.
wait_for_log 'NativeSeven: Native seven chat'
press F10
wait_for_log 'Screenshot  '
test -s data/rivive/screenshots/*.png
press F1
console demo_status
console disconnect
console ui_server_address
console 'demos auto/race'
console 'play auto/race/Solo'
console 'demo_clip 0 1 ImportedClip'
console disconnect
console 'play ddnet:Twin'
console dump_local_console
wait_for_log '/dumps/local_'
grep -hE '^demo [0-9].*/6[.]96 s' data/rivive/dumps/local_*.txt
grep -hF 'ui_server_address  127.0.0.1:8317' data/rivive/dumps/local_*.txt
grep -hF 'ddnet:auto/race/Solo.demo' data/rivive/dumps/local_*.txt
grep -hF 'ddnet/demos/Twin.demo' data/rivive/dumps/local_*.txt
test -s data/rivive/demos/ImportedClip.demo
console 'snd_volume 19'
stop
sha256sum -c source.sha
test "$(cat data/rivive/demos/Twin.demo)" = Rivive
python3 - <<'PY'
import json
p=json.load(open("cfg/rivive/settings.json"))
assert "ui_server_address" not in p
assert p["ddnet_settings_imported"] and p["name"]=="Profile" and p["dummy_name"]=="Buddy"
assert p["country"]==643 and p["sensitivity"]==3.21 and p["cl_antiping_players"]==2
assert p["binds"]["w"]=="+toggle cl_dummy_hammer 1 0" and p["binds"]["d"]==""
assert p["friends"]==[["Alice","One"]] and p["favorites"]==["127.0.0.1:8303"]
assert p["snd_volume"]==19
PY
rm cfg/rivive/presets/other.cfg
# Simulate a map downloaded by DDNet only after the one-time import.
rm data/rivive/downloadedmaps/Tutorial_*.map
mkdir -p data/rivive/maps7
printf 'wrong map' >data/rivive/maps7/Tutorial.map
cp "$fixture" data/rivive/demos/Twin.demo
printf 'player_name "Changed"\nsnd_volume 9\n' >data/ddnet/settings_ddnet.cfg
cp "$fixture" data/ddnet/demos/Recent.demo
start "$1"
press F1
console 'play Twin'
console disconnect
console 'play Recent'
console dump_local_console
wait_for_log '/dumps/local_'
grep -hF 'rivive/demos/Twin.demo' data/rivive/dumps/local_*.txt
grep -hF 'ddnet/demos/Recent.demo' data/rivive/dumps/local_*.txt
stop
test ! -e cfg/rivive/presets/other.cfg
test -z "$(find data/rivive/downloadedmaps -type f -print -quit)"
test "$(cat data/rivive/maps7/Tutorial.map)" = 'wrong map'
test ! -e data/rivive/demos/Recent.demo
python3 - <<'PY'
import json
p=json.load(open("cfg/rivive/settings.json"))
assert p["name"]=="Profile" and p["snd_volume"]==19
assert p["binds"]["w"]=="+toggle cl_dummy_hammer 1 0"
assert p["binds"]["f10"]=="screenshot"
PY
GUI
