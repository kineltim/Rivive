#!/usr/bin/env bash
# Run once with each binary, on separate disposable displays and profiles.
# XVFB_SERVER=234 SETTINGS_RU=1 bash tests/settings_screenshots.sh rivive target/release/rivive target/tour-settings
set -euo pipefail
kind=${1:?expected ddnet or rivive}
index=$(realpath "$(dirname "$0")/../assets/languages/index.txt")
bin=$(realpath "${2:?client binary}")
out=$(realpath -m "${3:?output directory}")
mkdir -p "$out"
if [[ ${4:-} != isolated ]]; then
    display=(-a)
    if [[ -n ${XVFB_SERVER:-} ]]; then display=(-n "$XVFB_SERVER"); fi
    exec xvfb-run "${display[@]}" -s '-screen 0 1280x800x24 -nolisten tcp' bash "$0" "$kind" "$bin" "$out" isolated
fi
unset WAYLAND_DISPLAY WAYLAND_SOCKET SESSION_MANAGER
for var in ${!XDG_@} ${!DBUS_@}; do unset "$var"; done
work=$(mktemp -d)
cd "$work"
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" \
    XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/share" XDG_STATE_HOME="$work/state" \
    XDG_CONFIG_DIRS="$work/etc" XDG_DATA_DIRS="$work/data" XDG_SESSION_TYPE=x11 \
    LC_ALL=C ALSA_CONFIG_PATH="$work/alsa.conf"
echo 'pcm.!default { type null }' >"$ALSA_CONFIG_PATH"
case $kind in
    ddnet)
        printf 'add_path $CURRENTDIR\nadd_path $DATADIR\n' >storage.cfg
        lang=""
        if [[ ${SETTINGS_RU:-0} == 1 ]]; then lang=languages/russian.txt; fi
        if [[ -n ${SETTINGS_LANGUAGE:-} ]]; then lang="languages/$SETTINGS_LANGUAGE.txt"; fi
        "$bin" 'gfx_fullscreen 0' 'gfx_screen_width 1280' 'gfx_screen_height 800' \
            "cl_languagefile \"$lang\"" 'gfx_refresh_rate 60' \
            'cl_menu_map ""' 'snd_enable_music 0' 'cl_show_welcome 0' 'cl_skip_start_menu 0' \
            'ui_settings_page 0' 'gfx_display_all_video_modes 1' >"$out/$kind.log" 2>&1 &
        ;;
    rivive)
        mkdir -p cfg/rivive
        ru=false
        if [[ ${SETTINGS_RU:-0} == 1 ]]; then ru=true; fi
        printf '{"ru":%s,"cl_menu_map":"","ui_settings_page":0,"gfx_display_all_video_modes":1}\n' "$ru" >cfg/rivive/settings.json
        if [[ -n ${SETTINGS_LANGUAGE:-} ]]; then
            [[ $SETTINGS_LANGUAGE =~ ^[a-z_]+$ ]]
            sed -i "s|^{|{\"cl_languagefile\":\"languages/$SETTINGS_LANGUAGE.txt\",|" cfg/rivive/settings.json
        fi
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
if [[ $kind == ddnet && ${EDITOR_TOUR:-0} == 1 ]]; then
    xdotool key e
    sleep 2
    xdotool windowmove "$win" 0 0
    shot editor
    for pair in file:35 tools:125 settings:210; do
        visit "${pair%:*}" "${pair#*:}" 13
        xdotool key Escape
        sleep .5
    done
    for pair in open:68 save-as:162 copy:182 details:210; do
        visit file 35 13
        visit "${pair%:*}" 49 "${pair#*:}"
        xdotool key Escape
        sleep .6
    done
    for pair in envelopes:1210 server:1075 history:945; do
        visit "${pair%:*}" "${pair#*:}" 784
    done
    exit
fi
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
if [[ ${SEARCH_TOUR:-0} == 1 ]]; then
    xdotool key p
    sleep 2
    shot initial
    xdotool key F1
    sleep .6
    xdotool type --delay 40 'br_filter_string Tutorial'
    xdotool key Return
    sleep .4
    xdotool key F1
    sleep .6
    shot command
    visit search 312 706
    xdotool key ctrl+a BackSpace
    shot cleared
    xdotool type --delay 40 Novice
    shot typed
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
if [[ ${LANGUAGE_TOUR:-0} == 1 ]]; then
    mapfile -t languages < <(python3 - "$index" <<'PY'
import sys
lines = [s.strip() for s in open(sys.argv[1], encoding="utf-8") if s.strip() and not s.startswith("#")]
entries = [(lines[i+1][3:], lines[i]) for i in range(0,len(lines),4)]
for _, language in sorted(entries + [("English", "english")]):
    print(language)
PY
    )
    test "${#languages[@]}" = 39
    if [[ $kind == ddnet ]]; then
        visit language-first 160 86
    else
        xdotool key Home
    fi
    for language in "${languages[@]}"; do
        shot "language-$language"
        xdotool key Down
    done
    if [[ $kind == ddnet ]]; then exit; fi
    xdotool key Home
    sleep .4
    visit language-click 150 151
    xdotool click --repeat 6 --delay 100 5
    shot language-wheel
    exit
fi
keyshot() {
    xdotool key "$2"
    shot "$1"
}
dismiss() {
    xdotool key Escape
    sleep .5
}
pages() {
    local n
    for ((n=2; n<=$2; n++)); do keyshot "$1-$n" Page_Down; done
}
colors() {
    local name=$1 x=$2 y
    shift 2
    for y in "$@"; do
        visit "$name-color-$y" "$x" "$y"
        dismiss
    done
}
settings_ru() {
    local tab=$1 n
    case $tab in
        general)
            visit general-camera 50 130
            visit general-record 590 390
            keyshot general-down Page_Down
            pages general-down 7 ;;
        player)
            keyshot player-down Page_Down
            pages player-down 3
            keyshot player-profile ctrl+j
            visit country-picker 470 580
            pages country-picker 5
            dismiss
            keyshot player-back ctrl+j
            keyshot player-dummy-tab F7
            keyshot player-dummy-profile ctrl+j
            visit country-dummy 470 580
            dismiss
            keyshot player-dummy-back ctrl+j ;;
        tee)
            keyshot tee-down Page_Down
            pages tee-down 2
            keyshot tee-up Page_Up
            keyshot tee-back Page_Up
            visit tee-colors 56 220
            keyshot skins F6
            keyshot skins-favorites Tab
            keyshot skins-all Tab
            pages skins 6
            dismiss
            keyshot tee7 F4
            visit tee7-dummy 390 86
            visit tee7-main 160 86
            keyshot skins7 F6
            pages skins7 4
            keyshot skins7-edit Tab
            for n in {1..5}; do visit "skins7-part-$n" 540 "$((218+43*n))"; done
            keyshot skins7-save ctrl+s
            xdotool type --delay 40 TourSkin
            keyshot skins7-saved Return
            keyshot skins7-delete Delete
            dismiss
            dismiss
            keyshot tee-back6 F4 ;;
        appearance)
            colors hud 440 410 450
            keyshot appearance-down Page_Down
            keyshot appearance-back Page_Up ;;
        controls)
            visit bindings-reset 900 745
            dismiss
            xdotool mousemove 240 515 click --repeat 12 --delay 55 5
            shot controls-scroll
            keyshot controls-down Page_Down
            visit bindings 400 150
            keyshot bindings-key Return
            keyshot bindings-replace d
            dismiss
            keyshot bindings-clear Delete
            dismiss
            pages bindings 6
            dismiss
            pages controls-down 3 ;;
        graphics)
            colors graphics 390 254
            keyshot graphics-down Page_Down
            pages graphics-down 3
            visit graphics-back 1180 428 ;;
        sound) keyshot sound-down Page_Down ;;
        ddnet)
            colors ddnet 440 532 572
            keyshot ddnet-down Page_Down
            pages ddnet-down 5 ;;
    esac
}
tabs=(language general player tee appearance controls graphics sound ddnet assets credits)
for i in "${!tabs[@]}"; do
    if [[ $kind == rivive && $ru == true && -n ${SETTINGS_TABS:-} &&
          " $SETTINGS_TABS " != *" ${tabs[i]} "* ]]; then
        continue
    fi
    visit "${tabs[i]}" 1180 "$((140 + i * 48))"
    if [[ $kind == rivive && $ru == true ]]; then
        settings_ru "${tabs[i]}"
    fi
    if [[ $i == 4 ]]; then
        for x in 270 445 610 795 970; do
            if [[ $kind == ddnet && $x == 610 ]]; then
                visit hook-first 640 86
            fi
            visit "appearance-$x" "$x" 86
            if [[ $kind == rivive && $ru == true ]]; then
                case $x in
                    270)
                        colors chat 972 177 217 257 297 337 377
                        colors chat 440 389 ;;
                    610) colors hook 440 482 522 562 602 ;;
                    795) colors events 440 228 268 ;;
                    970) colors laser 440 177 217 257 297 397 437 477 517 557 597 ;;
                esac
            fi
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
if [[ ${SETTINGS_RU:-0} == 1 ]]; then exit; fi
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
