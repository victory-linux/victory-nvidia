# What this fork adds (victory-linux/victory-nvidia)

Findings and changes made in this fork, for Linux under Proton on NVIDIA, each one measured or
checked. Only this fork's own work is listed; what came from other repositories is credited where
it is merged, and is listed here only when this fork measured it under Linux.

Test machine: CachyOS (kernel 7.3), KDE Plasma (Wayland), Ryzen 7 9800X3D, 32 GB, GeForce RTX 5070
Ti 16 GB (driver 620.73), Proton-CachyOS 11.0 (2026-10-15) through umu-launcher, Series X profile,
2560x1440, DLSS Quality. Scene: the prologue's prison cell, unattended, 60 s windows after the
world settles; frame rates are the layer's own count.

## How measurements are taken

- Sessions vary a lot from one to the next (a third of them once collapsed to 4-15 fps), so a
  change is judged on **at least 4-5 alternating sessions per variant**, never on one.
- Stutters: `VICTORY_TIMER_LOG=1` (times between frame beginnings, by bands, every 5 s), summed
  over the window: share of frames over 55 ms, frames over 70 ms per minute, longest frame.
- The game's own copy is only read: the layer's executables, vkd3d-proton and caches live in a
  folder of their own, and the title is started by its Windows path.

## Booting under Linux (2026-11-27)

The title did not get past the start under Proton on NVIDIA. What it took, each found here:

1. **vkd3d-proton master** (dxil-spirv `b540c8a`) instead of Proton's 3.1. 3.1's dxil-spirv
   crashes (SIGSEGV) converting some of the layer's shaders, and emits invalid SPIR-V (blocks
   without a terminator, merge blocks shared by two headers) on which NVIDIA's compiler
   (`libnvidia-gpucomp`) crashes in `vkCreateComputePipelines`. Found by recording the session
   with Fossilize and replaying it outside the game; with master, all 450 shaders dumped from the
   prologue convert and pass `spirv-val`.
2. **`linux/spirv-fix-layer`**, a Vulkan layer that repairs that SPIR-V before the driver (both
   defects). Needed with vkd3d-proton 3.1; a safety net with master.
3. **Faces drawn** (Lucia without skin before): vkd3d-proton refused `CreatePipelineLibrary` with
   a non-null pointer and size 0, which is what the layer passes for an empty library, so
   pipelines were never kept between runs. `linux/vkd3d/empty-pipeline-library.patch`.
4. **Microsoft's `d3dcompiler_47` (Windows 10/11)**: Wine's own and the 2013 one fail on the
   layer's helper shaders (`cs_5_1`, `InterlockedOr`, `Load4`).
5. Launcher (`linux/victory-launch.sh`): settings kept in `victory-settings.txt` so that they
   survive restarts (`--set` does not); no warm-up restart under umu (the restarted game was killed
   with the Proton session); Enter at the profile screen through the layer's keys file, only on
   that screen (the intro cinematic is never skipped, no input faked on the desktop).

## Measured

### Merging upstream, VIctory-NVIDIA-NEXT and CreepyTobi's Linux fork (2026-11-28)

Merged here: upstream `main`, MarekMarecgy/VIctory-NVIDIA-NEXT (upstream PRs #469, #475, #482,
#497-#499, #501) and 53 of CreepyTobi/VIctory-NVIDIA-Linux's 67 commits (14 left out: already
present here under another form, or not wanted). All imported code was reviewed before building
(no new dependency, no build script change, no binary, no network access added).

| 5 alternating sessions each | mean | median | range |
|---|---|---|---|
| before (this fork's previous tree) | 25.4 fps | 25.6 | 23.4-27.1 |
| merged | **26.8 fps** | **26.7** | **26.5-27.6** |

+5.5 % and far steadier from session to session; time on the card per frame 3-9 ms against 14-32.

### Stutters: the log written on a thread of its own (2026-11-28)

Each frame over 100 ms logged on its own line (`VICTORY_LONG_FRAME_MS`, added here) and set beside
what the log says happened during it: the layer's statistics, which come in bursts of dozens of lines
every second and every 5 s, fell in long frames about twice as often as elsewhere. Every log line was a
write made by the thread that logged it, under one lock (under Wine a system call), and under Proton
Streamline logged an error every frame on the presenting thread. Now a thread of its own writes the
log, and a Streamline message repeated every frame is logged 5 times then once a minute.

| 4 alternating sessions each | fps | frames over 55 ms | frames over 70 ms | longest |
|---|---|---|---|---|
| log written by each thread | 29.6 | 4.7 % | 33 a minute | 491 ms |
| **log on its own thread** | **30.1** | **2.6 %** | **15 a minute** | **349 ms** |

The same build gave 39 frames over 70 ms a minute in a later series: from one series to the next the
cell varies more than this gap, so the change is being measured again beside the old build.

### Stutters: no wait for new card memory under Wine (2026-11-28)

The layer waited, for every new piece of card memory, on a copy sent to a queue of its own (on
Windows the mapping into the card's address space comes later). Under vkd3d-proton memory is usable
when `vkAllocateMemory` returns: 30,800 waits, 11 s in all and up to 43 ms at once over a few minutes
in the cell. Off under Wine (`VICTORY_WAIT_RESIDENT=1` brings it back): 26.5 -> 28.8 fps on 4
alternating sessions each; fewer frames over 70 ms (76 -> 30 a minute), though most of that gap is
one session.

### Stutters, starting point (2026-11-28)

Merged tree, one session: 28.2 fps, 7.4 % of frames over 55 ms, **56 frames over 70 ms a minute**
(about one a second), longest 191 ms. This is what the next changes are measured against.

## Not kept (measured, no gain)

- **NEXT's launcher settings, under Linux** (from `scripts/play-foxhound.ps1`, PR #342 "RTX 5070 Ti
  measurements" among them: `CARD_AWAKE` and `RELAY` off, `POOL_SMALL` on, `LAZY_COMPARE_MB=64`,
  `LAZY_NARROW`, `TEXTURE_CATCHUP`, `TEXTURE_STAGE_MS=64`, `EARLY_TEXTURES_MS=32`,
  `CARD_ROOM_FOR_TARGETS_MB=0`, `UNDER_THREADS=8`, `PLACED_ORDER`, `WAVE_PAIRS`), after a warm-up:
  15.4 and 18.2 fps against 30.4 and 28.0 with `victory.exe play`'s own defaults on alternating
  sessions, and 39-67 % of frames over 55 ms against 5-8 %. Not used here. (They live only in the
  PowerShell launcher: `victory.exe play`, which the Linux launcher uses, never applied them.)

- Wineserver with a tree of views (CachyOS/wine-cachyos `fd66dbc`): no change on this tree.
- vkd3d-proton ReBAR budget raised from 1 to 3 or 5 GB: no change; ~5 GB of title data stays in
  system memory whatever the budget.
- NVIDIA shader disk cache size: no change.
- Texture-copy cap (`VICTORY_TEXTURE_BUDGET_MB=5000`): the card stays as full.
- DLSS Performance or a 1080p scene: +1-2 fps only; the CPU side is the limit.
- A time-stamp-counter `QueryPerformanceCounter` under Wine (branch `exp/fast-qpc`): works, removes
  ~250,000 system calls a second, but 4 alternating sessions each gave 27.1 fps against 28.3 and more
  frames over 70 ms (54 a minute against 39). Not kept.
