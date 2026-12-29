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
for var in "${!XDG_@}"; do unset "$var"; done
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" XDG_DATA_HOME="$work/data"
export XDG_CACHE_HOME="$work/cache" LC_ALL=C ALSA_CONFIG_PATH="$work/alsa.conf"
printf 'pcm.!default { type null }\n' >"$ALSA_CONFIG_PATH"

timeout -k 3s 92s xvfb-run -n "${XVFB_SERVER:-266}" -s '-screen 0 1440x900x24 -noreset -nolisten tcp' bash -seu -- "$binary" <<'GUI'
source "$gui_ready"
"$1" --name Runner >game.log 2>&1 &
game=$!
trap 'if [[ $? != 0 ]]; then tail -30 game.log; fi; kill "$game" 2>/dev/null || true' EXIT
trap 'echo "Failed at GUI line $LINENO: $BASH_COMMAND" >&2' ERR
for attempt in {1..100}; do
    win=$(xdotool search --onlyvisible --name 'Rivive - DDNet Rust' | head -1)
    if test -n "$win"; then break; fi
    sleep .1
done
test -n "$win"
xdotool windowfocus "$win"
wait_for_frame "$win" "$game"
sleep .7
press() { xdotool key "$1"; sleep .22; }
click() { menu_click "$@"; }
console() { xdotool type --delay 22 -- "$1"; press Return; }
xdotool keydown Shift_L
click 118 707
xdotool keyup Shift_L
sleep 2
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-tutorial.png"; fi
press F1
console status
console dump_local_console
grep -hE '^Online +.*Tutorial +Runner' data/rivive/dumps/local_*.txt
console disconnect
console 'editor_new Portal 36 16'
click 38 12
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-file.png"; fi
press Escape
click 125 12
press Escape
click 470 48
click 220 12
click 275 43
click 538 48
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-toolbar.png"; fi
press 2
# Channel 2, entrance (9,12), exit (24,12), then speedup (12,4).
click 166 622
click 524 524
click 100 192
click 899 524
press 3
click 599 324
press ctrl+z
press ctrl+z
press ctrl+y
press ctrl+y
# Save via File, including the menu's overlap with the palette.
click 38 12
click 90 144
test -s data/rivive/maps/Portal.map
cp data/rivive/maps/Portal.map tiles.map
# Save copy leaves the original selected and refuses an existing filename.
click 38 12
click 90 180
press Return
cmp tiles.map data/rivive/maps/Portal_copy.map
click 38 12
click 90 180
press Return
console Portal_extra
cmp tiles.map data/rivive/maps/Portal_extra.map
# Edit INFO in one undo step. Reopen from disk and cancel a second edit.
details() { click 38 12; click 90 210; }
details
for value in Runner v2 Helpers; do
    xdotool type --delay 35 -- "$value"
    press Tab
done
xdotool type --delay 35 -- CC0
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-details.png"; fi
press Return
press ctrl+s
cp data/rivive/maps/Portal.map info.map
python3 - <<'PY'
import struct, zlib
raw = open('info.map', 'rb').read()
def words(offset, count):
    return struct.unpack_from(f'<{count}i', raw, offset)
types, items, blocks, size = words(16, 4)
pos = 36 + types * 12
offsets = words(pos, items)
pos += items * 4
data = words(pos, blocks)
pos += blocks * 8
info, = [pos + off + 8 for off in offsets if words(pos + off, 1)[0] == 65536]
fields = words(info + 4, 4)
assert all(0 <= i < blocks for i in fields)
assert [zlib.decompress(raw[pos + size + data[i]:]) for i in fields] == [
    b'Runner\0', b'v2\0', b'Helpers\0', b'CC0\0']
PY
press ctrl+z
press ctrl+s
cmp tiles.map data/rivive/maps/Portal.map
press ctrl+shift+z
press ctrl+s
cmp info.map data/rivive/maps/Portal.map
press q
click 81 321
menu_move 600 420
press Insert
menu_move 815 463
press Insert
xdotool mousedown 1
sleep .2
xdotool mousemove_relative -- -21 -19
sleep .3
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-align.png"; fi
xdotool mouseup 1
press ctrl+s
if cmp -s info.map data/rivive/maps/Portal.map; then exit 1; fi
cp data/rivive/maps/Portal.map aligned.map
press ctrl+z
press ctrl+s
if cmp -s aligned.map data/rivive/maps/Portal.map; then exit 1; fi
press ctrl+shift+z
press ctrl+s
cmp aligned.map data/rivive/maps/Portal.map
press ctrl+z
press ctrl+y
press ctrl+s
cmp aligned.map data/rivive/maps/Portal.map
click 772 420
press r
click 1010 420
press ctrl+s
if cmp -s aligned.map data/rivive/maps/Portal.map; then exit 1; fi
press F1
console 'editor_add_image bg_cloud1 2048 1024'
press F1
click 89 490
press ctrl+s
cp data/rivive/maps/Portal.map decorated.map
press F1
console 'editor_add_env First 4'
console 'editor_add_env Second 3'
press F1
press ctrl+s
cp data/rivive/maps/Portal.map unused.map
if cmp -s unused.map decorated.map; then exit 1; fi
cleanup_prompt() { click 125 12; click 180 36; }
cleanup_prompt
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-cleanup.png"; fi
press Escape
press ctrl+s
cmp unused.map data/rivive/maps/Portal.map
cleanup_prompt
click 420 78
press ctrl+s
cmp unused.map data/rivive/maps/Portal.map
cleanup_prompt
click 560 78
press ctrl+s
cmp decorated.map data/rivive/maps/Portal.map
press ctrl+z
press ctrl+s
cmp unused.map data/rivive/maps/Portal.map
press ctrl+shift+z
press ctrl+s
cmp decorated.map data/rivive/maps/Portal.map
press ctrl+F4
press F1
console 'editor Portal'
details
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-reopened.png"; fi
xdotool type --delay 35 -- Cancelled
press Escape
press ctrl+s
cmp decorated.map data/rivive/maps/Portal.map
press q
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-quads.png"; fi
press q
press F5
sleep 2.5
press F1
console ping
sleep .4
console net_stats
console dump_local_console
grep -h 'Server RTT' data/rivive/dumps/local_*.txt
press F1
xdotool keydown d
sleep 2.4
xdotool keyup d
# A straight run without the portal takes 1660 ms. The portal skips 15 tiles.
shopt -s nullglob
records=(data/rivive/ghosts/best_*_0000000???.gho)
test "${#records[@]}" -eq 1
echo "Portal finish: ${records[0]##*_}"
press F1
console ghost_unload
press F1
press g
sleep .5
xdotool type --delay 35 Runner
press Return
sleep .5
press Tab
if test -n "${capture:-}"; then import -window "$win" "$capture"; fi
press Escape
press F1
console ghost_active
console dump_local_console
grep -hE 'Runner +.*best_' data/rivive/dumps/local_*.txt
press F1
press Escape
press ctrl+d
sleep .3
press Escape
press Escape
press Return
wait "$game"
GUI
