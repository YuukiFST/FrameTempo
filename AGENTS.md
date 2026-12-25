# FrameTempo

Limits the FPS of each game by configuring RTSS from outside; nothing of ours enters the game, which keeps it usable where the anticheat accepts RTSS.
Priorities, in order: steady FPS, latency, CPU. Optimize for people on 165 and 240 Hz monitors.
`README.md` explains how it works, `DESIGN.md` rules the window. Everything in the repository is in English.

## Measuring

Default to no measurement: reading the code and building settle most changes.
The benchmark takes over the user's screen, so **ask before running it**, saying which command and how many minutes, and run it only after a yes.
A request to review or fix the methodology is a request to edit files. This section replaces the measure-every-change routine of general performance skills.

Pick the one row that matches the change, run it once on the final code, and stop:

| Change | Measure | Time |
|---|---|--:|
| Docs, window, icons, text, scripts in `.perf` | Nothing: `cargo build --release`, or `node --check` for a script | - |
| `tuning.rs`, `live.rs` | `bench.mjs --limiter frametempo --scenario step --fps 240 --warmup 100 --seconds 10`: `fps` must be 240 | 2 min |
| `gpu.rs` | The same with `--scenario saturated --warmup 40`, and `PRESENTMON` set: `screen_latency_us_mean` near 11500 | 1 min |
| `PRECISE_WAIT` in `profiles.rs` | Put the new keys in `ratchet.json`, then `ratchet.mjs measure` and `check` | 2 min |
| Memory use | `ratchet.mjs measure --only idle.private_mb`, then `check` with the same filter | 1 min |
| A release that changes the numbers in the README | The full `compare.mjs`, once | 25 min |

- **A bug fix** also gets its row's run on the old executable, to show the bug before the fix. That makes two runs, no more.
- **Repeat only on disagreement.** Two rounds within the tolerance in `compare.mjs` are the answer; it adds a third by itself when they disagree. More rounds never fix a wrong setup: find the cause instead.
- **One limit is enough** unless the change depends on the frame time. Use 240, the tighter one. Use 165 and 240 for the README, and leave 60, 144 and 280 out.
- **Compare with RTSS front edge** when judging pace, and add async only for the README.
- **Reuse published numbers** while the code behind them is unchanged. A version bump or a documentation change needs no new run.
- **Report what a run does not prove:** it is one PC, a synthetic game, a 164 Hz monitor and no VRR.

What each tool is for: `ratchet.mjs` measures RTSS with fixed keys, so it catches changes in the waits but never in the tuning. `bench.mjs --limiter frametempo` is the one that exercises the tuning.
CPU comes from `measured_cpu_percent` (cycles); `game_cpu_percent` uses the Windows clock and is off by dozens of points.
FrameTempo learns for 30 s, so a shorter warmup measures plain front edge.

## Already settled

Take these as known; reopen one only with new evidence.

- **Every profile change costs the game one frame of about 48 ms**, the cost of RTSS rereading the profile. The per-game reload flag and the renderer keys were measured and do not reduce it, so change profiles rarely.
- **framepacer waits like front edge** (static analysis and simulation). It is steadier only when the game barely reaches the limit, and loses 2 to 4 FPS there.
- **No limiter wins everything:** even delivery means waiting for the slowest frame, so async stays faster while the PC has room to spare. Closing that gap needs code inside the game.
- **The RTSS license forbids decompiling it.** Use its SDK, its help and measurements.
- **The cap for VRR** leaves about 0.15 ms per frame: 160 on 165 Hz, 232 on 240 Hz. This is a calculation, not a measurement.

## Releasing

Publish only when the user says so; the tag is part of that yes.

1. Raise the version in `Cargo.toml` and `app.rc`, build, and copy `FrameTempo.exe` to `dist`. Run `bench\build.cmd dist` if `bench/` changed.
2. Add the version to the top of `CHANGELOG.md`: what the player notices, why it happened and the number before and after. Leave out internal refactors.
3. Zip the two executables as `dist/FrameTempo-<version>.zip`.
4. Create the release `v<version>` with the changelog entry, how to update, known limits and the SHA-256 of the zip, following the previous release.

## Keeping this file true

In the same commit that settles a question, changes a tool or gets a correction from the user, update the line here that it affects. Replace the old line instead of adding a second one.
