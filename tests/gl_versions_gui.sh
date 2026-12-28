#!/usr/bin/env bash
# Mesa/llvmpipe: exercise native EGL requests, rollback and saved preferences.
set -euo pipefail
cd "$(dirname "$0")/.."
binary=$(realpath "${1:-./rivive}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
mkdir -p cfg/rivive
env -i PATH="$PATH" HOME="$work" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/cfg" \
    XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/data" LIBGL_ALWAYS_SOFTWARE=1 \
    GALLIUM_DRIVER=llvmpipe RIVIVE_REQUIRE_BACKEND=1 \
    timeout -k 3s 90s xvfb-run -n 268 -s '-screen 0 1280x800x24 -noreset -nolisten tcp' \
    bash -seu -- "$binary" <<'GUI'
binary=$1
config=cfg/rivive/settings.json
run() {
    "$binary" --mute >client.log 2>&1 &
    game=$!
    trap 'cat client.log; kill "$game" 2>/dev/null || true' EXIT
    win=$(timeout 12 xdotool search --onlyvisible --sync --pid "$game" --name 'Rivive - DDNet Rust' | head -1)
    xdotool windowfocus "$win"
    timeout 15 bash -c 'until grep -q "Rivive presentation:" client.log; do sleep .1; done'
    sleep .5
    xdotool key F1
    sleep .4
    xdotool type --delay 35 'quit'
    xdotool key Return
    wait "$game"
    trap - EXIT
    grep 'Rivive' client.log
    # Xvfb's software EGL config may require MIN_SWAP_INTERVAL=1.
    grep -qE 'Rivive presentation: (Immediate|Fifo),' client.log
    python3 - "$config" "$@" <<'PY'
import json, sys
config = json.load(open(sys.argv[1]))
assert config["gfx_backend"] == sys.argv[2]
assert [config["gfx_gl_" + k] for k in ("major", "minor", "patch")] == [int(sys.argv[3]), int(sys.argv[4]), 0]
assert config["gfx_driver_is_blocked"] == 0
assert config["gfx_3d_texture_analysis_ran"] == 1
PY
}
export MESA_GL_VERSION_OVERRIDE=4.1
echo '{"gfx_backend":"OpenGL","gfx_gl_major":4,"gfx_gl_minor":1,"gfx_gl_patch":2,"gfx_vsync":0}' >"$config"
run OpenGL 4 1
grep -F 'requesting 4.1 context' client.log
export MESA_GL_VERSION_OVERRIDE=3.3
run OpenGL 3 3
grep -F 'retrying with 3.3' client.log
# An unsupported request should fail at EGL creation, before adapter checks.
grep -F 'OpenGL: creating window surface' client.log
run OpenGL 3 3
if grep -E 'retrying|analysis passed' client.log; then exit 1; fi
echo '{"gfx_backend":"OpenGL","gfx_gl_major":4,"gfx_gl_minor":1,"gfx_driver_is_blocked":1,"gfx_vsync":0}' >"$config"
run OpenGL 3 3
grep -F 'no longer blocked' client.log
export MESA_GLES_VERSION_OVERRIDE=3.1
echo '{"gfx_backend":"OpenGL ES","gfx_gl_major":3,"gfx_gl_minor":2,"gfx_vsync":0}' >"$config"
run 'OpenGL ES' 3 1
grep -F 'retrying with 3.1' client.log
grep -F 'OpenGL ES: creating window surface' client.log
export MESA_GLES_VERSION_OVERRIDE=3.0
run 'OpenGL ES' 3 0
grep -F 'retrying with 3.0' client.log
# Neither desktop GL nor Vulkan is usable. A temporary GLES fallback must
# leave the requested desktop version intact for a subsequent driver update.
unset RIVIVE_REQUIRE_BACKEND
export MESA_GL_VERSION_OVERRIDE=3.0 VK_DRIVER_FILES="$PWD/no-vulkan.json"
echo '{"gfx_backend":"OpenGL","gfx_gl_major":4,"gfx_gl_minor":1,"gfx_vsync":0}' >"$config"
run OpenGL 4 1
grep -F 'OpenGL unavailable, using OpenGL ES' client.log
export MESA_GL_VERSION_OVERRIDE=4.1
run OpenGL 4 1
grep -F 'requesting 4.1 context' client.log
GUI
