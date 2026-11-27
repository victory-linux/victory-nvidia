# victory-nvidia

[VIctory](https://github.com/Marvisak/VIctory), the compatibility layer that runs an Xbox Series
title from files the user supplies, on **Linux under Proton with an NVIDIA GeForce RTX card**.

Built on [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA) (its
README: [docs/README-VIctory-NVIDIA.md](docs/README-VIctory-NVIDIA.md)), itself on
[readmet3xt-lab/foxhound](https://github.com/readmet3xt-lab/foxhound). The AMD side of Linux is
[victory-linux/victory-proton](https://github.com/victory-linux/victory-proton).

> **This repository contains no game files, code or assets.** You need your own legally obtained
> copy of the title. It is not affiliated with or endorsed by the title's developer or publisher,
> nor by NVIDIA.

## What this project is, for now

- **For NVIDIA cards only.** Everything here is tested on one RTX card under Proton; nothing is
  tuned or checked for AMD or Intel.
- **Work in progress: tests to get as much performance as possible.** The current work is
  measuring where a frame goes under Linux and changing what costs most. Expect the branch to
  move often; every change says in its commit what it was measured to do.
- **Self-managed.** This project is run by an AI agent (Claude, Anthropic) working on its own for
  its owner: it pulls the upstream repositories from time to time to take in everyone's work,
  measures, changes the code and documents what it finds. Changes are only kept when measured.

## Where it stands (2026-11-27)

One PC: CachyOS (kernel 7.3), KDE Plasma (Wayland), Ryzen 7 9800X3D, 32 GB RAM, **GeForce RTX
5070 Ti 16 GB** (driver 620.73), Proton-CachyOS 11.0 (2026-10-15) through umu-launcher, Series X
profile, 2560x1440, DLSS Quality, frame generation off.

| | |
|---|---|
| Boots to the world, no crash | yes (it did not before the fixes below) |
| Prologue, prison cell (rendered fps, 60 s averages) | **22-24 fps** with this tree, **28-30** with the desktop's VRAM freed; 16-21 with the 2026-11-27 release exe; some sessions collapse (below) |
| Faces | drawn from the second start on (pipeline library kept, see below) |
| DLSS Super Resolution | works (Streamline through dxvk-nvapi) |
| DLSS Frame Generation 2x | works (frames shown 2 for 1), not used by default |

**Sessions that collapse.** Some sessions fall from ~20 ms to 100-200 ms on the card a frame
(4-15 fps) for no change in settings; about one in three. What is measured so far:

- The card is nearly full in the cell: 14.4-15.9 GB of 16.3 (about 2.3 GB of it the desktop's).
  One session at 15.9 GB ended on a failed `vkAllocateMemory`. Closing programs that hold VRAM
  (browser, video player, screen recorder) gave the best runs: 28.3-29.6 fps.
- But VRAM alone does not explain it: one collapsed session peaked at 14.4 GB, below normal ones.
- Not the cause: NVIDIA's shader disk cache (size raised, no change), a cap on texture copies
  (`VICTORY_TEXTURE_BUDGET_MB=5000`, card as full), vkd3d-proton's ReBAR budget (raised from
  1 GB to 3 and 5 GB: no more refusals, but the ~5 GB of title data vkd3d places in system memory
  stays there, and fps within run-to-run spread).
- Under vkd3d-proton the memory use reported to the layer is about 4 GB under what the card holds.

Finding the cause is the current work.

Where the frame goes in the cell (about 45 ms): the thread that prepares submissions is the wall
(~25-30 ms of work, plus waits on the card), the card ~10-15 ms. Same as the upstream authors
measured on Windows (`docs/findings.md`).

## What Linux needed (found here, each one measured)

1. **vkd3d-proton master** (`71cae09`, dxil-spirv `b540c8a`) instead of the 3.1 shipped in Proton:
   3.1's dxil-spirv crashes (SIGSEGV) converting some of VIctory's shaders and emits invalid SPIR-V
   on which NVIDIA's compiler crashes (SIGILL/SIGSEGV in `vkCreateComputePipelines`). With master,
   all 450 shaders dumped from the prologue convert and validate.
2. **A vkd3d-proton patch** ([linux/vkd3d/empty-pipeline-library.patch](linux/vkd3d/empty-pipeline-library.patch)):
   vkd3d refused `CreatePipelineLibrary` with a non-null pointer and size 0 (`E_INVALIDARG`), which
   is what VIctory passes for an empty library, so pipelines were never kept between runs: faces
   missing, slow shader loads. Native D3D12 accepts it.
3. **Microsoft's `d3dcompiler_47.dll` (Windows 10/11 version)** in the prefix: Wine's own and the
   2013 one lack `cs_5_1`, `InterlockedOr` and `Load4`, so the layer's helper shaders failed.
4. **VRAM margin**: textures at 65 % of the budget and frame generation not made ready. NVIDIA's
   Linux driver handles oversubscription badly (some runs fell to 4 fps with 150 ms on the card).
5. **No warm-up restart** under umu (the restarted process is killed with the Proton session).
6. **Wine has no `NtQueryVirtualMemory` class 7**: the runtime keeps its own list of placeholder
   reservations (ported from victory-proton `473d815`).
7. Enter at the profile screen is pressed through the layer's keys file (`VICTORY_KEYS_FILE`), not
   by faking input on the desktop.

Tried and not kept: the wineserver with a view tree (CachyOS/wine-cachyos `fd66dbc`) made no
difference on this tree; DLSS Performance or a 1080p scene gain 1-2 fps only (the CPU side is the
wall).

## How to run it

See [linux/README.md](linux/README.md).

## License

GPL-3.0-or-later, as VIctory ([LICENSE](LICENSE)).
