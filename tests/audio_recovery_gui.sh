#!/usr/bin/env bash
# Simulate a permanently failed first PCM. Only a new stream can write audio.
set -euo pipefail
binary=$(realpath "${1:-./rivive}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
export HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" ALSA_CONFIG_PATH="$work/alsa.conf"
echo 'pcm.!default { type null }' >alsa.conf
cc -shared -fPIC -x c - -o fault.so -ldl <<'C'
#define _GNU_SOURCE
#include <alsa/asoundlib.h>
#include <dlfcn.h>
#include <stdio.h>
static int opens;
int snd_pcm_open(snd_pcm_t **pcm, const char *name, snd_pcm_stream_t stream, int mode) {
    typeof(snd_pcm_open) *next = dlsym(RTLD_NEXT, "snd_pcm_open");
    int result = next(pcm, name, stream, mode);
    if (!result) ++opens;
    return result;
}
int snd_pcm_poll_descriptors_revents(snd_pcm_t *pcm, struct pollfd *fds, unsigned n, unsigned short *out) {
    typeof(snd_pcm_poll_descriptors_revents) *next = dlsym(RTLD_NEXT, "snd_pcm_poll_descriptors_revents");
    if (opens != 1) return next(pcm, fds, n, out);
    *out = POLLERR;
    return 0;
}
snd_pcm_sframes_t snd_pcm_writei(snd_pcm_t *pcm, const void *buf, snd_pcm_uframes_t n) {
    typeof(snd_pcm_writei) *next = dlsym(RTLD_NEXT, "snd_pcm_writei");
    static int resumed;
    snd_pcm_sframes_t written = next(pcm, buf, n);
    if (!resumed && opens == 2 && written > 0) {
        resumed = 1;
        fprintf(stderr, "PCM resumed\n");
    }
    return written;
}
C
timeout -k 2s 25s xvfb-run -a -s '-screen 0 1440x900x24' bash -seu -- "$binary" <<'GUI'
LD_PRELOAD="$PWD/fault.so" "$1" --no-http >game.log 2>&1 &
game=$!
trap 'kill "$game" 2>/dev/null || true' EXIT
for attempt in {1..150}; do
    grep -q 'PCM resumed' game.log && break
    kill -0 "$game"
    sleep .1
done
grep -m1 POLLERR game.log
test "$(grep -c POLLERR game.log)" = 1
grep 'PCM resumed' game.log
GUI
