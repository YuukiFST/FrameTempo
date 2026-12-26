<img src="assets/logo.png" width="96" alt="">

# FrameTempo

Limits the FPS of each game you choose, with steady frames and low latency.
In games without an anticheat it uses its own engine.
In the others nothing of ours enters: RTSS limits them if you have it, and the NVIDIA driver if you don't.

## Getting started

1. Download the zip from [Releases](https://github.com/YuukiFST/FrameTempo/releases/latest), extract it all to one folder, open `FrameTempo.exe` and accept the administrator prompt.
2. Open the game, click **Add game** and pick it. You can also choose the `.exe` of a game that is closed.
3. Drag the game's icon to the limit, or type the number, and play.

Nothing else has to be installed.
[RTSS](https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/) is optional: it is worth having for games with an anticheat, where its pace is [far steadier](#engine-rtss-or-nvidia-driver) than the driver's, and on AMD and Intel cards.

The limit applies immediately, except on the NVIDIA driver, where it applies when the game reopens.
Closing FrameTempo does not close the game or remove its limit, but keep it open: it has to be running when a game starts for the engine to enter it.
While open, FrameTempo uses about 4 MB of memory.

**Not sure what to change?** Set the limit and leave the mode on **Precise**.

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

### Engine, RTSS or NVIDIA driver

The bottom right corner shows what limits the selected game. Click it to see why, or to change it.

| It shows | What it means |
|---|---|
| **Precise, own engine** | The game has no known anticheat, so our engine runs inside it: the lowest latency, and the limit changes without a stutter |
| **Precise, RTSS** | The game has an anticheat, may have one, or can't be checked, and RTSS is installed: only the original RTSS touches it |
| **NVIDIA driver** | The same, without RTSS: the limiter that is already in the graphics driver, the *Max Frame Rate* of the NVIDIA Control Panel |
| **Not limited** | The same, without RTSS or an NVIDIA card: nothing can limit the game from outside |

FrameTempo looks for an anticheat in the game's folder, in its process and in what Steam says about the game, and checks again right before entering.

- **When in doubt our engine stays out.** If nothing says whether a game has an anticheat, the menu offers **It has no anticheat…**. Only confirm it for games you are sure about, such as offline ones: an anticheat can ban for a program inside the game.
- **You can always keep the engine out** of a game in the same menu.
- **The limiter changes when the game reopens,** because RTSS and the driver only look at a game when it starts.
- **The engine needs** a 64-bit game on Direct3D 11, Direct3D 12 or Vulkan. The others are limited from outside.

On the NVIDIA driver:

- **It behaves like Async, not like Precise.** The average FPS is exact and the latency low, but the frames come out uneven: see [the numbers](#nvidia-driver). For smooth motion in a game with an anticheat, install RTSS.
- **A new limit applies when the game reopens,** and FrameTempo says so if it is open.
- **Only whole numbers:** 59.94 becomes 60.
- **There is one mode,** and FrameTempo does not see the game's FPS.
- **The limit stays** after FrameTempo closes. To undo it, remove the game from the list or set its limit to `0`.

### Mode

The mode belongs to the selected game. Click its name in the bottom right corner, or right-click the game's row.

| Mode | What it does | When to use it |
|---|---|---|
| **Precise** (default) | Delivers every frame on time and lowers the latency on its own, also when the graphics card is at its limit. Runs on [our engine](#engine-rtss-or-nvidia-driver) where it may enter | Almost always. Start here |
| **Async** | Delivers each frame as soon as it is ready: the lowest latency while the PC has room to spare, with uneven frames | Competitive games, if you prefer the fastest response over smooth motion. Runs on our engine too, where it may enter |
| **Back edge** | Another way for RTSS to time the wait. In our tests it performed almost the same as Async | Only if a game stutters in Precise |
| **Reflex** | Leaves the wait to the NVIDIA driver. In our tests it was close to Async, except with the card at its limit, where its latency is far lower | Games that support NVIDIA Reflex, on an NVIDIA card, if you want it all the time. Precise already uses it by itself while the card is at its limit |

**Back edge** and **Reflex** belong to RTSS and only appear when it is installed.

How much latency Async saves depends on the game: from 0.9 to 3.2 ms less than Precise in the [comparison](#comparing-limiters).
With the graphics card at its limit, RTSS's async took 38.8 ms and Precise 11.6 ms.
On our engine Async empties the card's queue too, and took 11.7 ms.
In RTSS itself, Precise appears as *front edge sync*.

### All other games

The last row applies to every game that has no row of its own.

- **Use it** for one limit across everything, such as the monitor's refresh rate.
- **Leave it off** to limit only the games on the list.
- **Add the games you play most anyway:** this row always goes through RTSS or the NVIDIA driver, with no latency reduction.

### Removing a game

Select it and press **Delete**, or use the mode menu.
With RTSS, this deletes the game's profile, including any other RTSS setting saved in it.
The game goes back to following **All other games**.
**Undo** restores it.

### Reading the numbers

- **Title bar:** the FPS and latency of the selected game or, if it is closed, of another open one.
- **Ticks on a row:** the FPS of the slowest recent frames. One tick next to the limit is smooth motion; spread-out ticks mean the pace is varying.

## How Precise lowers latency

### With the engine

- **It starts each frame as late as it can.** The engine forecasts how long the next frame will take from the last ones, and holds the game just before it reads the mouse. The input is fresher and the frame still leaves on time.
- **It learns heavy frames that come at even intervals,** as in a game that runs its physics or redraws its interface a fixed number of times per second. Only those get extra time, instead of every frame. Learning takes about 15 seconds.
- **It weighs spikes.** A rare slow frame is hidden only when that costs little latency. In a game with frequent spikes the reduction is smaller, because pace comes first.
- **It keeps the graphics card's queue empty.** When the card can't keep up, the next frame only starts when the card is about to be free.
- **It works on any graphics card in principle,** since it uses nothing specific to NVIDIA, but it was only tested on one.

### On RTSS

- **Part of the wait moves to before the game reads the mouse.** After 30 seconds of play in the foreground, FrameTempo adds up the time the processor and the graphics card spend on each frame, and picks a cut that fits 99.8% of them.
- **It keeps checking for as long as you play:** if the FPS falls even 0.5% below the limit or frames start finishing late, it undoes the cut and measures once more. The chosen cut is saved for the next time.
- **When the card can't keep up,** the *Low Latency Mode* of the NVIDIA driver, which FrameTempo sets to *Ultra* for the game, keeps frames from piling up. It applies from the next time the game opens, and to Direct3D only.
- **Where that has no effect,** after 10 seconds with a queue it switches the game to RTSS's Reflex mode, which also empties it, and returns after 20 seconds at your limit. The mode shown stays **Precise**.
- **Each change costs one frame of about 48 ms,** because RTSS rereads the profile. After a few of them in the same session, FrameTempo stops switching.
- **It needs an NVIDIA card,** because only its driver reports these times to RTSS. On AMD and Intel cards the pace is that of front edge, with its latency.

## Comparing limiters

Open `FrameTempoBench.exe`: it runs like a game and shows pace, latency, charts and the limiter it detected.
Keys 1 to 5 change the load and F11 toggles full screen.

### Where FrameTempo is better, and where it is worse

There are two goals, and no limiter reaches both: an even pace means waiting for the slowest frame, and that wait is latency.
So each mode is compared with the RTSS mode that has the same goal, in 7 situations at 165 and 240 FPS, measuring each frame until it reached the screen.

| FrameTempo | Compared with | Smooth motion | Fast reaction | Low CPU use |
|---|---|---|---|---|
| **Precise**, own engine | RTSS front edge | 🟢 better in 1, tied in 6 | 🟢 better in 7 | 🟢 better in 6, tied in 1 |
| **Async**, own engine | RTSS async | tied in 7 | 🟢 better in 1, tied in 6 | 🟢 better in 6, tied in 1 |
| **Precise on RTSS**, in games with an anticheat | RTSS front edge | tied in 7 | 🟢 better in 4, tied in 3 | 🟢 better in 6, 🔴 worse in 1 |

Where it loses:

- **Precise reacts slower than RTSS async,** by 0.2 to 2.9 ms while the PC has room to spare. Our Async is the answer to that one, and it is as uneven as RTSS's: 0.7 to 1.8 ms of pace error, where Precise has 0.1 ms.
- **On RTSS with the card at its limit it uses more CPU,** 34% against 13%: that is the price of emptying the card's queue there.
- **Without RTSS, games with an anticheat lose the even pace:** see [NVIDIA driver](#nvidia-driver).
- **framepacer** has a [section of its own](#framepacer), because it was not measured again.

In the tables below lower is better. 🟢 is better than the RTSS mode in the last column, 🔴 is worse, and no mark is a tie: up to 0.1 ms or 3 points of CPU, which is how far two rounds of the same limiter can be apart.

- **Steady:** every frame takes about the same work.
- **Variable:** the work drifts and has spikes, as in a real match.
- **Graphics card:** the card does most of the work, with time to spare.
- **Graphics card at its limit:** the card can only draw about 103 FPS, so the limit is never reached.

### For smooth motion: Precise and front edge

**Pace:** how far the time between two frames on the screen strays from the usual, in 99% of cases (p99).

| Load | FPS limit | FrameTempo Precise | FrameTempo on RTSS | RTSS front edge |
|---|--:|--:|--:|--:|
| Steady | 165 | 0.1 ms | 0.1 ms | 0.1 ms |
| Steady | 240 | 0.1 ms | 0.1 ms | 0.1 ms |
| Variable, with spikes | 165 | 0.1 ms | 0.1 ms | 0.1 ms |
| Variable, with spikes | 240 | 🟢 **0.1 ms** | 1.2 ms | 1.2 ms |
| Graphics card | 165 | 0.1 ms | 0.1 ms | 0.1 ms |
| Graphics card | 240 | 0.1 ms | 0.1 ms | 0.1 ms |
| Graphics card at its limit | 240 | 0.1 ms | 0.1 ms | 0.1 ms |

After a spike, the engine recovers the lost time a little on each frame instead of all at once, which is what the Variable row at 240 FPS shows.
Frames that left the game more than 0.5 ms late were about as rare as with front edge: at most 0.7%, only in the variable load.

**Latency:** average time from reading the mouse until the frame reaches the screen; the monitor's own delay is not included.

| Load | FPS limit | FrameTempo Precise | FrameTempo on RTSS | RTSS front edge |
|---|--:|--:|--:|--:|
| Steady | 165 | 🟢 **3.3 ms** | 🟢 **3.5 ms** | 6.2 ms |
| Steady | 240 | 🟢 **3.4 ms** | 🟢 **3.5 ms** | 4.3 ms |
| Variable, with spikes | 165 | 🟢 **5.4 ms** | 6.2 ms | 6.2 ms |
| Variable, with spikes | 240 | 🟢 **3.1 ms** | 4.4 ms | 4.4 ms |
| Graphics card | 165 | 🟢 **2.3 ms** | 🟢 **3.9 ms** | 6.2 ms |
| Graphics card | 240 | 🟢 **2.3 ms** | 4.2 ms | 4.3 ms |
| Graphics card at its limit | 240 | 🟢 **11.6 ms** | 🟢 **11.5 ms** | 38.6 ms |

With the card at its limit, frames pile up in front of it and each one adds its time to the latency.
FrameTempo keeps that queue empty, on RTSS through the NVIDIA driver.

In the Graphics card load the benchmark redraws its panel 5 times per second, and those frames take twice as long as the others.
The engine sees them coming, which is where the 2.3 ms come from; a game without heavy frames at even intervals gains nothing from that.

**CPU** used by the game with the limiter in it, where 100% is one full core.

| Load | FPS limit | FrameTempo Precise | FrameTempo on RTSS | RTSS front edge |
|---|--:|--:|--:|--:|
| Steady | 165 | 🟢 **51%** | 🟢 **60%** | 89% |
| Steady | 240 | 🟢 **68%** | 🟢 **98%** | 103% |
| Variable, with spikes | 165 | 🟢 **47%** | 🟢 **47%** | 86% |
| Variable, with spikes | 240 | 🟢 **71%** | 🟢 **72%** | 103% |
| Graphics card | 165 | 🟢 **32%** | 🟢 **33%** | 50% |
| Graphics card | 240 | 🟢 **46%** | 🟢 **47%** | 103% |
| Graphics card at its limit | 240 | 14% | 🔴 34% | 13% |

### For the fastest reaction: the two Async modes

The measures are the same.

**Pace:**

| Load | FPS limit | FrameTempo Async | RTSS async |
|---|--:|--:|--:|
| Steady | 165 | 1.4 ms | 1.4 ms |
| Steady | 240 | 1.4 ms | 1.4 ms |
| Variable, with spikes | 165 | 0.7 ms | 3.1 ms |
| Variable, with spikes | 240 | 1.8 ms | 1.7 ms |
| Graphics card | 165 | 1.6 ms | 1.6 ms |
| Graphics card | 240 | 1.8 ms | 1.8 ms |
| Graphics card at its limit | 240 | 0.2 ms | 0.1 ms |

In the variable load the rounds of each limiter were further apart than the two limiters, from 0.5 to 3.8 ms at 165 FPS and from 0.8 to 2.2 ms at 240 FPS, so it counts as a tie.

**Latency:**

| Load | FPS limit | FrameTempo Async | RTSS async |
|---|--:|--:|--:|
| Steady | 165 | 2.5 ms | 2.5 ms |
| Steady | 240 | 2.5 ms | 2.5 ms |
| Variable, with spikes | 165 | 2.4 ms | 2.5 ms |
| Variable, with spikes | 240 | 2.5 ms | 2.5 ms |
| Graphics card | 165 | 2.1 ms | 2.1 ms |
| Graphics card | 240 | 2.1 ms | 2.1 ms |
| Graphics card at its limit | 240 | 🟢 **11.7 ms** | 38.7 ms |

While the PC has room to spare, the latency of async is just the game's own work, so no limiter can go lower without the game doing less.

**CPU:**

| Load | FPS limit | FrameTempo Async | RTSS async |
|---|--:|--:|--:|
| Steady | 165 | 🟢 **46%** | 92% |
| Steady | 240 | 🟢 **68%** | 106% |
| Variable, with spikes | 165 | 🟢 **46%** | 89% |
| Variable, with spikes | 240 | 🟢 **73%** | 106% |
| Graphics card | 165 | 🟢 **26%** | 53% |
| Graphics card | 240 | 🟢 **38%** | 105% |
| Graphics card at its limit | 240 | 14% | 13% |

### NVIDIA driver

What limits games with an anticheat when RTSS is not installed, at 240 FPS:

| Load | Measure | NVIDIA driver | RTSS front edge | RTSS async |
|---|---|--:|--:|--:|
| Steady | Pace | 1.4 ms | 0.1 ms | 1.4 ms |
| Steady | Latency | 2.5 ms | 4.3 ms | 2.5 ms |
| Steady | CPU | 90% | 103% | 106% |
| Graphics card at its limit | Pace | 0.1 ms | 0.1 ms | 0.1 ms |
| Graphics card at its limit | Latency | 11.5 ms | 38.7 ms | 38.7 ms |
| Graphics card at its limit | CPU | 36% | 13% | 13% |

It is an async that uses a little less CPU, until the card is at its limit: there FrameTempo's Low Latency Mode cuts the latency and costs CPU.

### framepacer

framepacer was last measured with an early version of FrameTempo, at 144 FPS and only until the frame left the game, in the same rounds as RTSS front edge:

| Load, 144 FPS | Measure | framepacer | RTSS front edge |
|---|---|--:|--:|
| Steady | Pace | 0.002 ms | 0.003 ms |
| Steady | Latency | 6.9 ms | 6.9 ms |
| Steady | CPU | 46% | 62% |
| Variable, with spikes | Pace | 0.003 ms | 0.003 ms |
| Variable, with spikes | Latency | 6.9 ms | 6.9 ms |
| Variable, with spikes | CPU | 36% | 68% |
| Graphics card | Pace | 0.002 ms | 0.003 ms |
| Graphics card | Latency | 6.9 ms | 6.9 ms |
| Graphics card | CPU | 18% | 45% |

It paces and reacts like front edge, for less CPU. Next to the results above, that suggests, without proving it:

| Compared with framepacer | FrameTempo Precise | Based on |
|---|---|---|
| Fast reaction | 🟢 Better | framepacer holds the finished frame for the whole wait, as front edge does |
| Smooth motion, with room to spare | Tied | Both stay at the smallest error the screen can show |
| Smooth motion, when the game barely reaches the limit | Tied | In a simulation both had the same pace error, steadier than front edge, and lost 2 to 11 FPS; the engine lost up to 0.4 FPS less |
| Low CPU use | Unknown, and framepacer may be better in the Graphics card load | It used 26 to 60% less than front edge, and Precise 32 to 56% less, at other limits |
| Graphics card at its limit | Unknown | framepacer was never measured there |

### Does changing the limit stutter?

Switching between 240, 165 and 60 FPS while playing, on the engine no frame took longer than the slower of the two limits asks for.
On RTSS each change costs one frame of about 48 ms.

### About these numbers

Each value of Precise and of front edge is the median of 2 or 3 interleaved rounds of 10 seconds, on a Ryzen 5 5500 and an RTX 3060 with a 164 Hz monitor and V-Sync off.
Precise was measured again with version 1.5.0, in rounds of its own.
The two Async modes and the NVIDIA driver were measured the same way with version 1.4.0; FrameTempo Async with the card at its limit ran just before its last fix, which does not affect that load.
FrameTempo on RTSS is from version 1.2.1, except with the card at its limit. That row and the driver with the card at its limit were also measured with 1.5.0.
The moment a frame reaches the screen comes from Intel's [PresentMon](https://github.com/GameTechDev/PresentMon).
FrameTempo tuned itself; RTSS uses its factory waits.
The benchmark is a synthetic Direct3D 11 game. Direct3D 12 and Vulkan were only tested in hidden test programs, and AMD, Intel, VRR and real games not at all.

RTSS Reflex also empties the queue, with 11.5 ms, but the rest of the time its pace is close to that of async.
RTSS back edge was practically equal to async.

`.perf/measure/compare.mjs` collects the numbers again with two rounds and a third only where they disagree. The full run takes about an hour, so pick the limiters with `--only`; set `PRESENTMON` to the path of its console executable to measure up to the screen.
`node .perf/bin/ratchet.mjs measure` and then `check`, in an administrator terminal, flag any regression.

What changed in each version is in the [changelog](CHANGELOG.md).

## Building

Requires [Rust](https://rustup.rs) and Visual Studio Build Tools 2022 with C++, which Rust also uses:

```
cargo build --release
cargo build --release --lib --manifest-path engine\Cargo.toml
mkdir dist
copy target\release\FrameTempo.exe dist
copy engine\target\release\FrameTempoEngine64.dll dist
bench\build.cmd dist
```

## How it works

A game has one limiter at a time, and FrameTempo picks it before the game starts.
Without RTSS the list of games lives in `%APPDATA%\FrameTempo\games.txt`. With it the list is RTSS's own profiles, copied to that file so that nothing is lost if you uninstall it.

**On the engine,** it loads `FrameTempoEngine64.dll` into the game, which places itself around the call that sends each frame to the screen.
The finished frame waits there for its turn, and the rest of the wait comes right after, before the game reads its input.
The limit comes through shared memory, so changing it costs nothing.
RTSS is kept out of these games with `EnableHooking=0` in their profile, because its hook would come between the wait and Windows, and the driver with a limit of 0.
FrameTempo gives them back when it closes; if it is ended by force, that happens the next time it opens.
The Vulkan part uses [MinHook](https://github.com/TsudaKageyu/minhook).

**On RTSS,** nothing of ours enters the game.
FrameTempo writes profiles through the `RTSSHooks64.dll` API and the wait keys in the profile file, and reads the FPS from the `RTSSSharedMemoryV2` shared memory, both described in the SDK that ships with RTSS.
Only the original, signed RTSS DLL enters the game; if an anticheat rejects it, FrameTempo cannot limit that game either.

**On the NVIDIA driver,** nothing of ours enters the game either.
FrameTempo writes the *Max Frame Rate* setting of the game's driver profile through [NVAPI](https://github.com/NVIDIA/nvapi), the same place the NVIDIA Control Panel uses.
In the games on RTSS and on the driver it also sets *Low Latency Mode* to *Ultra* there, unless you already chose a value, and removes it with the game.

FrameTempo never hides from an anticheat or changes one.
