#!/usr/bin/env bash
set -euo pipefail
bin=$(realpath "${1:?path to rivive}")
out=$(realpath -m "${2:?screenshot directory}")
mkdir -p "$out"
if [[ ${3:-} != isolated ]]; then
    unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
    for var in "${!XDG_@}"; do unset "$var"; done
    exec xvfb-run -a -n "${XVFB_SERVER:-237}" -s "-screen 0 ${SIZE:-1280x800}x24" bash "$0" "$bin" "$out" isolated
fi
source "$(dirname "$0")/gui_ready.sh"
work=$(mktemp -d)
cd "$work"
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" \
    XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/share" ALSA_CONFIG_PATH="$work/alsa.conf"
echo 'pcm.!default { type null }' >"$ALSA_CONFIG_PATH"
mkdir -p cfg/rivive
echo '{"ru":true,"cl_menu_map":"","gfx_fullscreen":0}' >cfg/rivive/settings.json
"$bin" --mute >"$out/client.log" 2>&1 &
game=$!
trap 'kill "$game" 2>/dev/null || true; wait "$game" || true; rm -rf "$work"' EXIT
win=$(timeout 45 xdotool search --sync --onlyvisible --pid "$game" --name Rivive | head -1)
xdotool windowfocus "$win"
wait_for_frame "$win" "$game"
size=${SIZE:-1280x800}
# --sync can wait indefinitely when the requested size is already active.
xdotool windowsize "$win" "${size%x*}" "${size#*x}"
sleep .5
height=$(xdotool getwindowgeometry --shell "$win" | sed -n 's/^HEIGHT=//p')
[[ $height == "${size#*x}" ]]
shot() { sleep .55; kill -0 "$game"; timeout -k 2 12 import -window "$win" "$out/$1.png"; }
press() { xdotool key "$1"; sleep .3; }
click() {
    menu_click "$(($1*height/720))" "$(($2*height/720))"
}
shot start
press F1
shot console
xdotool type --delay 25 "editor_new Portal 36 16"
press Return
shot editor
for entry in file:35 tools:125 settings:250; do
    click "${entry#*:}" 12
    shot "${entry%:*}"
    press Escape
done
for entry in new:32 save-as:145 copy:162 details:188 open:59 append:102; do
    click 35 12
    click 55 "${entry#*:}"
    shot "${entry%:*}"
    press Escape
done
for key in 1 h j k 2 3 4 5 6 q; do
    press "$key"
    shot "palette-$key"
done
menu_move 600 400
press Insert
shot quad
click 35 12
click 55 232
shot unsaved
# The checkerboard at the right edge must be dimmed on wide screens too.
# Compare to the same strip before opening a dialog, avoiding the cursor.
edge() {
    magick "$out/$1.png" -gravity east -crop "6x$((height/4))+0+0" \
        -colorspace gray -format '%[fx:mean]' info:
}
base=$(edge editor)
for dialog in new save-as copy unsaved; do
    awk -v ref="$base" -v dim="$(edge "$dialog")" -v name="$dialog" \
        'BEGIN {print name, ref, dim; exit !(ref > 0.1 && dim < ref * 0.5)}'
done
