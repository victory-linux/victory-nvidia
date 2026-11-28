#!/usr/bin/env bash
# Runs VIctory (this tree's victory.exe) on Linux under Proton, NVIDIA cards.
#
#   VICTORY_GAME_DIR=/path/to/your/dump ./linux/victory-launch.sh [--no-enter] [victory play options]
#
# VICTORY_GAME_DIR  your own dump of the title (game_scarlett_master.exe).
# VICTORY_BIN       the folder with victory.exe, d3d12.dll and d3d12core.dll (vkd3d-proton master,
#                   see linux/README.md), libunwind.dll for a build of this tree. Default: the dump
#                   itself; a folder of its own leaves the dump untouched (the title is then started
#                   by its Windows path).
# VICTORY_WORK      where the Wine prefix and logs live (default ~/.local/share/victory-nvidia).
# VICTORY_EXE       which exe in VICTORY_BIN to run (default victory.exe).
# VICTORY_RUNLOG    where the launcher's output goes (default $VICTORY_WORK/last-run.log).
# WINEDEBUG         Wine's channels (default -all,err+vulkan).
# PROTONPATH        the Proton to use (default: Proton-CachyOS from the system package).
# VICTORY_FG=1      frame generation made ready at start (the F1 menu then turns it on or off live;
#                   without it, turning it on in F1 restarts the game once).
# --no-enter        do not press Enter at the profile screen.
set -u
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
GAME_DIR=${VICTORY_GAME_DIR:?set VICTORY_GAME_DIR to the folder of your dump}
WORK=${VICTORY_WORK:-$HOME/.local/share/victory-nvidia}
mkdir -p "$WORK"
LOGDIR=$WORK/prefix/drive_c/users/steamuser/AppData/Local/victory/logs
RUNLOG=${VICTORY_RUNLOG:-$WORK/last-run.log}

export WINEPREFIX=$WORK/prefix
export GAMEID=umu-default
export PROTONPATH=${PROTONPATH:-/usr/share/steam/compatibilitytools.d/proton-cachyos-slr}
export PROTON_ENABLE_NVAPI=1                 # DLSS / Streamline through dxvk-nvapi
export PROTON_HIDE_NVIDIA_GPU=0
export VKD3D_CONFIG=${VKD3D_CONFIG-dxr}
export WINEDEBUG=${WINEDEBUG:--all,err+vulkan}   # keeps shader-compiler crashes visible
# vkd3d-proton master beside victory.exe, loaded instead of Proton's own (see linux/README.md).
export WINEDLLOVERRIDES="d3d12,d3d12core=n,b"
# Optional safety net (linux/spirv-fix-layer): repairs SPIR-V that older dxil-spirv emitted and
# that crashed NVIDIA's compiler. With vkd3d-proton master it has nothing to repair.
if [ -f "$HERE/spirv-fix-layer/VkLayer_VICTORY_spirv_fix.json" ]; then
    export VK_ADD_LAYER_PATH=$HERE/spirv-fix-layer
    export VK_INSTANCE_LAYERS=VK_LAYER_VICTORY_spirv_fix
fi

# The layer's settings. victory.exe clears VICTORY_* from its environment, and --set values do not
# survive a restart (F1 "SAVE AND RESTART"): they go into victory-settings.txt, read at every
# start. A value already there (chosen in the F1 menu) is never overwritten, except the keys file.
SETTINGS_DIR=$WORK/prefix/drive_c/users/steamuser/AppData/Local/victory
mkdir -p "$SETTINGS_DIR"
SETTINGS=$SETTINGS_DIR/victory-settings.txt
ensure_setting() {   # ensure_setting NAME VALUE: adds NAME=VALUE if NAME is not there
    grep -q "^$1=" "$SETTINGS" 2>/dev/null || printf '%s=%s\r\n' "$1" "$2" >> "$SETTINGS"
}
ensure_setting VICTORY_LEAVE_OUT 02384a60fda6f2d0,731a39171b568298
# Textures at 65 % of the VRAM budget (the launcher's default is 86): NVIDIA's Linux driver copes
# badly with VRAM oversubscription (runs at 4 fps, 150 ms on the GPU); with this margin and frame
# generation not made ready (the default, see VICTORY_FG below), less oversubscription.
ensure_setting VICTORY_TEXTURE_ROOM_PERCENT 65
# No warm-up restart on a new version's first start: under umu the original process's exit ends
# the Proton session and kills the restarted game.
ensure_setting VICTORY_WARMUP_RESTART 0

# Enter at the profile screen: the layer reads keys appended to this file (VICTORY_KEYS_FILE) and
# gives them to the title itself, keyboard and pad A, with or without focus.
KEYS_FILE=$WORK/keys.txt
: > "$KEYS_FILE"
KEYS_FILE_WIN="Z:$(printf '%s' "$KEYS_FILE" | tr '/' '\\')"
sed -i '/^VICTORY_KEYS_FILE=/d' "$SETTINGS" 2>/dev/null
printf '%s=%s\r\n' VICTORY_KEYS_FILE "$KEYS_FILE_WIN" >> "$SETTINGS"

AUTO_ENTER=1
ARGS=()
for a in "$@"; do
    if [ "$a" = "--no-enter" ]; then AUTO_ENTER=0; else ARGS+=("$a"); fi
done

BIN=${VICTORY_BIN:-$GAME_DIR}
cd "$BIN" || exit 1
if [ "$(readlink -f "$BIN")" = "$(readlink -f "$GAME_DIR")" ]; then
    GAME_EXE=game_scarlett_master.exe
else
    # Wine maps / to Z:.
    GAME_EXE="Z:$(readlink -f "$GAME_DIR" | tr '/' '\\')\\game_scarlett_master.exe"
fi
previous_log=$(ls -t "$LOGDIR"/*.log 2>/dev/null | head -1)
EXE=${VICTORY_EXE:-victory.exe}
# Frame generation is made ready only when asked for (victory play's default since upstream 8fc2254: a
# start with it ready but off held some PCs at 14 fps). VICTORY_FG=1: made ready at start.
FG_ARGS=()
[ "${VICTORY_FG:-0}" = 1 ] && FG_ARGS=(--framegen-ready)
umu-run "./$EXE" play "$GAME_EXE" "${FG_ARGS[@]}" "${ARGS[@]}" > "$RUNLOG" 2>&1 &
GAME_PID=$!

# Start-up: loads, the profile screen ("press Enter"), the intro cinematic, the world. The profile
# screen runs at hundreds of fps with about ten draws; the cinematic at ~30 fps; the world at more
# than 100 draws. Every 10 s the layer logs the title's memory activity ("title views ... last 10 s:
# N noted"): 0 means the title waits. For each start of the title (each new log), Enter is sent once
# per 10 s reading of 0 while the screen runs above 100 fps; nothing more for that start once the
# frame rate drops under 100 after a press (the cinematic is never skipped), the world loads, or
# after 5 minutes.
if [ "$AUTO_ENTER" = 1 ]; then
    (
        log=""; pressed_for=""; done_with=""; since=0
        while kill -0 $GAME_PID 2>/dev/null; do
            sleep 2
            newest=$(ls -t "$LOGDIR"/*.log 2>/dev/null | head -1)
            if [ -n "$newest" ] && [ "$newest" != "$previous_log" ] && [ "$newest" != "$log" ]; then
                log=$newest; pressed_for=""; since=$(date +%s)
            fi
            [ -z "$log" ] || [ "$log" = "$done_with" ] && continue
            [ $(( $(date +%s) - since )) -ge 300 ] && { done_with=$log; continue; }
            last=$(grep -a -oE 'host: [0-9.]+ fps, [0-9.]+ ms/frame.*[0-9]+ draws/frame' "$log" | tail -1)
            fps=$(printf '%s' "$last" | grep -oE '^host: [0-9]+' | grep -oE '[0-9]+$')
            draws=$(printf '%s' "$last" | grep -oE '[0-9]+ draws/frame' | cut -d' ' -f1)
            [ -z "$draws" ] && continue
            [ "$draws" -gt 100 ] && { done_with=$log; continue; }
            [ "$fps" -lt 100 ] && [ -n "$pressed_for" ] && { done_with=$log; continue; }
            idle=$(grep -a -E 'title views kept in the books alone' "$log" | tail -1)
            stamp=${idle:0:26}
            if [ "$fps" -ge 100 ] && [ -n "$stamp" ] && [ "$stamp" != "$pressed_for" ] \
               && printf '%s' "$idle" | grep -q 'last 10 s: 0 noted'; then
                echo Enter >> "$KEYS_FILE"
                pressed_for=$stamp
            fi
        done
    ) &
fi

wait $GAME_PID
