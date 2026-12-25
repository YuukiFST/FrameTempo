# Changelog

🟢 better, 🔴 worse. Measured with the included benchmark on a Ryzen 5 5500 and an RTX 3060.

## 1.2.1 - 2026-12-25

Heavy match after a light menu:

| | Limit | 1.2.0 | 1.2.1 | |
|---|--:|--:|--:|---|
| FPS | 165 | 153.5 | 165 | 🟢 +7.5% |
| FPS | 240 | 230 | 240 | 🟢 +4.3% |
| Pace error on screen (p99) | 165, 240 | 0.18 ms | 0.06 ms | 🟢 -67% |
| Latency | 165, 240 | 2.6 ms | 3.1 ms | 🔴 +0.5 ms |
| Slow frames of about 48 ms, whole session | 165, 240 | 1 | 3 | 🔴 +2 |

## 1.2.0 - 2026-12-25

| | Situation | 1.1.0 | 1.2.0 | |
|---|---|--:|--:|---|
| Latency to the screen | Graphics card at its limit | 38.6 ms | 11.5 ms | 🟢 -70% |
| Game CPU | Graphics card at its limit | 13% | 55% | 🔴 +42 points |
| Pace error on screen (p99) | Graphics card load, 144 FPS | 1.4 ms | 0.1 ms | 🟢 -93% |
| Latency to Windows | Graphics card load, 144 FPS | 1.8 ms | 3.7 ms | 🔴 +1.9 ms |
| Game CPU | Graphics card load, 144 FPS | 36% | 29% | 🟢 -7 points |
| Latency to Windows | AMD and Intel, 144 FPS (simulated) | 3.4 ms | 6.9 ms | 🔴 +3.5 ms, reduction removed: it could hurt the pace |

- Added: real latency in the title bar (NVIDIA).

## 1.1.0 - 2026-12-25

| | Situation | 1.0.0 | 1.1.0 | |
|---|---|--:|--:|---|
| Pace error (p99) | Variable load, 144 FPS | 1.2 ms | 0.007 ms | 🟢 -99% |
| Late frames | Variable load, 144 FPS | 0.49% | 0.07% | 🟢 -86% |
| Latency to Windows | Variable load, 144 FPS | 4.0 ms | 6.9 ms | 🔴 +2.9 ms |
| Latency to Windows | Steady load, 144 FPS | 3.4 ms | 3.2 ms | 🟢 -0.2 ms |
| Latency to Windows | AMD and Intel, 144 FPS (simulated) | 6.9 ms | 3.4 ms | 🟢 -3.5 ms |
| FrameTempo memory | Window open | 3 MB | 4 MB | 🔴 +1 MB |

- Added: new window, one row per game. New logo.

## 1.0.0 - 2026-12-24

- First version.
