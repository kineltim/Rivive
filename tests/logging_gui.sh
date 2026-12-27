#!/usr/bin/env bash
# Exercise all three output filters across restarts in a private profile.
set -euo pipefail
cd "$(dirname "$0")/.."
binary=$(realpath "${1:-./rivive}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" XDG_DATA_HOME="$work/data"
export XDG_CACHE_HOME="$work/cache" LC_ALL=C ALSA_CONFIG_PATH="$work/alsa.conf"
printf 'pcm.!default { type null }\n' >"$ALSA_CONFIG_PATH"
mkdir -p cfg/rivive
timeout -k 3s 60s xvfb-run -n 366 -a -s '-screen 0 1440x900x24 -noreset -nolisten tcp' bash -seu -- "$binary" <<'GUI'
binary=$1
run() {
    cat >cfg/rivive/logging.cfg
    "$binary" --name Runner >"$1.stdout" 2>"$1.stderr" &
    game=$!
    trap 'kill "$game" 2>/dev/null || true' EXIT
    win=$(timeout 12 xdotool search --onlyvisible --sync --name 'Rivive - DDNet Rust' | head -1)
    xdotool windowfocus "$win"
    sleep .8
    xdotool key F1
    sleep .4
    xdotool type --delay 35 'exec logging.cfg'
    xdotool key Return
    wait "$game"
    trap - EXIT
}
log=data/rivive/logs/client.log
run first <<'CFG'
logfile client.log
loglevel 2
stdout_output_level -3
exit
CFG
test ! -e "$log"
run second <<'CFG'
echo fileonly
password test_private_value
console_output_level -3
stdout_output_level 0
echo external
reset console_output_level
dump_local_console
exit
CFG
grep -q 'T client: command: echo' "$log"
grep -q 'I client: fileonly' "$log"
grep -q 'I client: external' "$log"
grep -q 'I client: external' second.stdout
grep -q '^fileonly$' data/rivive/dumps/local_*.txt
if grep -q '^external$' data/rivive/dumps/local_*.txt || grep -q fileonly second.stdout ||
    grep -q test_private_value "$log" second.stdout; then exit 1; fi
run third <<'CFG'
echo appended
logappend 0
exit
CFG
grep -q fileonly "$log"
grep -q appended "$log"
run fourth <<'CFG'
echo replaced
exit
CFG
grep -q replaced "$log"
if grep -q appended "$log"; then exit 1; fi
echo 'Console, stdout, logfile, append and truncate passed'
GUI
