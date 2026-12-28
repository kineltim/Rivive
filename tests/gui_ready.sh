#!/usr/bin/env bash
# The window appears before the renderer finishes loading fonts and textures.
# Wait for the first drawn frame on this test's own virtual display.
wait_for_frame() {
    local win=$1 game=$2
    for _ in {1..120}; do
        kill -0 "$game" 2>/dev/null || return 1
        if magick import -window "$win" -resize '32x20!' -colorspace gray -format '%[fx:mean]' info: 2>/dev/null |
            awk 'BEGIN{ok=0} $1>0.015 {ok=1} END{exit !ok}'; then
            return 0
        fi
        sleep .2
    done
    echo "No rendered frame on $DISPLAY" >&2
    return 1
}

# The clients consume relative mouse deltas at the default UI sensitivity
# of 200 percent. Start at a known corner before moving to a pixel target.
menu_move() {
    local x=$1 y=$2 sens=${3:-200}
    xdotool mousemove_relative -- -8192 -8192
    sleep .07
    xdotool mousemove_relative -- "$((x * 100 / sens))" "$((y * 100 / sens))"
    sleep .09
}
menu_click() {
    menu_move "$1" "$2" "${4:-200}"
    xdotool mousedown "${3:-1}" sleep .1 mouseup "${3:-1}"
    sleep .2
}

# While a button is held the whole path matters. Avoid a detour via (0,0).
menu_drag() {
    local x=$1 y=$2 dst_x=$3 dst_y=$4 button=${5:-1} sens=${6:-200}
    menu_move "$x" "$y" "$sens"
    xdotool mousedown "$button"
    sleep .2
    xdotool mousemove_relative -- "$((dst_x * 100 / sens - x * 100 / sens))" "$((dst_y * 100 / sens - y * 100 / sens))"
    sleep .2
    xdotool mouseup "$button"
    sleep .3
}
