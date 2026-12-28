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
visit() {
        local x=$2 y=$3
        if [[ $kind == ddnet ]]; then
            # SDL captures relative input. Anchor at the top left before each click.
            xdotool mousemove_relative -- -2000 -1200
            sleep .2
            xdotool mousemove_relative -- "$((x/2))" "$((y/2))"
        else
            xdotool mousemove --window "$win" "$x" "$y"
        fi
        sleep .2
        xdotool mousedown "${4:-1}"
        sleep .14
        xdotool mouseup "${4:-1}"
        sleep .5
        import -window "$win" "$out/$kind-$1.png"
}
shot start
if [[ ${PAUSE_TOUR:-0} == 1 ]]; then
    server=${DDNET_SERVER:?absolute path to DDNet-Server}
    port=$(python3 -c 'import socket;s=socket.socket(type=socket.SOCK_DGRAM);s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
    "$server" 'sv_register 0' 'bindaddr 127.0.0.1' "sv_port $port" 'sv_map Tutorial' 'sv_motd ""' >"$out/$kind-server.log" 2>&1 &
    srv=$!
    trap 'kill "$game" "$srv" 2>/dev/null || true; wait "$game" "$srv" || true; rm -rf "$work"' EXIT
    sleep 1
    kill -0 "$srv"
    xdotool key F1
    sleep .6
    xdotool type --delay 35 "connect 127.0.0.1:$port"
    xdotool key Return
    if [[ $kind == ddnet ]]; then
        sleep .5
        xdotool key F1
    fi
    sleep 12
    grep -q 'entered the game' "$out/$kind-server.log"
    # Dismiss the console or the server message before opening the menu.
    xdotool key Escape
    sleep .6
    xdotool key Escape
    sleep .5
    visit game 75 29
    visit players 194 29
    visit server 330 29
    visit servers 470 29
    visit ghosts 608 29
    visit vote 738 29
    visit return 75 29
    visit pause 330 75
    sleep 1
    xdotool key Escape
    sleep .5
    visit paused 75 29
    visit join 94 75
    sleep 1
    xdotool key Escape
    sleep .5
    visit resumed 75 29
    exit
fi
if [[ ${BROWSER_TOUR:-0} == 1 ]]; then
    xdotool key p
    sleep 7
    shot internet
    offset=0
    if [[ $kind == rivive ]]; then
        visit regions 1100 576
        xdotool key Escape
        sleep .5
        offset=24
    fi
    visit types 1186 "$((579+offset))"
    visit type 1050 "$((617+offset))"
    visit reset 1050 "$((617+offset))" 2
    visit countries 1050 "$((579+offset))"
    visit country 1020 "$((610+offset))"
    visit country-reset 1020 "$((610+offset))" 2
    visit community 1060 91
    visit community-reset 1060 91 2
    visit favorites 326 30
    visit lan 218 30
    visit internet-again 111 30
    sleep 3
    visit friends 1210 195
    visit friend-name 1150 693
    xdotool type --delay 35 MenuTest
    visit friend-add 1105 752
    visit offline 1020 345
    visit info 1120 195
    visit selected 280 96
    if [[ $kind == rivive ]]; then
        xdotool mousemove 1100 490 click 5
        shot players-scrolled
        xdotool key F6
        shot player-details
        xdotool key Escape
        sleep .5
    fi
    visit copy 1100 321
    visit filters 1020 200
    exit
fi
xdotool key s
sleep 1
tabs=(language general player tee appearance controls graphics sound ddnet assets credits)
for i in "${!tabs[@]}"; do
    visit "${tabs[i]}" 1180 "$((140 + i * 48))"
    if [[ $i == 4 ]]; then
        for x in 270 445 610 795 970; do
            if [[ $kind == ddnet && $x == 610 ]]; then
                visit hook-first 640 86
            fi
            visit "appearance-$x" "$x" 86
        done
    elif [[ $i == 9 ]]; then
        for x in 300 465 640 810 975; do
            visit "assets-$x" "$x" 86
        done
    elif [[ $i == 2 || $i == 3 ]]; then
        visit "${tabs[i]}-dummy" 390 86
        visit "${tabs[i]}-main" 160 86
    elif [[ $i == 6 ]]; then
        visit window 450 85
        xdotool key Escape
        sleep .5
        visit renderer 450 330
        xdotool key Escape
        sleep .5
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
