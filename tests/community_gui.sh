#!/usr/bin/env bash
# End-to-end test of the shipped Vulkan executable. Every input event goes to
# a private virtual X display. Never reuse DISPLAY or the user's preferences.
set -euo pipefail
cd "$(dirname "$0")/.."
binary=$(realpath "${1:-./rivive}")
export gui_ready="$PWD/tests/gui_ready.sh"
test -x "$binary"
if test -n "${2:-}"; then export capture="$(realpath -m "$2")"; fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
for var in "${!XDG_@}"; do unset "$var"; done
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" XDG_DATA_HOME="$work/data"
export XDG_CACHE_HOME="$work/cache" LC_ALL=C ALSA_CONFIG_PATH="$work/alsa.conf"
printf 'pcm.!default { type null }\n' >"$ALSA_CONFIG_PATH"

mkdir -p cfg/rivive
echo '{"cl_menu_map":"","br_max_requests":0,"ui_page":6}' >cfg/rivive/settings.json
timeout -k 3s 95s xvfb-run -n "${XVFB_SERVER:-261}" -s '-screen 0 1440x900x24 -noreset -nolisten tcp' bash -seu -- "$binary" <<'GUI'
source "$gui_ready"
"$1" --name RiviveTest >game.log 2>&1 &
game=$!
trap 'kill "$game" 2>/dev/null || true' EXIT
for attempt in {1..100}; do
    win=$(xdotool search --onlyvisible --name 'Rivive - DDNet Rust' | head -1)
    if test -n "$win"; then break; fi
    sleep .1
done
test -n "$win" || { cat game.log; exit 1; }
xdotool windowfocus "$win" windowmove "$win" 0 0 windowsize "$win" 1280 800
wait_for_frame "$win" "$game"
sleep .7
press() { xdotool key "$1"; sleep .22; }
click() { menu_click "$@"; }
console() { xdotool type --delay 22 -- "$1"; press Return; }
press p
for attempt in {1..100}; do
    if test -s cache/rivive/ddnet-info.json; then break; fi
    sleep .2
done
test -s cache/rivive/ddnet-info.json
# Wait for the digest-checked official DDNet icon, independent of worker order.
digest=$(python3 -c 'import json; print(next(c["icon"]["sha256"] for c in json.load(open("cache/rivive/ddnet-info.json"))["communities"] if c["id"]=="ddnet"))')
for attempt in {1..75}; do
    if test -s "cache/rivive/communityicons/$digest.png"; then break; fi
    sleep .2
done
test -s "cache/rivive/communityicons/$digest.png"
sleep 7
menu_move 55 30
if test -n "${capture:-}"; then import -window "$win" "$capture"; fi
click 420 30
click 1020 456 3
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-servers.png"; fi
# Opt in only for the synthetic player, then check the saved toggle.
click 1000 394
sleep 2
click 1000 418
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-filters.png"; fi
press Escape
press F1
console 'add_favorite_community kog'
console 'add_excluded_type kog "Test Server"'
console 'add_excluded_community none'
console 'add_excluded_country all RUS'
console 'br_location as:cn'
console 'br_sort 5'
console 'br_sort_order 0'
console begin_favorite_group
console 'add_favorite 127.0.0.1:8321'
console 'add_favorite 127.0.0.1:8322'
console end_favorite_group
console quit
wait "$game"
python3 - <<'PY'
import json
data = json.load(open('cfg/rivive/settings.json'))
assert (data['br_location'], data['br_sort'], data['br_sort_order'])==('as:cn',5,0)
assert data['br_indicate_finished']==1 and data['br_filter_unfinished_map']==1
assert 'RiviveTest' not in open('cache/rivive/ddnet-info.json').read()
prefs = data['browser_groups']
assert data['favorites'][0]['addresses']==['127.0.0.1:8321','127.0.0.1:8322']
print(prefs)
assert prefs['favorites']==['ddnet','kog']
assert prefs['types']['kog']==['Test Server']
assert prefs['hidden']==['none']
assert prefs['countries']['all']==['RUS']
assert len(prefs['countries']['ddnet'])==1
PY
GUI
