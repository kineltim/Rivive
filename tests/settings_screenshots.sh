#!/usr/bin/env bash
# Run once with each binary, on separate disposable displays and profiles.
set -euo pipefail
kind=${1:?expected ddnet or rivive}
bin=$(realpath "${2:?client binary}")
out=$(realpath -m "${3:?output directory}")
mkdir -p "$out"
if [[ ${4:-} != isolated ]]; then
    exec xvfb-run -a -n "${XVFB_SERVER:-99}" -s '-screen 0 1280x800x24' bash "$0" "$kind" "$bin" "$out" isolated
fi
unset WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
work=$(mktemp -d)
cd "$work"
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" \
    XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/share" LC_ALL=C ALSA_CONFIG_PATH="$work/alsa.conf"
echo 'pcm.!default { type null }' >"$ALSA_CONFIG_PATH"
case $kind in
    ddnet)
        printf 'add_path $CURRENTDIR\nadd_path $DATADIR\n' >storage.cfg
        "$bin" 'gfx_fullscreen 0' 'gfx_screen_width 1280' 'gfx_screen_height 800' \
            'cl_menu_map ""' 'snd_enable_music 0' 'cl_show_welcome 0' 'cl_skip_start_menu 0' \
            'ui_settings_page 0' 'gfx_display_all_video_modes 1' >"$out/$kind.log" 2>&1 &
        ;;
    rivive)
        mkdir -p cfg/rivive
        echo '{"ru":false,"cl_menu_map":"","ui_settings_page":0,"gfx_display_all_video_modes":1}' >cfg/rivive/settings.json
        "$bin" --name Runner >"$out/$kind.log" 2>&1 &
        ;;
    *) exit 2 ;;
esac
game=$!
trap 'kill "$game" 2>/dev/null || true; wait "$game" || true; rm -rf "$work"' EXIT
win=$(timeout 60 xdotool search --sync --onlyvisible --name 'DDNet|Rivive' | head -1)
xdotool windowfocus "$win" windowmove "$win" 0 0
if [[ $kind == ddnet ]]; then sleep 35; else sleep 3; fi
shot() {
    xdotool mousemove 3 400
    sleep .65
    import -window "$win" "$out/$kind-$1.png"
}
shot start
xdotool key s
sleep 1
tabs=(language general player tee appearance controls graphics sound ddnet assets credits)
for i in "${!tabs[@]}"; do
    if [[ $i == 0 ]]; then
        shot language
        continue
    fi
    if [[ $kind == ddnet ]]; then
        # SDL uses relative mouse motion, so choose the tab via the console.
        xdotool key F1
        sleep .4
        xdotool type --delay 25 "ui_settings_page $i"
        xdotool key Return
        sleep .25
        xdotool key F1
    else
        xdotool mousemove 1180 "$((140 + i * 48))" click 1
    fi
    shot "${tabs[i]}"
    if [[ $kind == rivive && $i == 4 ]]; then
        for x in 270 445 625 795 970; do
            xdotool mousemove "$x" 86 click 1
            shot "appearance-$x"
        done
    fi
done
for page in demos browser editor; do
    xdotool key Escape
    sleep .6
    case $page in
        demos) xdotool key d ;;
        browser) xdotool key p ;;
        editor) xdotool key e ;;
    esac
    sleep .8
    shot "$page"
done
