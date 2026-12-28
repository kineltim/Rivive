#!/usr/bin/env bash
set -euo pipefail
bin=$(realpath "${1:?path to rivive}")
out=$(realpath -m "${2:?screenshot directory}")
mkdir -p "$out"
if [[ ${3:-} != isolated ]]; then
    exec xvfb-run -a -n "${XVFB_SERVER:-237}" -s "-screen 0 ${SIZE:-1280x800}x24" bash "$0" "$bin" "$out" isolated
fi
unset WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
work=$(mktemp -d)
cd "$work"
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" \
    XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/share" ALSA_CONFIG_PATH="$work/alsa.conf"
echo 'pcm.!default { type null }' >"$ALSA_CONFIG_PATH"
mkdir -p cfg/rivive
echo '{"ru":true,"cl_show_welcome":1,"cl_menu_map":"","gfx_fullscreen":0}' >cfg/rivive/settings.json
"$bin" --mute >"$out/client.log" 2>&1 &
game=$!
trap 'kill "$game" 2>/dev/null || true; wait "$game" || true; rm -rf "$work"' EXIT
win=$(timeout 45 xdotool search --sync --onlyvisible --pid "$game" --name Rivive | head -1)
xdotool windowfocus "$win"
sleep 3
size=${SIZE:-1280x800}
xdotool windowsize --sync "$win" "${size%x*}" "${size#*x}"
sleep .5
height=$(xdotool getwindowgeometry --shell "$win" | sed -n 's/^HEIGHT=//p')
[[ $height == "${size#*x}" ]]
shot() { sleep .55; import -window "$win" "$out/$1.png"; }
press() { xdotool key "$1"; sleep .3; }
click() {
    xdotool mousemove --window "$win" "$(($1*height/720))" "$(($2*height/720))"
    sleep .18
    xdotool mousedown 1
    sleep .15
    xdotool mouseup 1
}
shot start
click "$(( $(xdotool getwindowgeometry --shell "$win" | sed -n 's/^WIDTH=//p')*360/height + 175 ))" 215
shot language-chosen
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
for entry in new:ctrl+n save-as:ctrl+shift+s copy:ctrl+alt+shift+s open:ctrl+o; do
    press "${entry#*:}"
    shot "${entry%:*}"
    press Escape
done
for key in 1 h j k 2 3 4 5 6 q; do
    press "$key"
    shot "palette-$key"
done
xdotool mousemove --window "$win" 600 400
press Insert
shot quad
press Escape
shot unsaved
