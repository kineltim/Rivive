#!/usr/bin/env bash
# E4. Use only a newly allocated private X server, without a console or server.
set -euo pipefail
binary=$(realpath "${1:-./rivive}")
export gui_ready="$(realpath "$(dirname "$0")/gui_ready.sh")"
test -x "$binary"
if [[ -n ${DDNET_REFERENCE:-} ]]; then
    export DDNET_REFERENCE="$(realpath "$DDNET_REFERENCE")"
    test -x "$DDNET_REFERENCE"
fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS DBUS_SYSTEM_BUS_ADDRESS SESSION_MANAGER XAUTHORITY
for var in "${!XDG_@}"; do unset "$var"; done
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" XDG_DATA_HOME="$work/data"
export XDG_CACHE_HOME="$work/cache" XDG_STATE_HOME="$work/state" LC_ALL=C ALSA_CONFIG_PATH="$work/alsa.conf"
export SDL_VIDEODRIVER=x11 SDL_AUDIODRIVER=dummy
printf 'pcm.!default { type null }\n' >"$ALSA_CONFIG_PATH"
test ! -e /tmp/.X267-lock
test ! -S /tmp/.X11-unix/X267
timeout -k 3s 120s xvfb-run -n 267 -s '-screen 0 1440x900x24 -noreset -nolisten tcp' bash -seu -- "$binary" <<'GUI'
test "$DISPLAY" = :267
source "$gui_ready"
"$1" --name Runner >game.log 2>&1 &
game=$!
trap 'tail -20 game.log; kill "$game" 2>/dev/null || true' EXIT
for attempt in {1..120}; do
    win=$(xdotool search --onlyvisible --name 'Rivive - DDNet Rust' | head -1)
    if test -n "$win"; then break; fi
    sleep .1
done
test -n "$win"
xdotool windowfocus "$win"
wait_for_frame "$win" "$game"
xdotool windowsize "$win" 1024 720
sleep 1
key() { xdotool key "$1"; sleep .32; }
click() { menu_click "$@"; }
drag() { menu_drag "$@"; }
capture() { if test -n "${CAPTURE:-}"; then import -window "$win" "$CAPTURE-$1.png"; fi; }
map=data/rivive/maps/Race1.map
check_history() {
    key ctrl+s
    cp "$map" after.map
    key ctrl+z
    key ctrl+s
    if cmp -s after.map "$map"; then echo "undo failed: $1"; exit 1; fi
    key ctrl+shift+z
    key ctrl+s
    cmp after.map "$map"
}
capture menu
key e
sleep 1
click 82 656
click 57 379
click 83 410
click 141 410
capture layers
drag 85 221 85 196
check_history order
click 620 330
drag 620 330 660 350
drag 750 350 810 350
capture radius
check_history radius
click 65 88
click 31 447
click 550 615
drag 550 615 602 599
click 86 548
capture curve
check_history curve
click 65 88
click 80 572
key ctrl+s
cp "$map" final.map
# Close the document before opening it from disk, otherwise the editor just
# selects the current tab and retains its undo history.
key ctrl+F4
key ctrl+o
xdotool type --delay 55 Race1
sleep .7
key Return
click 82 656
click 85 196
capture reopened
# A freshly opened document has no previous history. Resize again, undo,
# and check that all original bytes are restored.
drag 810 350 850 350
key ctrl+s
if cmp -s final.map "$map"; then exit 1; fi
key ctrl+z
key ctrl+s
cmp final.map "$map"
python3 - "$map" <<'PY'
import struct, sys, zlib
raw = open(sys.argv[1], 'rb').read()
def words(data):
    return struct.unpack('<%di' % (len(data)//4), data)
types, items, blocks, size, _ = words(raw[16:36])
at = 36 + types*12
offsets = words(raw[at:at+items*4])
at += items*4
data = words(raw[at:at+blocks*4])
at += blocks*8
def entries(kind):
    for off, end in zip(offsets, (*offsets[1:],size)):
        tag, _, *w = words(raw[at+off:at+end])
        if tag >> 16 == kind:
            yield w
assert len(list(entries(4))) == 2
layers = list(entries(5))
assert [w[1] for w in layers] == [2,10,3]
source = words(zlib.decompress(raw[at+size+data[layers[1][5]]:]))
assert source[8] == 0 and source[10] == 1 and 210 <= source[11] <= 216, source
points, = entries(6)
assert len(points) == 18 and points[7] == 2 and 0 < points[8] < 1024, points
print("E4: groups, layer order, envelope and sound radius survived reopening")
PY
# Append a separate copy. Its game group must not replace or duplicate ours.
cp "$map" data/rivive/maps/Scenery.map
click 35 12
click 58 102
xdotool type --delay 55 Scenery
sleep .7
capture append
key Return
key ctrl+s
cp "$map" merged.map
cmp final.map data/rivive/maps/Scenery.map
key ctrl+z
key ctrl+s
cmp final.map "$map"
key ctrl+shift+z
key ctrl+s
cmp merged.map "$map"
key ctrl+z
key ctrl+a
xdotool type --delay 55 Scenery
sleep .7
key Return
key ctrl+s
cmp merged.map "$map"
python3 - "$map" <<'PY'
import struct, sys
raw = open(sys.argv[1], 'rb').read()
types, items, blocks = struct.unpack_from('<3i', raw, 16)
pos = 36 + types * 12
offsets = struct.unpack_from(f'<{items}i', raw, pos)
pos += items * 4 + blocks * 8
entries = [struct.unpack_from('<4i', raw, pos + off) for off in offsets]
assert sum(tag >> 16 == 4 for tag, *_ in entries) == 3
assert [layer for tag, _, _, layer in entries if tag >> 16 == 5] == [2, 10, 3, 10, 3]
print("Append: one game layer, two sound layers and two quad layers")
PY
capture appended
if [[ -n ${DDNET_REFERENCE:-} ]]; then
    printf 'add_path $CURRENTDIR\nadd_path $DATADIR\n' >storage.cfg
    "$DDNET_REFERENCE" 'gfx_fullscreen 0' 'gfx_screen_width 1280' 'gfx_screen_height 800' 'snd_enable 0' 'cl_show_welcome 0' 'cl_menu_map ""' "$PWD/$map" >ref.log 2>&1 &
    ref=$!
    trap 'tail -20 ref.log; kill "$ref" "$game" 2>/dev/null || true' EXIT
    refwin=$(timeout 20 xdotool search --all --onlyvisible --sync --pid "$ref" --name DDNet | head -1)
    test "$(xdotool getwindowpid "$refwin")" = "$ref"
    test "$refwin" != "$win"
    wait_for_frame "$refwin" "$ref"
    # DDNet displays a splash screen while the editor assets are still loading.
    for _ in {1..225}; do
        kill -0 "$ref"
        if grep -Eqi 'Loaded map .*Race1|editing passed map file .* failed' ref.log; then break; fi
        sleep .2
    done
    xdotool windowraise "$refwin" windowfocus "$refwin"
    wait_for_frame "$refwin" "$ref"
    sleep 2
    if [[ -n ${CAPTURE:-} ]]; then
        import -window "$refwin" "$CAPTURE-ddnet.png"
        cp ref.log "$CAPTURE-ddnet.log"
        cp "$map" "$CAPTURE-Race1.map"
    fi
    grep -i 'Loaded map .*Race1' ref.log
    ! grep -qi 'editing passed map file .* failed' ref.log || exit 1
fi
GUI
