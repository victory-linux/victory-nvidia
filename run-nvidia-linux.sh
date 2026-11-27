#!/usr/bin/env bash
# Linux launcher for trustno1-coder/VIctory-NVIDIA (foxhound base) under GE-Proton's wine +
# vkd3d-proton: the Wine setup of victory-linux-av/run-linux.sh and the switches of this repo's
# scripts/play-foxhound.ps1 (Series X, native 1440p, no frame cap), without DLSS/frame generation.
# usage: run-nvidia-linux.sh <game exe> [log.log]    any VICTORY_* set before overrides.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
game="${1:?usage: run-nvidia-linux.sh <game exe> [log.log]}"
log="${2:-$here/victory-nvidia-linux-run.log}"
case "$log" in *.log) ;; *) echo "the log must be a .log file" >&2; exit 2 ;; esac
[ -f "$game" ] || { echo "no game executable at: $game" >&2; exit 2; }

proton="${PROTON_DIR:-$HOME/.local/share/Steam/compatibilitytools.d/GE-Proton11-14-x86_64}"
wine="$proton/files/bin/wine"
exe="${EXE:-$here/target/x86_64-pc-windows-msvc/release/victory.exe}"
export WINEPREFIX="${WINEPREFIX:-$HOME/.local/share/victory-prefix/pfx}"
[ -x "$wine" ] && [ -f "$exe" ] || { echo "missing wine ($wine) or build ($exe)" >&2; exit 1; }

export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-d3d12,d3d12core,dxgi,d3d11=n}"
export WINEDEBUG="${WINEDEBUG:--all}"
export VKD3D_DEBUG="${VKD3D_DEBUG:-warn}"
export VKD3D_DISABLE_EXTENSIONS="${VKD3D_DISABLE_EXTENSIONS:-VK_NV_raw_access_chains}"
export VKD3D_CONFIG="${VKD3D_CONFIG:-fault}"
# Its own vkd3d and translation caches, apart from victory-linux-av's.
export VKD3D_SHADER_CACHE_PATH="${VKD3D_SHADER_CACHE_PATH:-$HOME/.cache/victory-nvidia-vkd3d}"
mkdir -p "$VKD3D_SHADER_CACHE_PATH"

set_default() { local k="$1"; [ -n "${!k:-}" ] || export "$k=$2"; }
# scripts/play-foxhound.ps1's settings
for kv in THIN=1 JOIN_PARTS=8 RELAY=2 RELAY_COPY=1 WIDE_BACK=1 CARD_REHASH_RUNS=1 JOIN_COPIES=1 \
          CARD_STEPS=2 CARD_AWAKE=1 CARD_BUFFERS_MIN_KB=64 INDIRECT_WINDOW=1 INDIRECT_BATCH=2 \
          UPLOAD_AHEAD=1 SHOW_AFTER=1 MAP_THREADS=1 WC_NO_BACK=1 WC_NO_BACK_MIN_KB=1024 \
          SOFT_VIEWS=copies TEXTURE_POOL=1 RIPE_BLOCKS=0 TEXTURE_NO_WAIT=1 TEXTURE_CATCHUP=0 \
          TEXTURE_STAGE_MS=16 LEVELS_ON_DEMAND=0 PRELUDE_UPLOADS=1 SHOW_NEW_LATER=1 POOL_SMALL=0 \
          TABLED_REREAD=1 QUEUE_HOST_TEXTURES=0 HEAP_SYNC_FIRST=1 SYNC_IN_PLACE=1 SPANS_QUICK=1 \
          SYNC_FINE=1 HEAP_SYNC_AT_SUBMIT=1 AMBIENT=0.8 AMBIENT_AIR=1.5 AMBIENT_SPECULAR=1 \
          EARLY_DEPTH=1 LEAVE_OUT=02384a60fda6f2d0,731a39171b568298 PIPELINE_BOOK=1 \
          NATIVE_1440P=1 FRAME_INTERVAL_US=1000; do
  set_default "VICTORY_${kv%%=*}" "${kv#*=}"
done
set_default VICTORY_CACHE_DIR 'C:\users\steamuser\AppData\Local\VIctory\cache-nvidia'

echo "victory: $exe"; echo "game: $game"; echo "log: $log"
env | grep -E '^(VICTORY_|VKD3D_|WINEDLL)' | sort
"$wine" "$exe" run "$game" --console "${CONSOLE:-series-x}" --execute >"$log" 2>&1
