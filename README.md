<img src="assets/logo.png" width="96" alt="">

# FrameTempo

Limits the FPS of each game you choose, including games with anticheat where RTSS works.

## Getting started

1. Install [RivaTuner Statistics Server](https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/) (RTSS).
2. Download the zip from [Releases](https://github.com/YuukiFST/FrameTempo/releases/latest), extract it, open `FrameTempo.exe` and accept the administrator prompt (the RTSS profiles live in `Program Files`).
3. Open the game, click **Add game** and pick it. You can also choose the `.exe` of a game that is closed.
4. Drag the game's icon to the limit, or type the number, and play.

The limit applies immediately and keeps working with FrameTempo closed, as long as RTSS is open.
While open, FrameTempo uses about 4 MB of memory.

**Not sure what to change?** Set the limit and leave the mode on **Precise**. Keep FrameTempo open the first few times you play, so it can lower the latency.

## Settings

### FPS limit

Each game has its own limit. Drag the icon, use the arrow keys, or type any number from 1 to 1000, decimals included (`59.94`).
To remove the limit, drag to the start or type `0`.

| Your situation | Limit to use |
|---|---|
| Monitor with G-Sync or FreeSync | A few FPS below the refresh rate, such as 140 on a 144 Hz monitor, so the game stays in the variable range |
| Monitor without it | The refresh rate, or an even fraction of it if the game cannot keep up: 144, 72 or 48 on 144 Hz |
| The FPS keeps dropping below the limit | A lower number, one the game holds in heavy scenes. No limiter can fix frames that are not ready in time |
| Less heat, noise or battery use | The lowest number that still feels smooth to you, such as 60 |

The first two rows are general advice, not something measured in the [comparison](#comparing-limiters).

### Mode

The mode belongs to the selected game. Click its name in the bottom right corner, or right-click the game's row.

| Mode | What it does | When to use it |
|---|---|---|
| **Precise** (default) | Delivers every frame on time and lowers the latency on its own | Almost always. Start here |
| **Async** | Delivers each frame as soon as it is ready: the lowest latency, with uneven frames | Competitive games, if you prefer the fastest response over smooth motion |
| **Back edge** | Another way for RTSS to time the wait. In our tests it performed almost the same as Async | Only if a game stutters in Precise |
| **Reflex** | Leaves the wait to the NVIDIA driver. In our tests, pace and latency were almost the same as Async | Games that support NVIDIA Reflex, on an NVIDIA card, if you want to compare it with Async |

How much latency Async saves depends on the game: from 0.6 to 5.2 ms less than Precise in the [comparison](#comparing-limiters).
In RTSS itself, Precise appears as *front edge sync*.

### All other games

The last row applies to every game that has no row of its own.

- **Use it** for one limit across everything, such as the monitor's refresh rate.
- **Leave it off** to limit only the games on the list.
- **Add the games you play most anyway:** latency is only lowered automatically for games with their own row.

### Removing a game

Select it and press **Delete**, or use the mode menu.
This deletes the game's RTSS profile, including any other RTSS setting saved in it, and the game goes back to following **All other games**.
**Undo** restores it.

### Reading the numbers

- **Title bar:** the FPS and latency of the selected game or, if it is closed, of another open one.
- **Ticks on a row:** the FPS of the slowest recent frames. One tick next to the limit is smooth motion; spread-out ticks mean the pace is varying.

## How Precise lowers latency

It moves part of the wait to before the game reads the mouse, so each frame uses fresher input.

- **It measures before changing anything:** after 30 seconds of play in the foreground, FrameTempo picks a cut that fits 99.8% of the frames.
  Each change costs one frame of about 48 ms, because RTSS rereads the profile.
- **If frames start running late,** it undoes the cut and measures once more, in case the first measurement only caught the menu.
- **In a game with frequent spikes, or at the limit of your PC, there is nothing left to cut,** so it stays as it is: pace comes first.
- **On AMD and Intel cards RTSS does not report the game's work time,** so FrameTempo tries increasing cuts, one every 13 seconds, and keeps the largest one that does not delay frames.
  This has only been tested by simulating the missing information on an NVIDIA card.
- **The chosen cut is saved** and applies from the start the next time the game opens.

## Comparing limiters

Open `FrameTempoBench.exe`: it runs like a game and shows pace, latency, charts and the limiter it detected.
Keys 1 to 4 change the load and F11 toggles full screen.

We tested 9 situations: three kinds of load, each at 60, 144 and 310 FPS.
This is how many of them each limiter won, ties included:

| Best result in | FrameTempo | RTSS front edge | RTSS async |
|---|--:|--:|--:|
| Smooth motion | 🟢 **9 of 9** | 🟢 **9 of 9** | 1 of 9 |
| Fast reaction | 0 of 9 | 0 of 9 | 🟢 **9 of 9** |
| Low CPU use | 🟢 **8 of 9** | 1 of 9 | 0 of 9 |

FrameTempo is as smooth as front edge, the steadiest RTSS mode, with the same latency or less and usually less CPU.
Async reacts faster, but its frames come out uneven.

In the tables below lower is better, and 🟢 marks the best result in each row; ties are all marked.

- **Steady:** every frame takes about the same work.
- **Variable:** the work drifts and has spikes, as in a real match.
- **Graphics card:** the card does most of the work.

### Is the motion smooth?

How far a frame strays from its exact time, in 99% of cases (p99 pace error).

| Load | FPS limit | FrameTempo | RTSS front edge | RTSS async |
|---|--:|--:|--:|--:|
| Steady | 60 | 🟢 **under 0.01 ms** | 🟢 **under 0.01 ms** | 1.4 ms |
| Steady | 144 | 🟢 **under 0.01 ms** | 🟢 **under 0.01 ms** | 1.4 ms |
| Steady | 310 | 🟢 **under 0.01 ms** | 🟢 **under 0.01 ms** | 1.4 ms |
| Variable, with spikes | 60 | 🟢 **under 0.01 ms** | 🟢 **under 0.01 ms** | 4.0 ms |
| Variable, with spikes | 144 | 🟢 **under 0.01 ms** | 🟢 **under 0.01 ms** | 3.9 ms |
| Variable, with spikes | 310 | 🟢 **1.2 ms** | 🟢 **1.2 ms** | 🟢 **1.2 ms** |
| Graphics card | 60 | 🟢 **under 0.01 ms** | 🟢 **under 0.01 ms** | 0.3 ms |
| Graphics card | 144 | 🟢 **under 0.01 ms** | 🟢 **under 0.01 ms** | 0.5 ms |
| Graphics card | 310 | 🟢 **under 0.01 ms** | 🟢 **under 0.01 ms** | 0.9 ms |

Errors under 0.01 ms are far too small to see, so they count as a tie; within them, the two are at most 0.005 ms apart.
In the variable load at 310 FPS the PC cannot keep up, so no limiter can help.

Frames more than 0.5 ms late were equally rare with FrameTempo and front edge: none, except in the variable load (0.07% at 144 FPS and 2.0% at 310).
With async they reached 23% in the steady load.

### How fast does it react?

Average time from reading the mouse to handing the frame to Windows; the monitor is not included.

| Load | FPS limit | FrameTempo | RTSS front edge | RTSS async |
|---|--:|--:|--:|--:|
| Steady | 60 | 3.3 ms | 16.6 ms | 🟢 **2.3 ms** |
| Steady | 144 | 3.2 ms | 6.9 ms | 🟢 **2.3 ms** |
| Steady | 310 | 3.2 ms | 3.2 ms | 🟢 **2.3 ms** |
| Variable, with spikes | 60 | 7.5 ms | 16.6 ms | 🟢 **2.3 ms** |
| Variable, with spikes | 144 | 6.9 ms | 6.9 ms | 🟢 **2.3 ms** |
| Variable, with spikes | 310 | 3.2 ms | 3.2 ms | 🟢 **2.3 ms** |
| Graphics card | 60 | 1.6 ms | 16.6 ms | 🟢 **1.0 ms** |
| Graphics card | 144 | 1.8 ms | 6.9 ms | 🟢 **1.0 ms** |
| Graphics card | 310 | 2.2 ms | 3.2 ms | 🟢 **1.0 ms** |

Async wins because it delivers each frame as soon as it is ready, so its latency is just the game's own work and no limiter can go below that.
Delivering on pace means waiting for the slowest frame, and that wait is the difference, from 0.6 to 5.2 ms.

### How much CPU does it use?

CPU time used by the game with the limiter in it, where 100% is one full core.

| Load | FPS limit | FrameTempo | RTSS front edge | RTSS async |
|---|--:|--:|--:|--:|
| Steady | 60 | 🟢 **22%** | 41% | 41% |
| Steady | 144 | 🟢 **51%** | 66% | 67% |
| Steady | 310 | 🟢 **96%** | 103% | 105% |
| Variable, with spikes | 60 | 🟢 **20%** | 41% | 41% |
| Variable, with spikes | 144 | 🟢 **42%** | 67% | 68% |
| Variable, with spikes | 310 | 🟢 **92%** | 103% | 105% |
| Graphics card | 60 | 🟢 **14%** | 35% | 35% |
| Graphics card | 144 | 🟢 **36%** | 46% | 47% |
| Graphics card | 310 | 105% | 🟢 **104%** | 105% |

### About these numbers

Each value is the median of 3 interleaved rounds of 10 seconds, after 45 of warmup, on a Ryzen 5 5500 and an RTX 3060.
FrameTempo tuned itself; RTSS uses its factory waits.

RTSS back edge and Reflex were practically equal to async in pace and latency, so they are not in the tables.
Reflex uses more CPU at 60 FPS (56%) and less in the graphics card load at 310 (59%).

`.perf/measure/compare.mjs` collects the numbers again.
`node .perf/bin/ratchet.mjs measure` and then `check`, in an administrator terminal, flag any regression.

## Building

Requires [Rust](https://rustup.rs) and Visual Studio Build Tools 2022 with C++, which Rust also uses:

```
cargo build --release
mkdir dist
copy target\release\FrameTempo.exe dist
bench\build.cmd dist
```

## How it works

FrameTempo injects nothing into the game.
It writes profiles through the `RTSSHooks64.dll` API and the wait keys in the profile file, and reads the FPS from the `RTSSSharedMemoryV2` shared memory, both described in the SDK that ships with RTSS.
Only the original, signed RTSS DLL enters the game; if an anticheat rejects it, FrameTempo cannot limit that game either.
