#!/usr/bin/env bash
# End-to-end test of the shipped Vulkan executable. Every input event goes to
# a private virtual X display. Never reuse DISPLAY or the user's preferences.
set -euo pipefail
cd "$(dirname "$0")/.."
export parts_root="$PWD/assets/skins7"
export gui_ready="$PWD/tests/gui_ready.sh"
binary=$(realpath "${1:-./rivive}")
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
mkdir -p cfg/rivive
echo '{"cl_menu_map":"","ui_settings_page":3,"gfx_refresh_rate":60}' >cfg/rivive/settings.json

timeout -k 3s 110s xvfb-run -n "${XVFB_SERVER:-257}" -s '-screen 0 1440x900x24 -noreset -nolisten tcp' bash -seu -- "$binary" <<'GUI'
start() {
"$@" >game.log 2>&1 &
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
press() { xdotool key "$1"; sleep .22; }
console() { xdotool type --delay 22 -- "$1"; press Return; }
press s
click 1000 256
press F4
}
click() { menu_click "$((71+$1*10/9))" "$(($2*10/9))"; sleep .12; }
filter() {
    press ctrl+f
    press ctrl+a
    press BackSpace
    if [[ -n $1 ]]; then xdotool type --delay 48 -- "$1"; fi
    sleep .35
}
start "$1"
sleep 2
import -window "$win" presets.png
if test -n "${capture:-}"; then cp presets.png "${capture%.png}-presets.png"; fi
# F6 must leave the native grid in place. Select the first matching preset.
press F6
filter fox
click 65 168
click 310 113
click 362 148
filter hair
click 30 200
filter ""
click 204 148
click 686 296
sleep .4
import -window "$win" parts.png
if test -n "${capture:-}"; then cp parts.png "$capture"; fi
press ctrl+s
xdotool type --delay 48 -- fox
press Return
test ! -e data/rivive/skins7/fox.json
if test -n "${capture:-}"; then import -window "$win" "${capture%.png}-reserved.png"; fi
xdotool type --delay 48 -- MyFox
press Return
test -s data/rivive/skins7/MyFox.json
# Both profiles are editable on the same tab.
press F7
filter bluekitty
click 65 168
filter ""
press Escape
press F1
console exit
wait "$game"
cat cfg/rivive/settings.json > first.json
start "$1"
press F1
console 'player7_skin_body'
console 'player7_skin'
console 'player7_skin bluekitty'
console 'player7_skin MyFox'
console 'player7_skin_body'
console 'dummy7_skin_body'
console 'player7_skin_decoration'
console dump_local_console
cat data/rivive/dumps/local_*.txt > log.txt
grep -F 'player7_skin  MyFox' log.txt
test "$(grep -Fc 'player7_skin_body  fox' log.txt)" -ge 2
grep -F 'dummy7_skin_body  kitty' log.txt
grep -F 'player7_skin_decoration  hair' log.txt
press F1
filter myfox
sleep .4
click 65 168
import -window "$win" filtered.png
press Delete
press Escape
test -s data/rivive/skins7/MyFox.json
press Delete
press Return
test ! -e data/rivive/skins7/MyFox.json
press Escape
press F1
console exit
wait "$game"
if test -n "${capture:-}"; then cp filtered.png "${capture%.png}-filtered.png"; fi
python3 - <<'PYTEST'
import json
data=json.load(open('first.json'))
assert data['player7']['skin']['body']['filename']=='fox'
assert data['player7']['skin']['decoration']['filename']=='hair'
assert 90<=data['player7']['skin']['marking']['alp']<=98
assert data['dummy7']['skin']['body']['filename']=='kitty'
for key in ('player7','dummy7'):
    assert data[key]==json.load(open('cfg/rivive/settings.json'))[key]
PYTEST
# Load the same six images under new local names, then verify fallback and
# reload against the actual window. Crop out the animated menu and the labels.
python3 - <<'BUILD'
import json, os, pathlib, shutil
src=pathlib.Path(os.environ['parts_root'])
dst=pathlib.Path('data/rivive/skins7')
cfg=json.loads((src/'bluekitty.json').read_text())
cfg['skin']['decoration']={'filename':'hair','custom_colors':False}
# Team previews substitute "standard" for built-in "negative" eyes only.
# Use a texture accepted under both names in all three previews.
cfg['skin']['eyes']['filename']='standard'
(dst/'Baseline.json').write_text(json.dumps(cfg))
for key,part in cfg['skin'].items():
    (dst/key).mkdir(exist_ok=True)
    shutil.copyfile(src/key/(part['filename']+'.png'),dst/key/'localpart.png')
    part['filename']='localpart'
(dst/'Imported.json').write_text(json.dumps(cfg))
BUILD
start "$1" --skin7 Baseline
preview() {
    menu_move 771 341
    sleep 2
    import -window "$win" "$1.png"
    if test -n "${capture:-}"; then cp "$1.png" "${capture%.png}-$1.png"; fi
    magick "$1.png" -crop 216x62+833+73 +repage -depth 8 rgb:"$1.rgb"
}
preview baseline
press F1
console 'player7_skin Imported'
console 'player7_skin_body'
console dump_local_console
grep -F 'player7_skin_body  localpart' data/rivive/dumps/local_*.txt
press F1
preview imported
mv data/rivive/skins7/body/localpart.png hidden.png
press F1
console refresh_skins
press F1
preview missing
mv hidden.png data/rivive/skins7/body/localpart.png
press F1
console refresh_skins
press F1
preview restored
press F1
console exit
wait "$game"
python3 - <<'COMPARE'
from pathlib import Path
base=Path("baseline.rgb").read_bytes()
assert len(base)==216*62*3
for name in ["imported","missing","restored"]:
    image=Path(name+".rgb").read_bytes()
    assert len(image)==len(base)
    difference=sum(abs(x-y) for x,y in zip(base,image))/len(base)
    print(name, "mean absolute channel difference", round(difference,4))
    assert (difference>4 if name=="missing" else difference<1)
COMPARE
GUI
