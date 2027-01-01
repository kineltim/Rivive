#!/usr/bin/env bash
# Exercise the Linux dropdown without requiring Wine or a Windows GPU.
set -euo pipefail
bin=$(realpath "${1:?path to Linux rivive}")
out=$(realpath -m "${2:?screenshot directory}")
mkdir -p "$out"
if [[ ${3:-} != isolated ]]; then
    unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
    exec xvfb-run -a -n "${XVFB_SERVER:-218}" -s '-screen 0 1280x800x24' bash "$0" "$bin" "$out" isolated
fi
source "$(dirname "$0")/gui_ready.sh"
unset WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
for var in "${!XDG_@}"; do unset "$var"; done
work=$(mktemp -d)
cd "$work"
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" \
    XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/share" ALSA_CONFIG_PATH="$work/alsa.conf"
echo 'pcm.!default { type null }' >"$ALSA_CONFIG_PATH"
mkdir -p cfg/rivive windows/angle .var/app/tw.ddnet.ddnet/data/ddnet
echo 'player_name WineTest' >.var/app/tw.ddnet.ddnet/data/ddnet/settings_ddnet.cfg
echo '{"ru":true,"cl_menu_map":"","ui_settings_page":6,"gfx_fullscreen":0,"gfx_screen_width":1280,"gfx_screen_height":800}' >cfg/rivive/settings.json
cp "$bin" rivive
touch windows/rivive.exe windows/angle/{libEGL,libGLESv2}.dll
cat >wine <<'EOF'
#!/usr/bin/env bash
set -eu
[[ $PWD == "$HOME/windows" && $1 == ./rivive.exe && $RIVIVE_REQUIRE_BACKEND == 1 ]]
profile="$HOME/.var/app/tw.ddnet.ddnet/data/ddnet"
[[ $RIVIVE_WINE == 1 && $RIVIVE_WINE_DDNET == "Z:${profile//\//\\}" ]]
cmp "$profile/settings_ddnet.cfg" "$HOME/cfg/rivive/settings_ddnet.cfg"
echo "$RIVIVE_BACKEND" >>"$HOME/launches"
EOF
chmod +x wine
PATH="$work:$PATH" ./rivive --mute >"$out/client.log" 2>&1 &
game=$!
trap 'kill "$game" 2>/dev/null || true; wait "$game" || true; rm -rf "$work"' EXIT
win=$(timeout 45 xdotool search --sync --onlyvisible --pid "$game" --name Rivive | head -1)
xdotool windowfocus "$win" windowmove "$win" 0 0
wait_for_frame "$win" "$game"
sleep .5
xdotool key s
sleep 1
click() {
    menu_move "$1" "$2"
    sleep .2
    xdotool mousedown 1
    sleep .18
    xdotool mouseup 1
    sleep .6
}
click 1180 428
for api in 11 12; do
    click 310 329
    import -window "$win" "$out/menu-$api.png"
    click 310 "$((436 + (api - 11) * 27))"
    import -window "$win" "$out/selected-$api.png"
    click 310 370
    kill -0 "$game"
done
diff -u <(printf 'dx11\ndx12\n') launches
