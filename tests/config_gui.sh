#!/usr/bin/env bash
# End-to-end test of the shipped Vulkan executable. Every input event goes to
# a private virtual X display. Never reuse DISPLAY or the user's preferences.
set -euo pipefail
cd "$(dirname "$0")/.."
binary=$(realpath "${1:-./rivive}")
export gui_ready="$PWD/tests/gui_ready.sh"
export DDNET_SERVER="$(realpath "${DDNET_SERVER:-../local-server/DDNet-Server}")"
test -x "$binary" && test -x "$DDNET_SERVER" || exit 1
if test -n "${2:-}"; then export capture="$(realpath -m "$2")"; fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" XDG_DATA_HOME="$work/data"
export XDG_CACHE_HOME="$work/cache" LC_ALL=C ALSA_CONFIG_PATH="$work/alsa.conf"
printf 'pcm.!default { type null }\n' >"$ALSA_CONFIG_PATH"
mkdir -p cfg/rivive/presets data/ddnet
# A saved Rivive layout must keep its occupied keys during the first import
# and the subsequent manual sync. Only `replace` overrides those keys.
printf '{"binds":{}}\n' >cfg/rivive/settings.json
cat >data/ddnet/settings_ddnet.cfg <<'PROFILE'
bind shift+ctrl+j "+jump"
bind j "+show_chat; chat all /c "
bind l "+show_chat; chat all /"
bind w "+toggle cl_dummy_hammer 1 0"
bind mousewheelleft "toggle snd_chat_volume 41 42"
bind mousewheelright "toggle snd_game_volume 24 25"
bind mouse6 "snd_volume 31"
bind mouse7 "snd_ambient_volume 32"
bind mouse8 "snd_game_volume 33"
bind mouse9 "snd_chat_volume 43"
bind a "kill"
cl_assets_entities "comfort"
cl_asset_game "game_06"
quit
PROFILE
cat >cfg/rivive/flight.cfg <<'PROFILE'
# Two profiles, one file name with spaces, and a quoted chain of actions.
exec "presets/air pair.cfg"
snd_volume 9; reset snd_volume; snd_game_volume 24
inp_mousesens "4"
cl_hud_scale 135
bind h "+toggle cl_hud_scale 190 135; +toggle snd_gun 0 1; +toggle cl_default_zoom 13 10"
bind g "toggle cl_antiping_weapons 0 1; toggle cl_antiping_preinput 0 1"
PROFILE
printf 'cl_dummy_resetonswitch 2\ncl_dummy_restore_weapon 0\n' >"cfg/rivive/presets/air pair.cfg"
printf 'exec cycle.cfg\nsnd_chat_volume 41\n' >cfg/rivive/cycle.cfg
export port=$(python3 -c 'import socket;s=socket.socket(type=socket.SOCK_DGRAM);s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
printf 'add_path $CURRENTDIR\nadd_path $DATADIR\n' >storage.cfg
printf 'sv_register 0\nbindaddr 127.0.0.1\nsv_sixup 1\nsv_map Tutorial\nsv_input_fifo test.fifo\nsv_port %s\n' "$port" > autoexec_server.cfg
"$DDNET_SERVER" >server.log 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null || true;wait "$server" || true;rm -rf -- "$work"' EXIT
for attempt in {1..75}; do test ! -p test.fifo || break; sleep .1; done
test -p test.fifo
timeout -k 3s 85s xvfb-run -n "${XVFB_SERVER:-287}" -s '-screen 0 1440x900x24 -noreset -nolisten tcp' bash -seu -- "$binary" <<'GUI'
source "$gui_ready"
endpoint="tw-0.7+udp://127.0.0.1:$port"
start_game() {
    "$1" "$endpoint" --name Runner --no-http --no-cache >game.log 2>&1 &
    game=$!
    trap 'kill "$game" 2>/dev/null || true' EXIT
    for attempt in {1..110}; do
        win=$(xdotool search --onlyvisible --name 'Rivive - DDNet Rust' | head -1)
        if test -n "$win"; then break; fi
        sleep .1
    done
    test -n "$win" || { cat game.log; exit 1; }
    xdotool windowfocus "$win"
    for attempt in {1..90}; do
        if [ "$(grep -Fc "'Runner' entered" server.log)" -ge "$2" ]; then break; fi
        sleep .1
    done
    test "$(grep -Fc "'Runner' entered" server.log)" -ge "$2"
    sleep .8
}
press() { xdotool key "$1"; sleep .28; }
console() { xdotool type --delay 27 -- "$1"; press Return; }
start_game "$1" 1
press F1
console 'exec cycle.cfg'
console 'exec flight.cfg'
console 'assets_sync_ddnet; binds_sync_ddnet preview; binds_sync_ddnet'
console 'cl_timeout_seed testprofile'
console 'ui_color 0xe4a046ae; ui_close_window_after_changing_setting 0'
console 'cl_hud_scale 165; reset cl_hud_scale'
console 'dump_local_console'
grep -hF 'cycle.cfg · 1 · recursive exec' data/rivive/dumps/local_*.txt
grep -hE '^cl_hud_scale +165$' data/rivive/dumps/local_*.txt
if grep -qF testprofile data/rivive/dumps/local_*.txt; then exit 1; fi
console exit
wait "$game"
python3 - <<'PY'
import json, os
p=json.load(open("cfg/rivive/settings.json"))
assert os.stat("cfg/rivive/settings.json").st_mode & 0o077 == 0
assert p["cl_assets_entities"]=="comfort" and p["cl_asset_game"]=="game_06"
assert p["binds"]["shift+ctrl+j"]=="+jump" and "a" not in p["binds"]
assert p["binds"]["j"] == "+show_chat; chat all /c "
assert p["binds"]["l"] == "+show_chat; chat all /"
assert "w" not in p["binds"]
for key in ("mouse6","mouse7","mouse8","mouse9","mousewheelleft","mousewheelright"):
    assert key in p["binds"], key
assert p["cl_timeout_seed"] == "testprofile"
assert p["cl_dummy_restore_weapon"]==0 and p["cl_dummy_resetonswitch"]==2
assert (p["snd_volume"],p["snd_chat_volume"],p["snd_game_volume"])==(30,41,24)
assert p["sensitivity"]==.04 and p["cl_hud_scale"]==135
assert p["binds"]["g"].startswith("toggle cl_antiping_weapons")
assert p["binds"]["h"].startswith("+toggle cl_hud_scale")
PY
mv cfg/rivive/flight.cfg cfg/rivive/unused.cfg
start_game "$1" 2
# Xvfb's XTEST pointer only accepts physical buttons up to 10.
for button in 6 7 10; do
    xdotool click "$button"
    sleep .18
done
press g
xdotool keydown h
sleep .65
import -window "$win" held.png
xdotool keyup h
sleep .65
import -window "$win" released.png
if test -n "${capture:-}"; then
    cp held.png "${capture%.png}-held.png"
    cp released.png "$capture"
fi
python3 - <<'FRAME'
from PIL import Image,ImageChops,ImageStat
a,b=[Image.open(f).convert("RGB") for f in ("held.png","released.png")]
def hud_width(frame):
    bg=Image.new('RGB',frame.size,frame.getpixel((0,0)))
    x,_,right,_=ImageChops.difference(frame,bg).crop((0,0,125,160)).getbbox()
    return right-x
print("HUD width while held and after release",hud_width(a),hud_width(b))
assert hud_width(a)>1.2*hud_width(b)
assert ImageStat.Stat(ImageChops.difference(a,b).convert("L")).mean[0]>8
FRAME
press F1
console 'binds_sync_ddnet replace'
console dummy_connect
sleep 1.8
console 'cl_dummy 1; reset cl_dummy'
console 'cl_dummy_hammer 1; reset cl_dummy_hammer'
console 'cl_dummy_copy_moves 1; reset cl_dummy_copy_moves'
console 'cl_antiping_weapons; cl_antiping_preinput'
console 'cl_default_zoom; cl_hud_scale; snd_gun'
console 'inp_mousesens 100000'
press F1
xdotool keydown ctrl
press F1
xdotool keyup ctrl
sleep .3
# Ctrl+F1 opens Controls. Edit the numeric value above the slider's range.
xdotool windowmove "$win" 0 0 windowsize "$win" 1280 800
sleep .4
menu_click 198 133
xdotool type --delay 70 -- '99999'
press Return
press Escape
press F1
console 'inp_mousesens'
console dump_local_console
console exit
wait "$game"
python3 - <<'PY'
from pathlib import Path
import json
last=sorted(Path("data/rivive/dumps").glob("local_*.txt"))[-1].read_text()
print(last)
assert "inp_mousesens  99999" in last
for key in ("cl_dummy","cl_dummy_hammer","cl_dummy_copy_moves"):
    assert f"{key}  1" in last and f"{key}  0" in last
p=json.load(open("cfg/rivive/settings.json"))
assert p["binds"]["w"] == "+toggle cl_dummy_hammer 1 0"
assert [p[k] for k in ("snd_volume","snd_game_volume","snd_chat_volume")] == [31,25,42], p["binds"]
assert p["binds"]["j"] == "+show_chat; chat all /c "
assert p["binds"]["l"] == "+show_chat; chat all /"
assert p["cl_timeout_seed"] == "testprofile"
assert p["ui_color"] == 0xe4a046ae and p["ui_close_window_after_changing_setting"] == 0
assert p["sensitivity"]==999.99, p["sensitivity"]
for k,v in {"cl_antiping_weapons":0,"cl_antiping_preinput":0,"cl_default_zoom":10,"cl_hud_scale":135,"snd_gun":1}.items():
    assert p[k]==v and f"{k}  {v}" in last,(k,p[k],v)
PY
GUI
