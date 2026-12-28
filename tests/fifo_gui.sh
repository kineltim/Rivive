#!/usr/bin/env bash
# Linux console input and cached name, in an isolated profile.
set -euo pipefail
bin=$(realpath "${1:-target/release/rivive}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
mkdir -p cfg/rivive
echo '{"cl_input_fifo":"test","name":"","steam_name":"Runner","ru":true,"cl_menu_map":""}' >cfg/rivive/settings.json
echo 'pcm.!default { type null }' >alsa.conf
env -i PATH="$PATH" HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" \
    XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/share" XDG_STATE_HOME="$work/state" \
    ALSA_CONFIG_PATH="$work/alsa.conf" RIVIVE_BACKEND=gles LIBGL_ALWAYS_SOFTWARE=1 LP_NUM_THREADS=3 \
    xvfb-run -a -n 254 -s '-screen 0 1280x800x24 -nolisten tcp' timeout 30 bash -seu -- "$bin" <<'GUI'
"$1" --mute >out.log 2>&1 &
game=$!
trap 'kill "$game" 2>/dev/null || true' EXIT
pipe=cfg/rivive/pipes/test
for attempt in {1..100}; do
    [[ -p $pipe ]] && break
    sleep .1
done
[[ -p $pipe && $(stat -c %a "$pipe") == 600 ]]
printf 'steam_name; player_name\nplayer_name NewName\nplayer_name\ndump_local_console\nreset cl_input_fifo\nquit\n' >"$pipe"
for attempt in {1..100}; do
    [[ -e $pipe ]] || break
    sleep .1
done
[[ ! -e $pipe ]]
grep -hE '^steam_name +Runner$' share/rivive/dumps/local_*.txt
grep -hE '^player_name +NewName$' share/rivive/dumps/local_*.txt
kill -0 "$game"
GUI
