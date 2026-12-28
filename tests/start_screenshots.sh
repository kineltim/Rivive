#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
bin=$PWD/target/release/rivive
out=$PWD/target/tour-start
[[ -x $bin ]]
mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
mkdir -m 700 runtime cache share state etc data tmp
mkdir -p cfg/rivive
echo '{"ru":true,"cl_show_welcome":1,"cl_menu_map":""}' >cfg/rivive/settings.json
echo 'pcm.!default { type null }' >alsa.conf

# Drop all inherited desktop/session variables. Fail closed without network isolation.
env -i PATH=/usr/bin:/usr/sbin:/bin HOME="$work" TMPDIR="$work/tmp" LC_ALL=C \
    XDG_RUNTIME_DIR="$work/runtime" XDG_CONFIG_HOME="$work/cfg" \
    XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/share" \
    XDG_STATE_HOME="$work/state" XDG_CONFIG_DIRS="$work/etc" \
    XDG_DATA_DIRS="$work/data" XDG_SESSION_TYPE=x11 ALSA_CONFIG_PATH="$work/alsa.conf" \
    LIBGL_ALWAYS_SOFTWARE=1 RIVIVE_BACKEND=gles \
    unshare -Urn xvfb-run -n 246 -s '-screen 0 1280x800x24 -nolisten tcp' \
    bash -s -- "$bin" "$out" <<'TOUR'
set -euo pipefail
"$1" --name Runner >client.log 2>&1 &
game=$!
out=$2
trap 'kill "$game" 2>/dev/null || true; wait "$game" || true' EXIT
win=$(timeout 30 xdotool search --sync --onlyvisible --name Rivive | head -1) || {
    cat client.log >&2
    exit 1
}
xdotool windowfocus "$win" windowmove "$win" 0 0 windowsize "$win" 1280 800
sleep 3
shot() {
    xdotool mousemove 3 400
    sleep .65
    import -window "$win" "$out/rivive-$1.png"
}
key() {
    xdotool key --delay 100 "$1"
    sleep .32
}
click() {
    xdotool mousemove "$1" "$2" sleep .2 mousedown 1 sleep .12 mouseup 1
    sleep .35
}
shot start
for shortcut in Tab F5 F6 F7 F9 ctrl+F9 ctrl+F1 ctrl+s; do
    key "$shortcut"
    import -window "$win" check.png
    # The animated background can move; the menu must stay in place.
    magick "$out/rivive-start.png" check.png -compose difference -composite \
        -colorspace gray -threshold 12% -format '%[fx:mean]' info: |
        awk -v key="$shortcut" '$1 > 0.001 {print "Unexpected menu after " key > "/dev/stderr"; exit 1}'
done
key n
shot news
key End
shot news-end
key Escape
key e
sleep .6
key shift+F5
shot local-maps
key Down
shot local-maps-2
key Tab
shot map-backups
key Escape
key Escape
key F1
shot console
key F1
click 120 707
shot tutorial-offline
sleep 5
shot tutorial-retry
key Escape
key Escape
shot quit
key Escape
key F3
shot demos
key Escape
key s
shot settings
key Escape
key F2
shot servers-offline
key Escape
key F4
shot editor
TOUR
