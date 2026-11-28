#!/usr/bin/env python3
"""Stutter in the prologue, from the layer's own log (start the game with VICTORY_TIMER_LOG=1).

After the intro cinematic (frames capped at 33.3 ms) comes a sequence of a fixed length (86 s on the
Series X 1.0.2.1 build) in which the layer copies much title memory and many textures to the card.
For each log given, prints:
  - that sequence: its length, frames over 70 ms, the longest frame, the mean copies and textures
    time per frame (from the layer's 5-second frame lines);
  - steady play after it: frames per second and frames over 70 ms over STEADY_S seconds, starting
    SKIP_S seconds after the sequence (only if the log goes that far).

Usage: prologue-stutter.py LOG [LOG...]
"""
import re
import sys
from datetime import datetime

SKIP_S, STEADY_S = 20, 60
PACE = re.compile(r"^(\S+)Z\s+INFO victory_gpu::frame::pace: frame pacing.*frames=(\d+) mean_ms=([0-9.]+) max_ms=([0-9.]+) bands=\[([0-9, ]+)\]")
HOST = re.compile(r"^(\S+)Z\s+INFO victory_gpu::host: [0-9.]+ fps, [0-9.]+ ms/frame \([0-9.]+ preparing: copies ([0-9.]+) ms [0-9.]+ MB, textures ([0-9.]+) ms")


def stamp(text):
    return datetime.fromisoformat(text).timestamp()


def capped(row):
    return 148 <= row[1] <= 152 and abs(row[2] - 33.33) < 0.1


for path in sys.argv[1:]:
    pace, host = [], []
    for line in open(path, errors="replace"):
        if m := PACE.match(line):
            pace.append((stamp(m[1]), int(m[2]), float(m[3]), float(m[4]), [int(x) for x in m[5].split(",")]))
        elif m := HOST.match(line):
            host.append((stamp(m[1]), float(m[2]), float(m[3])))
    start = next((i for i in range(1, len(pace)) if capped(pace[i - 1]) and not capped(pace[i])), None)
    if start is None:
        print(f"{path}: the end of the cinematic was not found")
        continue
    # The sequence ends where 15 s in a row have no frame over 70 ms.
    end = next((i for i in range(start, len(pace) - 2) if all(pace[j][4][6] == 0 for j in range(i, i + 3))), None)
    if end is None or end == start:
        print(f"{path}: the sequence never ended in this log")
        continue
    t0, t1 = pace[start][0] - 5, pace[end][0] - 5
    seq = pace[start:end]
    during = [h for h in host if t0 <= h[0] <= t1]
    mean = lambda xs: sum(xs) / len(xs) if xs else 0.0
    line = (f"{path}: sequence {t1 - t0:.0f} s, frames over 70 ms {sum(r[4][6] for r in seq)}, "
            f"longest {max(r[3] for r in seq):.0f} ms, copies {mean([h[1] for h in during]):.1f} ms/frame, "
            f"textures {mean([h[2] for h in during]):.1f} ms/frame")
    steady = [r for r in pace if t1 + SKIP_S <= r[0] - 5 < t1 + SKIP_S + STEADY_S]
    if len(steady) >= STEADY_S // 5 - 1:
        frames = sum(r[1] for r in steady)
        seconds = sum(r[1] * r[2] for r in steady) / 1000
        line += f"; after it: {frames / seconds:.1f} fps, frames over 70 ms {sum(r[4][6] for r in steady)} in {STEADY_S} s"
    print(line)
