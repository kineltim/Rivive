#!/usr/bin/env bash
# Run once with each binary, on separate disposable displays and profiles.
# XVFB_SERVER=234 SETTINGS_RU=1 bash tests/settings_screenshots.sh rivive target/release/rivive target/tour-settings
set -euo pipefail
kind=${1:?expected ddnet or rivive}
index=$(realpath "$(dirname "$0")/../assets/languages/index.txt")
source "$(dirname "$0")/gui_ready.sh"
bin=$(realpath "${2:?client binary}")
out=$(realpath -m "${3:?output directory}")
mkdir -p "$out"
if [[ ${4:-} != isolated ]]; then
    unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
    display=(-a)
    if [[ -n ${XVFB_SERVER:-} ]]; then display=(-n "$XVFB_SERVER"); fi
    exec xvfb-run "${display[@]}" -s '-screen 0 1280x800x24 -noreset -nolisten tcp' bash "$0" "$kind" "$bin" "$out" isolated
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
mkdir -p "$work/bin"
ln -s /bin/true "$work/bin/xdg-open"
export PATH="$work/bin:$PATH"
case $kind in
    ddnet)
        printf 'add_path $CURRENTDIR\nadd_path $DATADIR\n' >storage.cfg
        lang=""
        if [[ ${SETTINGS_RU:-0} == 1 ]]; then lang=languages/russian.txt; fi
        if [[ -n ${SETTINGS_LANGUAGE:-} ]]; then lang="languages/$SETTINGS_LANGUAGE.txt"; fi
        "$bin" 'gfx_fullscreen 0' 'gfx_screen_width 1280' 'gfx_screen_height 800' \
            "cl_languagefile \"$lang\"" 'gfx_refresh_rate 60' \
            'cl_menu_map ""' 'snd_enable_music 0' 'cl_show_welcome 0' 'cl_skip_start_menu 0' \
            'ui_settings_page 0' 'br_indicate_finished 0' 'gfx_display_all_video_modes 1' >"$out/$kind.log" 2>&1 &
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
if [[ $kind == ddnet ]]; then
    for _ in {1..300}; do
        kill -0 "$game"
        if grep -q 'client: version 20.4' "$out/$kind.log"; then break; fi
        sleep .2
    done
    grep -q 'client: version 20.4' "$out/$kind.log"
    sleep 2
else
    wait_for_frame "$win" "$game"
    sleep .5
fi
shot() {
    menu_move 4 400
    sleep .65
    import -window "$win" "$out/$kind-$1.png"
}
visit() {
    if [[ ${PAUSE_NAV:-0} == 1 ]]; then
        # Software rendering can take several frames to register hover,
        # press and release. Keep the pointer on the tab until it changes.
        menu_move "$2" "$3"
        sleep .25
        xdotool mousedown 1 sleep .25 mouseup 1
        sleep .85
    else
        menu_click "$2" "$3" "${4:-1}"
        sleep .35
    fi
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
    port=$(python3 -c 'import socket;s=socket.socket(type=socket.SOCK_DGRAM);s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
    address="127.0.0.1:$port"
    if [[ ${PAUSE_DM:-0} == 1 ]]; then
        server=${TEEWORLDS_SERVER:?absolute path to teeworlds_srv}
        mkdir -p maps
        cp "${TEEWORLDS_MAPS:?map directory}/ctf1.map" maps/
        printf 'add_path $CURRENTDIR\nadd_path $DATADIR\n' >storage.cfg
        address="tw-0.7+udp://$address"
        map_args=('sv_map ctf1' 'sv_gametype dm')
    else
        server=${DDNET_SERVER:?absolute path to DDNet-Server}
        map_args=('sv_map Tutorial')
    fi
    "$server" 'sv_register 0' 'bindaddr 127.0.0.1' "sv_port $port" "${map_args[@]}" 'sv_motd ""' >"$out/$kind-server.log" 2>&1 &
    srv=$!
    trap 'kill "$game" "$srv" 2>/dev/null || true; wait "$game" "$srv" || true; rm -rf "$work"' EXIT
    sleep 1
    kill -0 "$srv"
    xdotool key F1
    sleep .6
    xdotool type --delay 45 "connect $address"
    xdotool key Return
    if [[ $kind == ddnet ]]; then
        sleep .5
        xdotool key F1
    fi
    sleep 12
    grep -q 'entered the game' "$out/$kind-server.log"
    # DDNet has no server message on vanilla DM. Rivive still has F1 open.
    if [[ $kind == rivive || ${PAUSE_DM:-0} != 1 ]]; then
        xdotool key Escape
        sleep .6
    fi
    xdotool key Escape
    sleep .5
    visit game 75 29
    if [[ ${PAUSE_NAV:-0} == 1 ]]; then
        # Compare panels within each client, allowing small changes in the
        # background. The default crop leaves out the cursor, clock and HUD.
        compare_panel() {
            magick "$out/$kind-$1.png" "$out/$kind-$2.png" -crop "${4:-998x625+42+75}" \
                +repage -compose difference -composite -format '%[fx:mean]\n' info: |
                awk -v mode="$3" -v pair="$1/$2" \
                    '{print pair, $1; ok = (mode == "same" ? $1 < 0.02 : $1 > 0.06)} END {exit !ok}'
        }
        if [[ ${PAUSE_DM:-0} == 1 ]]; then
            visit vote 608 29
        else
            visit ghosts 608 29
            visit vote 738 29
        fi
        visit settings 1187 29
        visit controls 1180 380
        visit capture 886 384
        xdotool key Escape
        shot cancelled
        xdotool key Escape
        shot playing
        xdotool key Escape
        shot reopened
        visit players 194 29
        # A software renderer may still be presenting the click frame.
        # Wait for the new panel without sending another input event.
        for _ in {1..12}; do
            if compare_panel controls players different >/dev/null; then break; fi
            sleep .2
            import -window "$win" "$out/$kind-players.png"
        done
        xdotool key Escape
        shot from-players
        xdotool key Escape
        shot players-again
        visit settings-again 1187 29
        visit game-again 75 29
        for pair in demos:1070 editor:1130 settings:1187 quit:1244; do
            menu_move "${pair#*:}" 29
            sleep 1.25
            import -window "$win" "$out/$kind-hint-${pair%:*}.png"
        done
        compare_panel game vote different
        compare_panel game game-again same
        compare_panel game controls same 345x28+150+16
        compare_panel playing controls different 345x28+150+16
        compare_panel controls cancelled same
        compare_panel controls playing different
        compare_panel controls reopened same
        compare_panel controls players different
        compare_panel players from-players different
        compare_panel players players-again same
        compare_panel controls settings-again same
        magick "$out/$kind-capture.png" -crop 250x26+761+371 +repage \
            -fx 'g>r+0.21 && g>b+0.21 ? 1 : 0' -format '%[fx:mean]\n' info: |
            awk '{ok = $1 > 0.5} END {exit !ok}'
        exit
    fi
    visit players 194 29
    visit server 330 29
    visit servers 470 29
    if [[ ${COUNTRY_TOUR:-0} == 1 ]]; then
        visit flag 1206 504
        xdotool key Home
        shot flag-home
        visit flag-scroll 725 400 5
        xdotool key Escape
        shot flag-cancel
        visit pause-lan 160 60
        visit pause-favorites 263 60
        visit pause-internet 62 60
        exit
    fi
    visit ghosts 608 29
    visit vote 738 29
    visit return 75 29
    if [[ ${PAGE_TOUR:-0} == 1 ]]; then
        visit settings 1187 29
    else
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
fi
if [[ ${COUNTRY_TOUR:-0} == 1 ]]; then
    xdotool key p
    sleep 7
    visit internet 114 28
    visit flag 1206 472
    xdotool key Home
    shot flag-home
    visit flag-scroll 724 620 5
    xdotool key Page_Down
    shot flag-page
    xdotool key Escape
    shot flag-cancel
    visit flag-reopen 1206 472
    visit flag-outside 1184 30
    visit flag-again 1206 472
    xdotool key Home
    sleep .7
    visit flag-picked 554 514
    if [[ $kind == rivive ]]; then
        command_line() {
            xdotool type --delay 35 -- "$1"
            xdotool key Return
            sleep .35
        }
        xdotool key F1
        sleep .5
        command_line br_filter_country_index
        command_line 'ui_mousesens 50'
        command_line 'ui_smooth_scroll_time 0'
        xdotool key F1
        sleep .5
        menu_click 1206 472 1 50
        xdotool key End
        sleep .3
        menu_move 724 620 50
        xdotool keydown Alt_L click 4 sleep .25 keyup Alt_L
        sleep .4
        import -window "$win" "$out/$kind-flag-alt.png"
        # Four rows up from the end, the first visible flag is Romania.
        menu_click 554 514 1 50
        xdotool key F1
        sleep .5
        command_line br_filter_country_index
        xdotool key F1
        sleep .5
        menu_click 1206 472 1 50
        # Home and Right must land in separate updates; Home has priority.
        xdotool key Home
        sleep .3
        xdotool key Right
        sleep .3
        xdotool key Return
        sleep .4
        menu_click 300 759 1 50
        xdotool type --delay 50 -- 'localhost:8314'
        xdotool key ctrl+r
        sleep 2
        xdotool key F1
        sleep .5
        command_line 'br_location as:cn'
        command_line ui_server_address
        command_line dump_local_console
        command_line quit
        wait "$game"
        grep -E 'br_filter_country_index +20$' share/rivive/dumps/local_*.txt
        grep -E 'br_filter_country_index +642$' share/rivive/dumps/local_*.txt
        grep -E 'ui_server_address +localhost:8314$' share/rivive/dumps/local_*.txt
        python3 - <<'PY'
import json
prefs = json.load(open("cfg/rivive/settings.json"))
for k, expected in {"br_filter_country": 1, "br_filter_country_index": 784,
                    "br_location": "as:cn", "ui_mousesens": 50, "ui_smooth_scroll_time": 0}.items():
    assert prefs[k] == expected, (k, prefs[k], expected)
PY
    fi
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
    visit types 1186 555
    visit type 1050 588
    visit reset 1050 588 2
    visit countries 1050 555
    visit country 1020 586
    visit country-reset 1020 586 2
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
    visit players-scrolled 1100 490 5
    xdotool key F6
    shot after-f6
    visit copy 1100 321
    visit filters 1020 195
    for pair in tab:Tab friends-tab:Tab shift-tab:shift+Tab focus:ctrl+f exclude:ctrl+shift+x; do
        xdotool key "${pair#*:}"
        shot "${pair%:*}"
    done
    exit
fi
if [[ ${CUSTOM_BINDS_TOUR:-0} == 1 ]]; then
    xdotool key F1
    sleep .8
    for command in 'bind j "+jump; +hook"' 'bind w "+toggle cl_dummy_hammer 1 0"' 'bind r "+show_chat; chat all /c "'; do
        xdotool type --delay 50 -- "$command"
        xdotool key Return
        sleep .4
    done
    xdotool key F1
    sleep .6
fi
if [[ ${PAUSE_TOUR:-0} != 1 ]]; then xdotool key s; fi
sleep 1
if [[ ${CUSTOM_BINDS_TOUR:-0} == 1 ]]; then
    visit controls 1180 380
    xdotool type --delay 80 -- hook
    shot unfocused
    xdotool key Page_Down
    shot page
    # Hold the modifier before starting capture. Mouse2 alone must retain +hook.
    xdotool keydown ctrl
    visit capture-mouse 886 384
    xdotool mousedown 3
    shot held
    xdotool mouseup 3
    sleep .4
    xdotool keyup ctrl
    shot released
    visit search 200 746
    xdotool type --delay 85 -- chat
    shot chat
    xdotool key Tab
    shot next
    xdotool keydown shift sleep .15 key Tab sleep .2 keyup shift
    shot previous
    menu_move 500 410
    xdotool click --repeat 6 --delay 90 4
    sleep .6
    visit outside 1028 96
    visit restored 1028 96
    xdotool type --delay 85 -- x
    shot blurred
    xdotool keydown ctrl sleep .15 key f sleep .2 keyup ctrl
    sleep .5
    xdotool type --delay 90 -- '+jump;'
    sleep .6
    shot chain
    visit capture-chain 885 694
    xdotool key l
    shot moved
    xdotool key Escape
    sleep .6
    xdotool key F1
    sleep .8
    xdotool type --delay 50 quit
    xdotool key Return
    wait "$game"
    if [[ $kind == ddnet ]]; then
        grep -Fx 'bind l "+jump; +hook"' settings_ddnet.cfg
        grep -Fx 'bind w "+toggle cl_dummy_hammer 1 0"' settings_ddnet.cfg
        grep -Fx 'bind r "+show_chat; chat all /c "' settings_ddnet.cfg
        grep -Fx 'bind ctrl+mouse2 "+show_chat; chat all /c "' settings_ddnet.cfg
        grep -Fx 'bind mouse2 "+hook"' settings_ddnet.cfg
        if grep -E '^bind (i|j) ' settings_ddnet.cfg; then exit 1; fi
    else
        python3 - <<'PY'
import json
binds = json.load(open("cfg/rivive/settings.json"))["binds"]
assert binds["l"] == "+jump; +hook", binds
assert binds["w"] == "+toggle cl_dummy_hammer 1 0", binds
assert binds["ctrl+mouse2"] == binds["r"] == "+show_chat; chat all /c ", binds
assert "mouse2" not in binds and "j" not in binds and binds["i"] == "", binds
assert binds["t"] == "+show_chat; chat all", binds
PY
    fi
    exit
fi
if [[ ${CHAT_BINDS_TOUR:-0} == 1 ]]; then
    visit controls 1180 380
    for pair in j:384 l:421; do
        key=${pair%:*}
        visit "capture-$key" 886 "${pair#*:}"
        xdotool key "$key"
        shot "assigned-$key"
    done
    visit add 746 384
    xdotool key Escape
    shot cancelled
    visit add-again 746 384
    xdotool key z
    shot additional
    visit removed 886 414 3
    visit reset 942 748
    xdotool key Escape
    shot kept
    xdotool key Escape
    sleep .5
    xdotool key F1
    sleep .7
    xdotool type --delay 35 quit
    xdotool key Return
    wait "$game"
    # Check the inline key reader, not just the saved command. Text and
    # the cursor can cover part of the green background.
    for pair in capture-j:371 capture-l:408 add:400 cancelled:400; do
        image="$out/$kind-${pair%:*}.png"
        magick "$image" -crop "250x26+761+${pair#*:}" +repage \
            -fx 'g>r+0.21 && g>b+0.21 ? 1 : 0' -format '%[fx:mean]\n' info: |
            awk -v state="${pair%:*}" '{ok = (state == "cancelled" ? $1 < 0.05 : $1 > 0.5)} END {exit !ok}'
    done
    if [[ $kind == ddnet ]]; then
        grep -Fx 'bind j "+show_chat; chat all /c "' settings_ddnet.cfg
        grep -Fx 'bind l "+show_chat; chat all /"' settings_ddnet.cfg
        if grep -Fx 'bind z "+show_chat; chat all /c "' settings_ddnet.cfg; then exit 1; fi
    else
        python3 - <<'PY'
import json
binds = json.load(open("cfg/rivive/settings.json"))["binds"]
assert binds["j"] == "+show_chat; chat all /c ", binds
assert binds["l"] == "+show_chat; chat all /", binds
assert binds["i"] == binds["slash"] == "", binds
assert binds.get("z") != "+show_chat; chat all /c ", binds
PY
    fi
    exit
fi
if [[ ${PAGE_TOUR:-0} == 1 ]]; then
    # PageDown in DDNet's resolution list can change the window to 320x240.
    # Exercise graphics last so the next tab is never clicked at the old scale.
    for pair in general:1 tee:3 controls:5 ddnet:8 graphics:6; do
        tab=${pair%:*}
        visit "$tab" 1180 "$((140 + ${pair#*:} * 48))"
        for key in Page_Down Page_Up; do
            menu_move 730 440
            sleep .15
            xdotool key "$key"
            sleep .55
            shot "$tab-$key"
        done
        visit "$tab-down" 730 440 5
        visit "$tab-up" 730 440 4
    done
    xdotool key Escape
    shot back
    exit
fi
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
            menu_move 420 340
            keyshot player-down Page_Down
            visit country-search 140 748
            xdotool type --delay 35 UA
            shot country-ua
            keyshot player-ua Return
            keyshot player-dummy-tab F7
            visit country-dummy 470 580
            keyshot player-main-tab F7 ;;
        tee)
            keyshot tee-down Page_Down
            pages tee-down 2
            keyshot tee-up Page_Up
            keyshot tee-back Page_Up
            visit tee-colors 56 220
            keyshot tee-after-f6 F6
            visit skins-favorites 426 748
            visit skins-all 426 748
            keyshot tee7 F4
            visit tee7-dummy 390 86
            visit tee7-main 160 86
            keyshot tee7-after-f6 F6
            visit skins7-edit 390 120
            for n in {0..5}; do visit "skins7-part-$n" "$((126+173*n))" 164; done
            keyshot skins7-save ctrl+s
            xdotool type --delay 40 TourSkin
            keyshot skins7-saved Return
            keyshot skins7-delete Delete
            dismiss
            keyshot tee-back6 F4 ;;
        appearance)
            colors hud 440 410 450
            keyshot appearance-down Page_Down
            keyshot appearance-back Page_Up ;;
        controls)
            visit bindings-reset 900 745
            dismiss
            visit bindings-key 886 384
            dismiss
            shot bindings-cancel
            visit bindings-add 746 384
            keyshot bindings-assigned z
            visit bindings-remove 1024 414
            visit bindings-search 200 746
            xdotool type --delay 85 chat
            shot bindings-results
            keyshot bindings-next Tab
            visit bindings-clear 550 746
            menu_move 240 515
            xdotool click --repeat 12 --delay 55 5
            shot controls-scroll
            menu_move 240 515
            xdotool click --repeat 12 --delay 55 4
            shot controls-top ;;
        graphics)
            colors graphics 390 254
            keyshot graphics-down Page_Down
            keyshot graphics-up Page_Up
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
