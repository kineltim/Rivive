#!/usr/bin/env bash
# End-to-end test of the shipped Vulkan executable. Every input event goes to
# a private virtual X display. Never reuse DISPLAY or the user's preferences.
set -euo pipefail
cd "$(dirname "$0")/.."
binary=$(realpath "${1:-./rivive}")
export fixtures="$PWD/assets"
export gui_ready="$PWD/tests/gui_ready.sh"
export DDNET_SERVER="$(realpath "${DDNET_SERVER:-../local-server/DDNet-Server}")"
test -x "$binary" && test -x "$DDNET_SERVER" || exit 1
mkdir -p "${2:-target/settings-gui}"
export artifacts="$(realpath "${2:-target/settings-gui}")" maps="$(realpath "$(dirname "$DDNET_SERVER")/data/maps")"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
for var in "${!XDG_@}"; do unset "$var"; done
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" XDG_DATA_HOME="$work/data"
export XDG_CACHE_HOME="$work/cache" LC_ALL=C ALSA_CONFIG_PATH="$work/alsa.conf"
printf 'pcm.!default { type null }\n' >"$ALSA_CONFIG_PATH"

# Keep links and file-manager launches inside the test environment.
mkdir -p "$work/bin"
cat > "$work/bin/xdg-open" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$1" >> "$HOME/opened"
STUB
chmod +x "$work/bin/xdg-open"
export PATH="$work/bin:$PATH"

# Start in a different display range from concurrent GUI suites. Older
# xvfb-run versions select the first free number before Xvfb locks it.
timeout -k 3s 260s xvfb-run -n "${XVFB_SERVER:-299}" -s '-screen 0 1280x1024x24 -noreset -nolisten tcp' bash -seu -- "$binary" <<'GUI'
binary=$1
mkdir -p "$XDG_CONFIG_HOME/rivive"
printf '{"gfx_display_all_video_modes":1,"cl_languagefile":"languages/russian.txt","ui_settings_page":0,"cl_refresh_rate":60}\n' >"$XDG_CONFIG_HOME/rivive/settings.json"
# Keep a child server's temporary storage inside the isolated test profile.
TMPDIR="$HOME" "$binary" --maps "$maps" --name Runner >game.log 2>&1 &
game=$!
stop_test_clients() {
    cp game.log "$artifacts/"
    if test -n "${guest:-}"; then kill "$guest" 2>/dev/null || true; fi
    # A failed GUI assertion can bypass the in-game disconnect command.
    while read -r child; do
        if test "$(readlink /proc/"$child"/exe)" = "$DDNET_SERVER"; then
            kill "$child" 2>/dev/null || true
        fi
    done < <(pgrep -P "$game" -x DDNet-Server || true)
    kill "$game" 2>/dev/null || true
}
trap stop_test_clients EXIT
for attempt in {1..100}; do
    win=$(xdotool search --onlyvisible --name 'Rivive - DDNet Rust' | head -1)
    if test -n "$win"; then break; fi
    sleep .1
done
test -n "$win" || { cat game.log; exit 1; }
xdotool windowfocus "$win" windowmove "$win" 0 0 windowsize "$win" 1280 800
source "$gui_ready"
wait_for_frame "$win" "$game" || { cat game.log; exit 1; }
snap() { sleep .4; timeout 10s import -window "$win" "$artifacts/$1.png"; }
click() { menu_click "$@"; }
press() { xdotool key "$1"; sleep .25; }
number() {
    click "$1" "$2"
    xdotool type --delay 85 -- "$3"
    snap "input-$1-$2"
    press Return
}
menu_move 670 252
snap menu
tab() { click 1187 $((140+$1*478/10)); }
press s
snap language
tab 1; snap general
click 53 131; click 53 165; snap dynamic
click 53 165; click 53 131
click 586 385; snap autorecord
click 586 385
press Page_Down; snap generalextra
click 610 384 # Pause video recording with demo playback after scrolling settles.
xdotool key Page_Up; sleep .3
click 258 647
grep -q '/rivive/themes$' opened
themes=data/rivive/themes
cp "$fixtures/themes/winter_day.map" "$themes/zzSnow_day.map"
cp "$fixtures/countryflags/JP.png" "$themes/zzSnow.png"
cp "$fixtures/themes/autumn_night.map" "$themes/zzLeaves_night.map"
cp "$fixtures/themes/newyear.map" "$themes/none.map"
xdotool key F5; sleep .4
xdotool key End; snap lasttheme
cp "$fixtures/themes/winter_night.map" "$themes/zzSnow_night.map"
cp "$fixtures/countryflags/DE.png" "$themes/zzSnow.png"
xdotool key F5; snap themepair
xdotool key Up; snap themenight
mv "$themes/zzLeaves_night.map" leaves.map
xdotool key F5; snap missingtheme
cp leaves.map "$themes/zzLeaves_night.map"
xdotool key F5; snap restoredtheme
rm "$themes/zzLeaves_night.map"
xdotool key F5; sleep .4
xdotool key Home; snap clearedtheme
cp leaves.map "$themes/zzLeaves_night.map"
xdotool key F5; sleep .4
# Opening the settings file only writes a snapshot if the file is absent.
mv cfg/rivive/settings.json initial-settings.json
click 258 747
python3 -c 'import json; assert json.load(open("cfg/rivive/settings.json"))["cl_menu_map"] == ""'
click 156 488; snap notheme
xdotool key Down; sleep .3
xdotool key Down; sleep .3
xdotool key Down; snap autumn
click 258 747; click 258 714; click 258 680
test -s cfg/rivive/settings.json
test -s data/rivive/ddnet-saves.txt
tab 2; snap player
xdotool key F7; snap dummyprofile
press ctrl+f
xdotool type --delay 85 -- '804'
click 94 214; snap dummycountry
xdotool key F7; sleep .3
click 258 158
xdotool type --delay 90 -- 'Oasis'
sleep .3
xdotool key Return
snap clan
click 185 747
sleep .25
xdotool type --delay 90 -- '643'
sleep .4
xdotool key Return
snap ru
tab 3; snap tee
xdotool key F4; snap tee7
xdotool key ctrl+f; sleep .25
xdotool type --delay 65 -- 'fox'
click 144 186; snap fox7
xdotool key F7; sleep .4
xdotool key ctrl+f; sleep .25
xdotool type --delay 65 -- 'bluekitty'
click 144 186; snap dummy7
click 415 126; snap editor7
click 168 126; snap basic7
xdotool key F7; sleep .4
xdotool key F4; sleep .4
click 53 219; click 365 316; snap colors
press ctrl+f
press ctrl+a
xdotool type --delay 65 -- 'blue'
snap skins
tab 4; snap hud
menu_move 300 550
xdotool key Page_Down; snap hudextra
xdotool key Page_Up; sleep .3
click 296 86; snap chat
number 145 358 120; snap chatnarrow
click 53 251; snap chatfriends
click 53 251; click 53 278; snap chatteam
click 53 278; click 53 305; snap chatclassic
click 53 305
click 475 86; snap name
click 645 86
click 85 198; click 85 251; snap hook
click 726 645; snap invert
click 439 602; snap tip
xdotool key Escape; sleep .3
click 995 86; snap laser
click 323 660; snap copied
click 323 700; snap reset
tab 5; snap controls
number 198 133 3; snap precise
click 340 686; snap binds
xdotool key Escape; sleep .38
click 232 686; press b; snap bound
# Adding a slot reveals the last binding. Reopen the tab at its initial offset.
tab 5
# Collapse Movement and Weapon to expose the Spectator controls.
click 480 646; click 480 707
menu_move 410 555
xdotool click --repeat 4 --delay 110 5
sleep .6
click 80 428; snap spectatorcontrols
tab 6; snap graphics
# An oversized preset must not expand the window beyond the virtual desktop.
click 815 120
xdotool getwindowgeometry --shell "$win" | grep -q '^WIDTH=1280$'
press shift+End
xdotool getwindowgeometry --shell "$win" | grep -q '^HEIGHT=800$'
press End; snap modesend
xdotool getwindowgeometry --shell "$win" | grep -q '^WIDTH=320$'
press Up
xdotool getwindowgeometry --shell "$win" | grep -q '^WIDTH=400$'
press Down
xdotool getwindowgeometry --shell "$win" | grep -q '^HEIGHT=240$'
press Page_Up
xdotool getwindowgeometry --shell "$win" | grep -q '^HEIGHT=1024$'
press Down
xdotool getwindowgeometry --shell "$win" | grep -q '^HEIGHT=960$'
press Down
xdotool getwindowgeometry --shell "$win" | grep -q '^HEIGHT=800$'
click 815 442; snap mode768
xdotool getwindowgeometry --shell "$win" | grep -q '^HEIGHT=768$'
click 815 400; snap mode800
xdotool getwindowgeometry --shell "$win" | grep -q '^HEIGHT=800$'
click 465 85; snap windowmodes
press End
xdotool getwindowgeometry --shell "$win" | grep -q '^HEIGHT=800$'
xdotool key Escape; sleep .3
click 53 141; snap samples
xdotool click 3; sleep .25
number 140 531 15; snap graphicsextra
# Select 1024x768, then restore 1280x800 from the same scrolled mode list.
menu_move 815 400
xdotool click --repeat 6 --delay 100 5
sleep .7
click 815 502; snap resized
xdotool getwindowgeometry --shell "$win" | grep -q '^WIDTH=1024$'
click 710 400; snap restored
xdotool getwindowgeometry --shell "$win" | grep -q '^HEIGHT=800$'
tab 7; snap sound
click 53 85; snap muted
click 53 85; click 53 192; snap levels
click 824 359; snap logscale
number 205 359 26; snap quieter
click 505 359; snap soundextra
tab 8; snap ddnet
menu_move 775 550
press Page_Down
click 780 672
xdotool type --delay 75 -- 'showall 1'
press Return
snap extendedprofile
tab 9; snap assets
click 300 85; click 430 214; snap game06
click 939 747
tab 10; snap credits
click 307 83
click 96 105
grep -q '^https://ddnet.org/releases/$' opened
grep -q '/rivive/assets/game$' opened
grep -q '^https://ddnet.org/staff$' opened
xdotool key Escape; sleep .4
press r
sleep .65
press j
sleep 2.4
server=$(pgrep -P "$game" -x DDNet-Server|head -1)
test -n "$server"
dir=$(readlink /proc/"$server"/cwd)
snap playing
port=$(awk '$1=="sv_port" {print $2}' "$dir/autoexec_server.cfg")
"$binary" --headless "127.0.0.1:$port" --maps "$maps" --name 'Ice Runner' --clan 'Glacier' --country 804 >guest.log 2>&1 &
guest=$!
sleep 1.4
xdotool keydown Tab; snap scoreboard
xdotool key Alt_L; sleep .4
# With both times unset, Ice Runner sorts before Runner.
xdotool mousemove_relative -- -76 -105; snap pointer
xdotool click 3; snap popup
xdotool mousemove_relative -- 15 26; sleep .2; xdotool click 1; snap friend
xdotool mousemove_relative -- 22 0; sleep .2; xdotool click 1; snap blocked
xdotool mousemove_relative -- 0 16; sleep .25; xdotool click 1; snap spectate
xdotool key Escape; snap locked
xdotool keyup Tab; snap followed
xdotool keydown Tab; sleep .4; xdotool click 2; snap middle
xdotool keyup Tab; sleep .33
xdotool key q; sleep .7
kill "$guest" 2>/dev/null || true
wait "$guest" || true
guest=
head -3 guest.log
xdotool key Escape; snap pause
click 194 29; snap roster
click 334 29; snap serverinfo
click 53 383; snap favorite
click 608 29; snap ghosts
click 177 762
grep -q '/rivive/ghosts$' opened
click 738 29; snap voting
click 77 29
click 1187 29; snap ingame
tab 9; click 128 85; click 165 227; snap comfort
click 430 227; snap entityset
tab 2; snap gameplayer
tab 5; click 886 384; snap livebind
xdotool key Escape; snap liveback
tab 8; snap layers
number 179 384 50; snap half
# DDNet: weapon and grenade prediction, input, smoothing and camera controls.
click 605 518; click 605 544
click 605 624; click 605 678; click 605 704; click 605 730
number 680 384 18
click 985 491; snap quickanti
menu_move 800 550
press Page_Down
sleep .4
number 685 476 40
number 685 502 85
number 685 529 2
snap prediction
press Page_Up
sleep .4
number 150 544 11
number 150 571 325
number 150 651 350
number 150 678 110
number 150 704 1200
click 90 625; snap quickcamera
tab 4; click 209 86; snap livehud
click 54 278 # Spectator cursor.
click 585 305; click 585 332; click 585 358
click 54 598 # Prediction time.
number 140 491 140; snap quickscale
menu_move 300 550
press Page_Down
sleep .4
# HUD extras: chat, audio, alerts, HUD, movement keys and hook lines in videos.
click 53 614; click 53 640; click 53 667; click 53 694
number 650 667 2
click 585 694; snap quickvideo
xdotool key Escape; snap resume
xdotool key F5; snap artwork
xdotool key F5; snap entities
xdotool key Escape; sleep .4
snap reopened
click 77 29; snap back
xdotool key ctrl+d; sleep .8
snap post
press Escape
press r
test ! -d "$dir"
if kill -0 "$game" 2>/dev/null; then xdotool key q; sleep .4; fi
if kill -0 "$game" 2>/dev/null; then xdotool key Return; fi
wait "$game"
cp game.log "$artifacts/"
trap - EXIT
settings="$HOME/cfg/rivive/settings.json"
grep -E 'ui_settings_page|cl_asset|^  "clan"|^  "country"|snd_volume|player_use_custom_color|player_color_body|snd_gun|friends' "$settings"
python3 - "$settings" "$port" <<'CHECK'
import json, sys
with open(sys.argv[1]) as file:
    prefs = json.load(file)
assert prefs["player7"]["skin"]["body"]["filename"] == "fox", prefs["player7"]
assert prefs["dummy7"] and prefs["dummy7"] != prefs["player7"], prefs["dummy7"]
assert prefs["dummy7"]["skin"]["body"]["filename"] == "kitty", prefs["dummy7"]
expected = {
    "cl_run_on_join": "showall 1", "cl_predict_dummy": 0,
    "cl_antiping_players": 2, "cl_antiping_weapons": False, "cl_antiping_grenade": 0,
    "cl_antiping_gunfire": 0, "cl_antiping_preinput": False, "cl_antiping_smooth": 1,
    "cl_prediction_margin": 18, "cl_antiping_limit": 40, "cl_antiping_percent": 85,
    "cl_predict_freeze": 2, "cl_smooth_zoom_time": 325, "cl_spec_auto_sync": 1,
    "cl_smooth_spectating_time": 350, "cl_multiview_sensitivity": 110,
    "cl_multiview_zoom_smoothness": 1200, "cl_spec_cursor": 0, "cl_spectator_mouseclicks": 0,
    "gfx_text_overlay": 15,
    "cl_showhud_player_position": 1, "cl_showhud_player_speed": 1,
    "cl_showhud_player_angle": 1, "cl_showpred": 1,
    "cl_asset_game": "game_06", "cl_assets_entities": "default",
    "clan": "Oasis", "country": 643, "dummy_country": 804, "player_use_custom_color": True,
    "cl_video_pausewithdemo": 0, "cl_video_showchat": 0, "cl_video_sound_enable": 0,
    "cl_video_show_important_alerts": 0, "cl_video_showhud": 1,
    "cl_video_show_direction": 2, "cl_video_show_hook_coll_other": 1,
    "snd_volume": 26, "snd_gun": 0, "ui_settings_page": 4,
    "snd_chat_volume": 30, "snd_game_volume": 30, "snd_background_music_volume": 30,
    "cl_dyncam": 0, "cl_dyncam_smoothness": 0, "cl_dyncam_stabilizing": 50,
    "cl_auto_demo_record": False,
    "cl_chat_width": 120, "cl_chat_size": 48, "cl_chat_old": 0,
    "cl_show_chat_friends": 0, "cl_show_chat_team_members_only": 0,
    "cl_hud_scale": 140,
    "cl_menu_map": "autumn", "cl_overlay_entities": 100,
    "sensitivity": 0.03, "window_size": [1280, 800],
    "gfx_screen_width": 1280, "gfx_screen_height": 800, "gfx_screen_refresh_rate": 60,
    "cl_laser_sg_inner_color": 1467241,
    "cl_show_hook_coll_own": 2, "cl_show_hook_coll_other": 2,
}
errors = [(key, prefs.get(key), value) for key, value in expected.items() if prefs.get(key) != value]
assert not errors, errors
assert prefs["player_color_body"] != 65408
assert prefs["binds"]["b"] == "+left", prefs["binds"]
assert "Ice Runner" in str(prefs["friends"])
assert f"127.0.0.1:{sys.argv[2]}" in prefs["favorites"], prefs["favorites"]
CHECK
case "${RIVIVE_BACKEND:-}" in
    gles) grep -q '^Rivive OpenGL ES: .* (.*OpenGL ES' game.log ;;
    *) grep -q '^Rivive Vulkan:' game.log ;;
esac
tail -5 game.log
GUI
