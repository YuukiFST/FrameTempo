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
| Monitor with G-Sync or FreeSync | A few FPS below the refresh rate, such as 140 on a 144 Hz monitor, so the game stays in the variable range |
| Monitor without it | The refresh rate, or an even fraction of it if the game cannot keep up: 144, 72 or 48 on 144 Hz |
| The FPS keeps dropping below the limit | A lower number, one the game holds in heavy scenes. No limiter can fix frames that are not ready in time |
| Less heat, noise or battery use | The lowest number that still feels smooth to you, such as 60 |

The first two rows are general advice, not something measured in the [comparison](#comparing-limiters).

### Mode

The mode belongs to the selected game. Click its name in the bottom right corner, or right-click the game's row.

| Mode | What it does | When to use it |
|---|---|---|
| **Precise** (default) | Delivers every frame on time and lowers the latency on its own, also when the graphics card is at its limit | Almost always. Start here |
| **Async** | Delivers each frame as soon as it is ready: the lowest latency while the PC has room to spare, with uneven frames | Competitive games, if you prefer the fastest response over smooth motion |
| **Back edge** | Another way for RTSS to time the wait. In our tests it performed almost the same as Async | Only if a game stutters in Precise |
| **Reflex** | Leaves the wait to the NVIDIA driver. In our tests it was close to Async, except with the card at its limit, where its latency is far lower | Games that support NVIDIA Reflex, on an NVIDIA card, if you want it all the time. Precise already uses it by itself while the card is at its limit |

How much latency Async saves depends on the game: from 1.0 to 5.2 ms less than Precise in the [comparison](#comparing-limiters).
With the graphics card at its limit it is the other way around: Async took 38.6 ms and Precise 11.5 ms.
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
- **Then it checks the result:** if frames start finishing late, it undoes the cut and measures once more, in case the first measurement only caught the menu.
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

We tested 7 situations, measuring each frame until it reached the screen.
This is how many of them each limiter won, ties included:

| Best result in | FrameTempo | RTSS front edge | RTSS async |
|---|--:|--:|--:|
| Smooth motion | 🟢 **7 of 7** | 🟢 **7 of 7** | 1 of 7 |
| Fast reaction | 1 of 7 | 0 of 7 | 🟢 **6 of 7** |
| Low CPU use | 🟢 **6 of 7** | 1 of 7 | 1 of 7 |

FrameTempo is as smooth as front edge, the steadiest RTSS mode, and reacts at least as fast in every situation.
Async reacts faster while the PC has room to spare, but its frames come out uneven.

In the tables below lower is better, and 🟢 marks the best result in each row; ties are all marked.

- **Steady:** every frame takes about the same work.
- **Variable:** the work drifts and has spikes, as in a real match.
- **Graphics card:** the card does most of the work, with time to spare.
- **Graphics card at its limit:** the card can only draw about 103 FPS, so the 144 FPS limit is never reached.

### Is the motion smooth?

How far the time between two frames on the screen strays from the usual, in 99% of cases (p99).

| Load | FPS limit | FrameTempo | RTSS front edge | RTSS async |
|---|--:|--:|--:|--:|
| Steady | 60 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 1.4 ms |
| Steady | 144 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 1.3 ms |
| Variable, with spikes | 60 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 3.9 ms |
| Variable, with spikes | 144 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 3.9 ms |
| Graphics card | 60 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 1.3 ms |
| Graphics card | 144 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 1.5 ms |
| Graphics card at its limit | 144 | 🟢 **0.1 ms** | 🟢 **0.1 ms** | 🟢 **0.1 ms** |

Frames that left the game more than 0.5 ms late were equally rare with FrameTempo and front edge: at most 0.07%, except with the card at its limit, where no limiter can reach 144 FPS.
With async they reached 23% in the steady load.

### How fast does it react?

Average time from reading the mouse until the frame reaches the screen; the monitor's own delay is not included.

| Load | FPS limit | FrameTempo | RTSS front edge | RTSS async |
|---|--:|--:|--:|--:|
| Steady | 60 | 3.5 ms | 16.9 ms | 🟢 **2.5 ms** |
| Steady | 144 | 3.5 ms | 7.1 ms | 🟢 **2.5 ms** |
| Variable, with spikes | 60 | 7.7 ms | 16.9 ms | 🟢 **2.5 ms** |
| Variable, with spikes | 144 | 7.1 ms | 7.1 ms | 🟢 **2.5 ms** |
| Graphics card | 60 | 3.7 ms | 16.9 ms | 🟢 **2.1 ms** |
| Graphics card | 144 | 3.9 ms | 7.1 ms | 🟢 **2.1 ms** |
| Graphics card at its limit | 144 | 🟢 **11.5 ms** | 38.6 ms | 38.6 ms |

With the card at its limit, frames pile up in front of it and each one adds its time to the latency.
FrameTempo notices this and empties the queue; the numbers are from after it did.

In the other rows async wins because it delivers each frame as soon as it is ready, so its latency is just the game's own work.
Delivering on pace means waiting for the slowest frame, and that wait is the difference, from 1.0 to 5.2 ms.

### How much CPU does it use?

CPU time used by the game with the limiter in it, where 100% is one full core.

| Load | FPS limit | FrameTempo | RTSS front edge | RTSS async |
|---|--:|--:|--:|--:|
| Steady | 60 | 🟢 **23%** | 41% | 42% |
| Steady | 144 | 🟢 **53%** | 66% | 68% |
| Variable, with spikes | 60 | 🟢 **21%** | 41% | 42% |
| Variable, with spikes | 144 | 🟢 **42%** | 67% | 69% |
| Graphics card | 60 | 🟢 **12%** | 35% | 36% |
| Graphics card | 144 | 🟢 **29%** | 46% | 47% |
| Graphics card at its limit | 144 | 55% | 🟢 **13%** | 🟢 **13%** |

Keeping the queue empty costs CPU, which a game limited by the graphics card usually has to spare.

### About these numbers

Each value is the median of 3 interleaved rounds of 10 seconds, on a Ryzen 5 5500 and an RTX 3060 with a 164 Hz monitor and V-Sync off.
The moment a frame reaches the screen comes from Intel's [PresentMon](https://github.com/GameTechDev/PresentMon).
FrameTempo tuned itself; RTSS uses its factory waits.

RTSS Reflex empties the queue just as FrameTempo does, with the same 11.5 ms, but the rest of the time its pace is close to that of async.
RTSS back edge was practically equal to async.

`.perf/measure/compare.mjs` collects the numbers again; set `PRESENTMON` to the path of its console executable to measure up to the screen.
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
