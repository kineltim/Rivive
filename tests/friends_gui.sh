#!/usr/bin/env bash
# End-to-end test of the shipped Vulkan executable. Every input event goes to
# a private virtual X display. Never reuse DISPLAY or the user's preferences.
set -euo pipefail
cd "$(dirname "$0")/.."
binary=$(realpath "${1:-./rivive}")
export gui_ready="$PWD/tests/gui_ready.sh"
test -x "$binary" || exit 1
if test -n "${2:-}"; then export capture="$(realpath -m "$2")"; fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
for var in "${!XDG_@}"; do unset "$var"; done
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" XDG_DATA_HOME="$work/data"
export XDG_CACHE_HOME="$work/cache" LC_ALL=C ALSA_CONFIG_PATH="$work/alsa.conf"
printf 'pcm.!default { type null }\n' >"$ALSA_CONFIG_PATH"
mkdir -p "$XDG_CONFIG_HOME/rivive"
printf '{"cl_menu_map":"","cl_refresh_rate":60,"ui_settings_page":2,"br_max_requests":0,"cl_languagefile":"languages/ukrainian.txt"}\n' >"$XDG_CONFIG_HOME/rivive/settings.json"

timeout -k 3s 85s unshare -Urn xvfb-run -n "${XVFB_SERVER:-258}" -s '-screen 0 1440x900x24 -noreset -nolisten tcp' bash -seu -- "$binary" <<'GUI'
"$1" --mute >game.log 2>&1 &
game=$!
trap 'kill "$game" 2>/dev/null || true' EXIT
for attempt in {1..100}; do
    win=$(xdotool search --onlyvisible --name 'Rivive - DDNet Rust' | head -1)
    if test -n "$win"; then break; fi
    sleep .1
done
test -n "$win" || { cat game.log; exit 1; }
xdotool windowfocus "$win" windowmove "$win" 0 0 windowsize "$win" 1280 800
source "$gui_ready"
wait_for_frame "$win" "$game" || { cat game.log; exit 1; }
sleep .5
press() { xdotool key "$1"; sleep .25; }
console() { xdotool type --delay 35 -- "$1"; press Return; }
click() { menu_click "$1" "$2"; }
# Typing menu shortcuts inside the nickname field must not leave the menu.
press F8
press s
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-name.png"; fi
click 175 123
press ctrl+a
xdotool type --delay 70 -- 'speed'
press Return
press Escape
press p
sleep .5
press Tab
press F6
press Tab
press ctrl+f
xdotool type --delay 50 -- 'Tutorial'
press ctrl+shift+x
xdotool type --delay 50 -- 'Skip'
press shift+Tab
press Tab
click 1150 695
xdotool type --delay 65 -- 'Sample'
click 1150 721
xdotool type --delay 65 -- 'Blue'
click 1100 753
click 1150 721
xdotool type --delay 65 -- 'ClanOnly'
press Return
click 1020 288
if test -n "${capture:-}"; then import -window "$win" "$capture"; fi
click 1234 317
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-confirm.png"; fi
press Escape
click 1150 695
xdotool type --delay 65 -- 'Temporary'
press Return
click 1234 393
press Return
click 320 30
press Escape
press F1
console 'friends'
console 'ui_page'
console 'ui_toolbox_page'
console dump_local_console
cat data/rivive/dumps/local_*.txt
console quit
wait "$game"
python3 - <<'PY'
from pathlib import Path
import json
s=json.loads(Path('cfg/rivive/settings.json').read_text())
assert s["name"]=="speed",s.get("name")
assert s["cl_languagefile"]=="languages/ukrainian.txt"
assert s["br_filter_string"]=="Tutorial" and s["br_exclude_string"]=="Skip"
assert ["Sample","Blue"] in s["friends"] and ["","ClanOnly"] in s["friends"],s["friends"]
assert len(s["friends"])==2,s["friends"]
assert s["ui_page"]==8 and s["ui_toolbox_page"]==2
PY
GUI
