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

### How the prologue behaves, and what earlier measurements got wrong (2026-11-28)

Frame pacing logged every 5 s (`VICTORY_TIMER_LOG=1`) over 40 sessions of 6 builds: after the intro
cinematic, an **86-second sequence** (the same length in every session) comes with 290-390 frames over
70 ms whatever the build; the layer copies 50-60 MB of title memory to the card each frame there
(~25 ms) and spends 15-20 ms a frame on textures, against ~9 ms and ~0.4 ms after it. **After it every
build runs at 29-31 fps with 0-2 frames over 70 ms a minute.**

The earlier series measured 60 s from a fixed delay after the world appeared, so each window took in a
varying part of that sequence: the "good" and "bad" sessions were that overlap, not the builds. Changes
measured that way are withdrawn as gains:

| Change (kept in the tree) | What is still true | Gain |
|---|---|---|
| No wait for new card memory under Wine (`VICTORY_WAIT_RESIDENT=1` brings it back) | 30,800 waits, 11 s over a session, up to 43 ms at once, for a Windows-only need | not measurable on the corrected method (29.3-30.9 fps either way) |
| Log written by a thread of its own; Streamline repeats rate-limited | Streamline logged an error every frame under Proton | none measurable |
| `VICTORY_LONG_FRAME_MS`: each frame over 100 ms on its own log line | a tool, to see what a long frame comes with | — |

From now on a change is measured on the 86 s sequence (frames over 70 ms, longest frame) and on 60 s of
steady play after it (`linux/tools/prologue-stutter.py`).

### Measured on the 86 s sequence (2026-11-28)

Frames over 70 ms in the sequence, 3 alternating sessions each (`linux/tools/prologue-stutter.py`):

| Build / switch | frames over 70 ms | longest (mean) | fps after it |
|---|---|---|---|
| this fork before upstream `8fc2254` | 365 (347-384) | 1.09 s | 31.3 |
| **+ upstream `8fc2254` (55 commits) and the mouse dead zone** | **322 (320-323)** | **0.89 s** | **31.8** |
| before, + `VICTORY_GUARD_HOT=50` | 300 (272-315) | 0.92 s | 29.7 |
| before, + `VICTORY_RELAY_COPY=1 VICTORY_FETCH_CHECK=1` | 319 (313-324) | 0.85 s | 30.9 |

Upstream's merge is kept. `GUARD_HOT` (blocks the title keeps writing left unguarded: fewer page faults
and protection changes, which cost more under Wine) cuts the sequence's stutter but costs ~1.5 fps after
it; the relay over the copy queue (from bordersky/victory-linux's AMD measurements) cuts it too. Both are
measured next on the merged tree.

Profile of the sequence (thread statistics, perf in user space): the title's main thread is busy ~60 %
of the time; our submitting thread switches ~5,000 times a second, waiting on the threads that refresh
host copies; texture refreshes spend 40-58 ms a frame (all threads) asking the write watch and the guards.

### Stutter: blocks the title keeps writing left unguarded for 20 ms under Wine (2026-11-28)

In the 86 s sequence the layer guards title memory (makes it read-only) to see what the title writes,
and nearly every guarded block is written again at once: a fault, then a change of protection, each a
trip through Wine's one lock on the address space (and the fault a signal), thousands a second.
`VICTORY_GUARD_HOT` (upstream's, off by default) leaves such a block open a while and copies it at
every refresh meanwhile, so nothing is missed. Now 20 ms by default under Wine:

| 3 alternating sessions each | frames over 70 ms in the 86 s | fps after it |
|---|---|---|
| merged tree, `GUARD_HOT` off | 331 (325-343) | 31.1 |
| `GUARD_HOT=50` | 290 (276-308) | 30.2 |
| **`GUARD_HOT=20` (now the default under Wine)** | **286 (270-303)** | **31.0** |

Also measured, no gain here: the relay over the copy queue (`VICTORY_RELAY_COPY=1` with
`VICTORY_FETCH_CHECK=1`, from bordersky/victory-linux: 333 against 341), and upstream PR #666's split
view lock (311 against 331, within the noise).

### Upstream PR #814 (texture streaming), without its blind-re-hash shortcut (2026-11-28)

PR #814 (henriazz10: texture refresh filtering, zeroed mips not detiled, the texture pool's lock let
go, upstream `63b902f`'s memory stack) also set `VICTORY_TEXTURE_HASH_EVERY=0` and
`VICTORY_TEXTURE_HOT_FRAMES=0`: a texture the title writes through another view of its pages would
then never be seen to change (the layer's own notes: the boot video and the loading animation). Kept
here without those two, measured with the safe defaults:

| 3 alternating sessions each | frames over 70 ms in the 86 s | fps after it |
|---|---|---|
| before | 291 (258-313) | 31.7 |
| **PR #814, hash cadence kept** | **257 (242-265)** | **32.7** |
| (PR #814 as submitted, another series) | 261 against 281 | 33.1 against 31.8 |

Under Wine, its `VICTORY_WAIT_RESIDENT=textures` default is kept from bringing residency waits back
(only an explicit `1` does there). Also measured, no gain: upstream PR #614 (lock-free no-op
refreshes: 314 against 317).

### Frame rate: the card no longer kept awake (2026-11-28)

`victory play` turned on `VICTORY_CARD_AWAKE=1`, a compute job kept running on a second queue so the
card's clocks stay up between a frame's submissions. In open-world play (resuming a save in Jason's
boat mission), `nvidia-smi` showed the card 88-98 % busy while the layer's own work on it was 5-11 ms
a frame. Measured in one run with the switch's own turns mode (20 s on, 20 s off):

| five-second windows in the world | fps (mean) | fps (median) |
|---|---|---|
| kept awake (the old default) | 30.8 (33 windows) | 31.4 |
| **not kept awake (now)** | **33.0** (35 windows) | **34.3** |

Upstream PR #927 found the same on Windows. Turned on in a run with nothing but its own turns mode, so
the two phases saw the same scenes: the surest A/B this fork has.

### A freeze no longer ends the run: the title's hang watchdog (2026-11-28)

A run ended at the Marina (Jason's first mission, landing the damaged plane): the frames stopped at a
cutscene's prestream while the PC paged (the game held 21-24 GB, 3.75 GB of it swapped out) and 30 s
later the title's own watchdog stored to address 0 (its crash report, nothing in the layer's log).
`victory-loader/src/watchdog.rs` from advantyx/VIctyx makes the watchdog's two branches no-ops in the
mapped image (never on disk) after checking the bytes around them; another build of the title is left
alone. Checked in play: `the title's hang watchdog kept from ending the run ... done=2`, no frame-rate
cost (35.9 fps in the boat scene). `VICTORY_TITLE_WATCHDOG=1` keeps the watchdog.

### Measured in open-world play, on a scripted boat route (2026-11-28)

Resuming the save in Jason's boat mission, the first 4.5 minutes are cutscenes. A route is now driven
by scripted keys counted from the world's first frame (upstream PR #1098, merged: `VICTORY_KEYS_FROM=world`):
the throttle held for 50 s along the channel, 4,700-5,900 draws a frame, 26-29 fps; measured over its
45 s, three alternating runs each.

| | fps | frames over 55 ms | frames over 70 ms | longest (mean) |
|---|---|---|---|---|
| before | 27.1 | 53 / 67 / 100 | 12 / 16 / 52 | 169 ms |
| **upstream PR #933 (kernel writes noted without the guards' lock)** | **27.8** | **43 / 60 / 49** | **14 / 15 / 10** | **132 ms** |
| three swap-chain buffers (`VICTORY_SWAP_BUFFERS=3`, after PR #1193) | 27.7 | 61 / 50 / 60 | 17 / 16 / 24 | 247 ms |

PR #933 is merged (with the boat standing still it also gave 96 frames over 70 ms in 150 s against
102); the buffer count is a switch, 2 by default. Measured the same way and not kept: upstream PRs
#1014, #991 and #666, and `VICTORY_TEXTURE_ROOM_PERCENT=80` (no difference, or worse).

### Where the frame goes in open-world play (2026-11-28)

perf (user space, 999 Hz, 40 s) on the scripted boat route, ~27 fps: **no thread is saturated**. The
title's main thread is busy ~46 % of a core (85 % of that in the title's own code), our submitting
thread ~34 %, each of the 12 list-translating threads ~22 %. The layer's own counters on the same
frames: the submitting thread spends 25-38 ms a frame inside its submissions, 9-20 ms of it in the lists'
steps, of which refreshes take 6-16 ms for ~7,000-8,000 checks a frame, 85 % of them finding nothing
to copy; 2-8 ms a frame waiting for flights to land because the title reads memory the card wrote.

The frame is bound by waits between threads and on the card, not by computing: changes that only
make locks or checks cheaper (upstream PRs #614, #666, #1134, measured here) move nothing. What would:
fewer reads of card-written memory waited for each frame (the relay), or the refresh checks no longer
on the submitting thread's path.

### Eight list-translating threads, not twelve, on 16 logical processors (2026-11-28)

The play defaults gave 12 list-translating threads (`VICTORY_THIN_THREADS`) on a 16-thread CPU; each ran
~22 % of a core (above). On the scripted boat route, alternated runs (8 cores / 16 threads, RTX, Proton):

| `VICTORY_THIN_THREADS` | runs | fps (mean) | frames over 70 ms per run | longest (median) |
|---|---|---|---|---|
| 12 (former default) | 6 | 27.7 | 16 / 13 / 19 / 12 / 16 / 18 | 195 ms |
| **8 (default now)** | 6 | **29.5** | **16 / 0 / 1 / 12 / 8 / 8** | **130 ms** |
| 6 | 3 | 27.8 | 13 / 13 / 18 | 105 ms |

Fewer threads contend less with the title's own ~15 threads for the 16 logical processors; 6 is too
few. CPUs with 24 or more logical processors keep 12 (not measured here). `--set VICTORY_THIN_THREADS=12`
restores the former count.

### Upstream taken whole as this fork's base (2026-11-28)

Upstream (trustno1-coder/VIctory-NVIDIA `main`) is now taken whole; on top only what runs it, or runs
it faster, under Proton on NVIDIA: one latch per loop (dxil-spirv), buffer offsets below 2 GiB, 64 MiB
pipeline worker stacks, null blobs for empty pipeline libraries, the wave32 host fixes, placeholders
Wine cannot tell, no residency wait under Wine, GUARD_HOT 20 ms under Wine, the card not kept awake,
the title's hang watchdog quieted, the log on its own thread, mouse and keyboard on. Upstream PR
#1504 (open) is taken too: without it 37 wave64 compute programs were refused on a 32-lane card
(240 shaders not translated against 203); with it 3 (206). The first start after it builds those
compute pipelines one by one during loading (about two minutes, 3-5 s each); later starts find them
in the driver's cache. First run: 33-34 frames a second rendered with DLSS frame generation on.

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
  ~250,000 system calls a second; no change in the 86 s sequence (329-356 frames over 70 ms against
  339-369) nor after it. Not kept.
- Upstream PR #1373 (refresh checks batched 32 at a time under one read of the write-watch journal),
  ported onto our filter (branch `t1373`): on the scripted boat route 28.6 / 26.1 / 26.4 fps against
  31.4 / 30.2 / 28.0, alternated after a warm-up. The checks were not the bottleneck: the frame waits
  (see "Where the frame goes").
