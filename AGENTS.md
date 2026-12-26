# FrameTempo

Limits the FPS of each game in one of three ways, and the window shows which:

- **Engine** (`engine/`, Precise and Async): our DLL inside games with no anticheat.
- **RTSS from outside, when it is installed:** games with an anticheat, and any game in doubt.
- **The NVIDIA driver, without RTSS** (`src/nvidia.rs`): those same games. FrameTempo must work with nothing else installed; `src/store.rs` picks between RTSS and our own list in `src/alone.rs`.

Nothing of ours enters a game limited from outside, and we never hide from an anticheat or work around one. `src/anticheat.rs` gives the verdict and `src/routes.rs` acts on it; only the verdict `Unknown` can be overruled by the player.

Priorities, in order: steady FPS, latency, CPU. Optimize for people on 165 and 240 Hz monitors.
`README.md` explains how it works, `DESIGN.md` rules the window. Everything in the repository is in English.

## Goal: better than RTSS and framepacer

The standing goal is for FrameTempo to beat both in every metric that can be beaten, and to keep improving.
When a task is to improve FrameTempo or touches the limiter, work through these steps. In any other task, finish it and end with the best improvement you noticed.

1. **Start from how the two work**, using [REA](https://github.com/morluto/rea) (the `rea` CLI, with Ghidra). Read the reports in `docs/analysis/` first (local, not in git), then use REA on what they leave open or on a version newer than theirs.
   - **framepacer:** static analysis, decompiling included. Describe the method in your own words and write our own code. Leave its licensing code alone, and run it only from a licensed copy.
   - **RTSS:** its license says "You may not decompile, disassemble or otherwise reverse engineer this product". Keep REA to what a file shows without disassembly (`inspect-artifact`, `inspect-native-exports`), and learn the behavior from the SDK, the help files, the shared memory and measurements.
2. **Find the gap:** the metric where one of them wins, by how much in the README tables, and the mechanism behind it. Rank the ideas by gain in steady FPS, then latency, then CPU.
3. **Choose the design that wins, whatever it takes.** Changing the stack, rewriting a part and adding or downloading a dependency are approved in advance; take it from its official source and say why it is needed.
   The exception is anything that puts our code in more games than today, or loosens the anticheat check: bring the user the gain and the risk first.
4. **Prove it** with the row of the table below that matches, after the user's yes. Keep the change only if it improves a metric without making a higher priority one worse.
5. **Record it:** the changelog, and "Already settled" for what did not work.

The pass ends when an improvement is proven, or when every ranked idea has a written reason for being rejected. Say plainly when nothing is left.

## Measuring

**Never open a game, or run anything from a game's folder, without the user's permission.** Test with `FrameTempoBench.exe` or a program of ours.
Default to no measurement: reading the code and building settle most changes.
The benchmark takes over the user's screen, so **ask before running it**, saying which command and how many minutes, and run it only after a yes.
A request to review or fix the methodology is a request to edit files. This section replaces the measure-every-change routine of general performance skills.

Pick the one row that matches the change, run it once on the final code, and stop:

| Change | Measure | Time |
|---|---|--:|
| Docs, window, icons, text, scripts in `.perf` | Nothing: `cargo build --release`, or `node --check` for a script | - |
| `tuning.rs`, `live.rs` | `bench.mjs --limiter frametempo-rtss --scenario step --fps 240 --warmup 100 --seconds 10`: `fps` must be 240 | 2 min |
| `engine/` | `bench.mjs --limiter engine --fps 240`, with `PRESENTMON` set, in the load the change is about: `uniform --warmup 12`, `gpu --warmup 30`, `drift --warmup 25`, `saturated --warmup 15`. Then `drift`, if it was another. For a limit change, add `--then 3=165,6=60` | 1 min |
| `routes.rs`, `src/engine.rs`, `app/limiter.rs` | `bench.mjs --limiter frametempo --fps 240 --warmup 15`: latency near 3500 on the screen, which only the engine reaches | 1 min |
| `nvidia.rs`, `alone.rs`, `store.rs` | Nothing on the screen: `cargo run --release --example driver` and a hidden program of ours. With `bench.mjs --limiter driver` only if the driver's setting changes | - |
| `gpu.rs`, `queues.rs` | The same with `--scenario saturated --warmup 40`, and `PRESENTMON` set: `screen_latency_us_mean` near 11500 | 1 min |
| `PRECISE_WAIT` in `profiles.rs` | Put the new keys in `ratchet.json`, then `ratchet.mjs measure` and `check` | 2 min |
| Memory use | `ratchet.mjs measure --only idle.private_mb`, then `check` with the same filter | 1 min |
| A release that changes the numbers in the README | `compare.mjs`, once, with `--only` for the limiters whose code changed | 10 min each |

- **A bug fix** also gets its row's run on the old executable, to show the bug before the fix. That makes two runs, no more.
- **Repeat only on disagreement.** Two rounds within the tolerance in `compare.mjs` are the answer; it adds a third by itself when they disagree. More rounds never fix a wrong setup: find the cause instead.
- **One limit is enough** unless the change depends on the frame time. Use 240, the tighter one. Use 165 and 240 for the README, and leave 60, 144 and 280 out.
- **Compare with RTSS front edge** when judging pace, and add async only for the README.
- **Reuse published numbers** while the code behind them is unchanged. A version bump or a documentation change needs no new run.
- **The README compares each mode with the RTSS mode of the same goal:** Precise with front edge, Async with async. 🟢 is better, 🔴 is worse, and a tie (up to 0.1 ms or 3 points of CPU, or rounds that overlap) has no mark and is not a win.
- **Report what a run does not prove:** it is one PC, a synthetic game, a 164 Hz monitor and no VRR.

What each tool is for: `ratchet.mjs` measures RTSS with fixed keys, so it catches changes in the waits but never in the tuning. `bench.mjs --limiter frametempo-rtss` is the one that exercises the tuning, `--limiter engine` the engine alone (`engine-async` in Async), `--limiter driver` the NVIDIA driver, and `--limiter frametempo` the app putting the engine in the game.
CPU comes from `measured_cpu_percent` (cycles); `game_cpu_percent` uses the Windows clock and is off by dozens of points.
On RTSS FrameTempo learns for 30 s, so a shorter warmup measures plain front edge.
Run nothing else on the graphics card meanwhile, agents and browsers included: it shows in the pace. When the pace looks bad, run front edge right after: if it is as bad, the cause is outside.
Build the engine with `--lib --examples`; `--examples` alone leaves the old DLL in place.

## Already settled

Start new ideas from here. Reopen one with new evidence, or when a different design removes the reason behind it.

- **On RTSS every profile change costs the game one frame of about 48 ms**, the cost of RTSS rereading the profile. The per-game reload flag and the renderer keys were measured and do not reduce it, so change profiles rarely.
- **framepacer waits like front edge** (static analysis and simulation) for less CPU, and was only measured at 60, 144 and 280 FPS, in the first versions of the README. Measuring it again needs a licensed copy. It is steadier only when the game barely reaches the limit, and loses 2 to 4 FPS there.
- **No limiter wins everything:** even delivery means waiting for the slowest frame, so async stays faster while the PC has room to spare, even with the engine inside the game.
- **The spike load at 165 FPS cannot go below about 5.2 ms to Windows with as few late frames as front edge.** At 4.3 ms at least 0.295% are late, against 0.203%, even for a limiter that knows the load exactly. The proof is in `docs/analysis/spike-load-165-bound.md`.
- **The NVIDIA driver's limiter** needs neither RTSS nor code in the game: the average FPS is exact, but it behaves like async, not front edge: 1.4 ms of pace error and 2.5 ms of latency in `uniform` at 240, and 38.7 ms in `saturated`. A test with constant work hides the uneven pace. It only takes whole numbers and reads its limit when the game opens. Each session with the driver's settings takes 160 to 200 ms, nearly all of it to load them, so keep it off the window's thread.
- **Low Latency Mode Ultra in the driver's profile empties the card's queue from outside,** with or without RTSS: 38.6 to 11.5 ms in `saturated` with the same FPS, for 35% of CPU against 13%. The other loads do not change. Its pre-rendered frames setting alone gives 19.5 ms and 101% of CPU. In RTSS's Reflex mode neither `ReflexSetSleepModePerFrame=0` nor another limit lowers the 57% of CPU.
- **Heavy frames at even intervals set the latency of every frame** unless they are forecast (`engine/src/beat.rs`). In the `gpu` load they come from the benchmark's own panel, redrawn every 200 ms.
- **When the game barely reaches the limit the engine ties with framepacer** (simulation). Recovering lost time faster there gives up to 2.5 FPS more, but raises the mean pace error from 0.08 to 0.13 ms, so it was left out.
- **In Async the start of each frame must be exact.** Waking on a timer tick there added 0.14 ms of pace error; the exact wait costs 6 points of CPU.
- **RTSS decides whether to enter a game when it opens.** `EnableHooking` does nothing to a running game, so the limiter only changes when the game reopens.
- **RTSS's hook adds about 13 us of jitter between our wait and Present,** so RTSS stays out of the engine's games.
- **Windows' high resolution timer wakes on 0.5 ms ticks** that can be forecast within 30 us, but misses about one in five asked for less than 0.4 ms ahead, unless it is set right after waking on a tick or two ticks early (`Waiter::arm`). The ticks cannot be moved, so an exact wait spins half a tick on average.
- **Precise starts frames exactly on time** where the wait has room to sleep: 0.1 to 0.25 ms less latency. Always doing it costs 15 points of CPU in `uniform` at 240, and 3 with the card at its limit, for nothing.
- **While it waits the thread needs high priority:** on a busy PC, 2.4% of frames left over 0.1 ms late without it, and 0.1% with it, in a synthetic loop.
- **The card also stops between frames to draw the desktop.** Only the time from the end of a frame until the game sends the next one means that the game was late.
- **Timestamps on the card cost 31 us per frame in Direct3D 12,** so there and in Vulkan the idle time comes from the processor's clock.
- **The RTSS license forbids decompiling it.** Use its SDK, its help and measurements.
- **The cap for VRR** leaves about 0.15 ms per frame: 160 on 165 Hz, 232 on 240 Hz. This is a calculation, not a measurement.

## Releasing

Publish only when the user says so; the tag is part of that yes.

1. Raise the version in `Cargo.toml`, `engine/Cargo.toml` and `app.rc`, build the app and the engine, and copy `FrameTempo.exe`, `FrameTempoEngine64.dll` and `engine/MinHook-LICENSE.txt` to `dist`. Run `bench\build.cmd dist` if `bench/` changed.
2. Add the version to the top of `CHANGELOG.md` as a table: metric, situation, previous version, this version, 🟢 or 🔴 with the difference.
   **List what got worse beside what got better**, and use only measured numbers. Something with no number is one line of a few words ("Added: ..."). No paragraphs and no explanations.
3. Zip those files and `FrameTempoBench.exe` as `dist/FrameTempo-<version>.zip`.
4. Create the release `v<version>` with that table, one line on how to update (close the games first: an open one keeps the DLL locked), the known limits and the SHA-256 of the zip, following the previous release.

## Keeping this file true

In the same commit that settles a question, changes a tool or gets a correction from the user, update the line here that it affects. Replace the old line instead of adding a second one.
Save each new analysis report in `docs/analysis/`.
