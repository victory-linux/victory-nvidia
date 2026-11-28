# Running it on Linux (NVIDIA)

What is needed, in order. Tested with Proton-CachyOS 11.0 and umu-launcher; other Protons should
work if their vkd3d-proton is replaced as below.

## 1. victory.exe, built for Windows from Linux

No Microsoft SDK is needed: the `x86_64-pc-windows-gnullvm` target with
[llvm-mingw](https://github.com/mstorsjo/llvm-mingw).

```sh
rustup target add x86_64-pc-windows-gnullvm          # the toolchain is pinned by rust-toolchain.toml
export PATH=/path/to/llvm-mingw/bin:$PATH
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang
export CC_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-clang
export AR_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-ar
cargo build --release -p victory --target x86_64-pc-windows-gnullvm
```

Copy `target/x86_64-pc-windows-gnullvm/release/victory.exe` and llvm-mingw's
`x86_64-w64-mingw32/bin/libunwind.dll` into the folder of your dump, next to
`game_scarlett_master.exe`. (The `diagnostics` build, with the profiler and GPU timings:
`cargo build --profile diag -p victory --features diagnostics --target x86_64-pc-windows-gnullvm`.)

## 2. vkd3d-proton master, patched

```sh
git clone --recursive https://github.com/HansKristian-Work/vkd3d-proton
cd vkd3d-proton && git apply /path/to/this/repo/linux/vkd3d/empty-pipeline-library.patch
pip install meson        # if missing; glslang is needed too
meson setup --cross-file build-win64.txt --buildtype release -Denable_tests=false build
ninja -C build
```

(With llvm-mingw on the `PATH`, its `x86_64-w64-mingw32-*` tools satisfy `build-win64.txt`.)
Copy `build/libs/d3d12/d3d12.dll` and `build/libs/d3d12core/d3d12core.dll` next to `victory.exe`;
the launcher loads them in place of Proton's own (`WINEDLLOVERRIDES="d3d12,d3d12core=n,b"`).

## 3. The prefix

The launcher makes it on first start (`VICTORY_WORK`, default `~/.local/share/victory-nvidia`).
Then, once:

- **`d3dcompiler_47.dll`, Windows 10 or 11 version** (10.0.1xxxx or later; the 2013 6.3.9600 one
  that `winetricks d3dcompiler_47` installs is too old) into `prefix/drive_c/windows/system32/`,
  with a native override (`winetricks d3dcompiler_47` sets it; then replace the file).
- **DLSS** (optional): `victory.exe get-dlss` needs PowerShell and does not work under Wine. Take
  the eight files from NVIDIA's own Streamline SDK
  (`https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip`:
  `bin/x64/` `sl.interposer.dll sl.common.dll sl.dlss.dll sl.dlss_g.dll sl.reflex.dll sl.pcl.dll
  nvngx_dlss.dll nvngx_dlssg.dll` and the licence files) into
  `prefix/drive_c/users/steamuser/AppData/Local/victory/nvidia-sdk/Streamline/bin/x64/`.

## 4. Run

```sh
VICTORY_GAME_DIR=/path/to/your/dump ./linux/victory-launch.sh
# or, the dump left untouched (victory.exe and the DLLs in a folder of their own):
VICTORY_GAME_DIR=/path/to/your/dump VICTORY_BIN=/path/to/bin ./linux/victory-launch.sh
```

What it sets and why is in its comments: the VRAM margin, no warm-up restart, Enter at the profile
screen through the layer's keys file, DLSS through dxvk-nvapi. The layer's own log is under
`prefix/drive_c/users/steamuser/AppData/Local/victory/logs`; its frame lines (`fps`, `ms/frame`,
`draws/frame`, "preparing per frame") are what every measurement here is taken from.

## Optional: linux/spirv-fix-layer

A small Vulkan layer that repairs the SPIR-V vkd3d-proton 3.1's dxil-spirv emitted for some
shaders and that crashed NVIDIA's compiler. With vkd3d-proton master it has nothing to repair; it
stays as a safety net. `./linux/spirv-fix-layer/build.sh`, and the launcher loads it when built.
