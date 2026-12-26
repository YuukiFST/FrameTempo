# Changelog

🟢 better, 🔴 worse. Measured with the included benchmark on a Ryzen 5 5500 and an RTX 3060.

## 1.5.0 - 2026-12-25

| | Situation | 1.4.0 | 1.5.0 | |
|---|---|--:|--:|---|
| Latency to the screen | Graphics card load, 165 FPS | 4.2 ms | 2.3 ms | 🟢 -1.9 ms |
| Latency to the screen | Graphics card load, 240 FPS | 4.2 ms | 2.3 ms | 🟢 -1.9 ms |
| Latency to the screen | Variable load, 165 FPS | 5.6 ms | 5.4 ms | 🟢 -0.2 ms |
| Latency to the screen | Variable load, 240 FPS | 3.4 ms | 3.1 ms | 🟢 -0.3 ms |
| Latency to the screen | Steady load, 165 FPS | 3.4 ms | 3.3 ms | equal |
| Game CPU | Steady load, 240 FPS | 73% | 68% | 🟢 -5 points |
| Game CPU | Graphics card load, 165 FPS | 27% | 32% | 🔴 +5 points |
| Latency to the screen | On the NVIDIA driver, card at its limit | 38.6 ms | 11.5 ms | 🟢 -70% |
| Latency to the screen | On RTSS, card at its limit, first seconds | 29.5 ms | 11.9 ms | 🟢 -60% |
| Game CPU | On RTSS, card at its limit | 57% | 34% | 🟢 -23 points |
| Game CPU | On the NVIDIA driver, card at its limit | 13% | 36% | 🔴 +23 points |
| FrameTempo memory, private | Window open, with RTSS | 10.5 MB | 11.9 MB | 🔴 +1.4 MB |

- Added: the engine forecasts heavy frames that come at even intervals.
- Added: the engine starts each frame exactly on time where that is cheap, and has priority on the processor while it waits.
- Added: Low Latency Mode of the NVIDIA driver in the games our engine stays out of.

## 1.4.0 - 2026-12-25

Async, now on our own engine, at 240 FPS:

| | Situation | 1.3.0 | 1.4.0 | |
|---|---|--:|--:|---|
| Latency to the screen | Graphics card at its limit | 38.7 ms | 11.7 ms | 🟢 -70% |
| Latency to the screen | Steady load | 2.5 ms | 2.5 ms | equal |
| Game CPU | Steady load | 106% | 68% | 🟢 -38 points |
| Pace error on screen (p99) | Steady load | 1.4 ms | 1.4 ms | equal |
| Pace error on screen (p99) | Graphics card at its limit | 0.1 ms | 0.2 ms | 🔴 +0.1 ms |
| Game CPU | Graphics card at its limit | 13% | 14% | 🔴 +1 point |

- Added: works without RTSS. Games our engine stays out of use the NVIDIA driver's limiter.
- Worse: without RTSS, those games have an uneven pace, like Async, and apply a new limit when they reopen.

## 1.3.0 - 2026-12-25

Games without an anticheat, on the new engine. Latency, pace and CPU as in the README:

| | Situation | 1.2.1 | 1.3.0 | |
|---|---|--:|--:|---|
| Slow frame when the limit changes | 240, 165 and 60 FPS | 48 ms | none | 🟢 |
| Pace error on screen (p99) | Variable load, 240 FPS | 1.2 ms | 0.1 ms | 🟢 -90% |
| Latency to the screen | Variable load, 165 FPS | 6.2 ms | 5.6 ms | 🟢 -0.6 ms |
| Latency to the screen | Variable load, 240 FPS | 4.4 ms | 3.4 ms | 🟢 -1.0 ms |
| Latency to the screen | Graphics card load, 165 FPS | 3.9 ms | 4.2 ms | 🔴 +0.3 ms |
| Latency to the screen | Graphics card at its limit | 11.5 ms | 11.6 ms | 🔴 +0.1 ms |
| Game CPU | Steady load, 165 FPS | 60% | 47% | 🟢 -13 points |
| Game CPU | Steady load, 240 FPS | 98% | 68% | 🟢 -30 points |
| Game CPU | Variable load, 165 FPS | 47% | 47% | equal |
| Game CPU | Graphics card at its limit | 55% | 14% | 🟢 -41 points |
| FrameTempo memory | Window open | 3.1 MB | 3.8 MB | 🔴 +0.7 MB |

- Added: our own engine for Direct3D 11, Direct3D 12 and Vulkan games.
- Added: anticheat check, and the limiter in use shown in the window.
- Worse: a game on the engine has to be opened after FrameTempo.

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
