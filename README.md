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

**Not sure what to change?** Set the limit and leave the mode on **Precise**. Keep FrameTempo open while you play, so it can lower the latency.

## Settings

### FPS limit

Each game has its own limit. Drag the icon, use the arrow keys, or type any number from 1 to 1000, decimals included (`59.94`).
To remove the limit, drag to the start or type `0`.

| Your situation | Limit to use |
|---|---|
| Monitor with G-Sync or FreeSync | A little below the refresh rate, so the game stays in the variable range: **160** on 165 Hz, **232** on 240 Hz |
| Monitor without it | The refresh rate, or an even fraction of it if the game cannot keep up: 165 or 82.5 on 165 Hz, 240, 120 or 80 on 240 Hz |
| The FPS keeps dropping below the limit | A lower number, one the game holds in heavy scenes. No limiter can fix frames that are not ready in time |
| Less heat, noise or battery use | The lowest number that still feels smooth to you, such as 60 |

The first two rows are general advice, not something measured in the [comparison](#comparing-limiters).
The gap grows with the refresh rate because what must be left over is time, about 0.15 ms per frame.

### Mode

The mode belongs to the selected game. Click its name in the bottom right corner, or right-click the game's row.

| Mode | What it does | When to use it |
|---|---|---|
| **Precise** (default) | Delivers every frame on time and lowers the latency on its own, also when the graphics card is at its limit | Almost always. Start here |
| **Async** | Delivers each frame as soon as it is ready: the lowest latency while the PC has room to spare, with uneven frames | Competitive games, if you prefer the fastest response over smooth motion |
| **Back edge** | Another way for RTSS to time the wait. In our tests it performed almost the same as Async | Only if a game stutters in Precise |
| **Reflex** | Leaves the wait to the NVIDIA driver. In our tests it was close to Async, except with the card at its limit, where its latency is far lower | Games that support NVIDIA Reflex, on an NVIDIA card, if you want it all the time. Precise already uses it by itself while the card is at its limit |

How much latency Async saves depends on the game: from 1.0 to 3.8 ms less than Precise in the [comparison](#comparing-limiters).
With the graphics card at its limit it is the other way around: Async took 38.8 ms and Precise 11.5 ms.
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

### When the PC has room to spare

Part of the wait moves to before the game reads the mouse, so each frame uses fresher input.

- **It measures before changing anything:** after 30 seconds of play in the foreground, FrameTempo adds up the time the processor and the graphics card spend on each frame, and picks a cut that fits 99.8% of them.
- **Then it keeps checking for as long as you play:** if the FPS falls even 0.5% below the limit or frames start finishing late, it undoes the cut and measures once more.
  This covers a match much heavier than the menu it measured first.
- **In a game with frequent spikes there may be nothing left to cut,** so it stays as it is: pace comes first.
- **The chosen cut is saved** and applies from the start the next time the game opens.

### When the graphics card cannot keep up

Frames then pile up in front of the card, and a normal limiter does nothing about it, because it only waits when the game is early.
After 10 seconds like this, FrameTempo switches the game to RTSS's Reflex mode, which keeps that queue empty.
It returns to normal after 20 seconds at your limit.
The mode shown in the window stays **Precise**.

### What to expect

- Each change costs one frame of about 48 ms, because RTSS rereads the profile. After a few of them in the same session, FrameTempo stops switching.
- FrameTempo must be open to measure and to switch.
- **Both need an NVIDIA card,** because only its driver reports these times to RTSS. On AMD and Intel cards, Precise keeps the exact pace of front edge, with its latency.

## Comparing limiters

Open `FrameTempoBench.exe`: it runs like a game and shows pace, latency, charts and the limiter it detected.
Keys 1 to 5 change the load and F11 toggles full screen.

We tested 8 situations, at 165 and 240 FPS, measuring each frame until it reached the screen.
This is how many of them each limiter won, ties included:

| Best result in | FrameTempo | RTSS front edge | RTSS async |
|---|--:|--:|--:|
| Smooth motion | 🟢 **7 of 8** | 🟢 **7 of 8** | 2 of 8 |
| Fast reaction | 2 of 8 | 0 of 8 | 🟢 **6 of 8** |
| Low CPU use | 🟢 **6 of 8** | 2 of 8 | 2 of 8 |

FrameTempo is as smooth as front edge, the steadiest RTSS mode, and reacts at least as fast in every situation.
Async reacts faster while the PC has room to spare, but its frames come out uneven.

In the tables below lower is better, and 🟢 marks the best result in each row; ties are all marked.

- **Steady:** every frame takes about the same work.
- **Variable:** the work drifts and has spikes, as in a real match.
- **Graphics card:** the card does most of the work, with time to spare.
- **Graphics card at its limit:** the card can only draw about 103 FPS, so the limit is never reached.

### Is the motion smooth?

How far the time between two frames on the screen strays from the usual, in 99% of cases (p99).

| Load | FPS limit | FrameTempo | RTSS front edge | RTSS async |
|---|--:|--:|--:|--:|
| Steady | 165 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 1.4 ms |
| Steady | 240 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 1.4 ms |
| Variable, with spikes | 165 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 0.6 ms |
| Variable, with spikes | 240 | 🟢 **1.2 ms** | 🟢 **1.2 ms** | 2.0 ms |
| Graphics card | 165 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 1.6 ms |
| Graphics card | 240 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 1.8 ms |
| Graphics card at its limit | 165 | 0.2 ms | 0.2 ms | 🟢 **0.1 ms** |
| Graphics card at its limit | 240 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 🟢 **0.1 ms** |

Frames that left the game more than 0.5 ms late were equally rare with FrameTempo and front edge: at most 0.6%, except with the card at its limit, where the limit is out of reach.
With async they reached 22% in the steady load.
In the variable load at 240 FPS the spikes alone take longer than a frame, so no limiter can hide them.

### How fast does it react?

Average time from reading the mouse until the frame reaches the screen; the monitor's own delay is not included.

| Load | FPS limit | FrameTempo | RTSS front edge | RTSS async |
|---|--:|--:|--:|--:|
| Steady | 165 | 3.5 ms | 6.2 ms | 🟢 **2.5 ms** |
| Steady | 240 | 3.5 ms | 4.3 ms | 🟢 **2.5 ms** |
| Variable, with spikes | 165 | 6.2 ms | 6.2 ms | 🟢 **2.4 ms** |
| Variable, with spikes | 240 | 4.4 ms | 4.4 ms | 🟢 **2.5 ms** |
| Graphics card | 165 | 3.9 ms | 6.2 ms | 🟢 **2.1 ms** |
| Graphics card | 240 | 4.2 ms | 4.3 ms | 🟢 **2.1 ms** |
| Graphics card at its limit | 165 | 🟢 **11.5 ms** | 38.8 ms | 38.8 ms |
| Graphics card at its limit | 240 | 🟢 **11.5 ms** | 38.8 ms | 38.8 ms |

With the card at its limit, frames pile up in front of it and each one adds its time to the latency.
FrameTempo notices this and empties the queue; the numbers are from after it did.

In the other rows async wins because it delivers each frame as soon as it is ready, so its latency is just the game's own work.
Delivering on pace means waiting for the slowest frame, and that wait is the difference, from 1.0 to 3.8 ms.

### How much CPU does it use?

CPU time used by the game with the limiter in it, where 100% is one full core.

| Load | FPS limit | FrameTempo | RTSS front edge | RTSS async |
|---|--:|--:|--:|--:|
| Steady | 165 | 🟢 **60%** | 89% | 92% |
| Steady | 240 | 🟢 **98%** | 102% | 106% |
| Variable, with spikes | 165 | 🟢 **47%** | 87% | 90% |
| Variable, with spikes | 240 | 🟢 **72%** | 102% | 106% |
| Graphics card | 165 | 🟢 **33%** | 52% | 53% |
| Graphics card | 240 | 🟢 **47%** | 103% | 105% |
| Graphics card at its limit | 165 | 55% | 🟢 **13%** | 🟢 **13%** |
| Graphics card at its limit | 240 | 55% | 🟢 **13%** | 🟢 **13%** |

Keeping the queue empty costs CPU, which a game limited by the graphics card usually has to spare.

### About these numbers

Each value is the median of 3 interleaved rounds of 10 seconds, on a Ryzen 5 5500 and an RTX 3060 with a 164 Hz monitor and V-Sync off.
The moment a frame reaches the screen comes from Intel's [PresentMon](https://github.com/GameTechDev/PresentMon).
FrameTempo tuned itself; RTSS uses its factory waits.

RTSS Reflex empties the queue just as FrameTempo does, with the same 11.5 ms, but the rest of the time its pace is close to that of async.
RTSS back edge was practically equal to async.

`.perf/measure/compare.mjs` collects the numbers again in about 25 minutes, with two rounds and a third only where they disagree; set `PRESENTMON` to the path of its console executable to measure up to the screen.
`node .perf/bin/ratchet.mjs measure` and then `check`, in an administrator terminal, flag any regression.

What changed in each version is in the [changelog](CHANGELOG.md).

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
