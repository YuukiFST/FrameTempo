// Measures an FPS limiter with dist/FrameTempoBench.exe and prints JSON. Requires an administrator terminal and RTSS open.
// node bench.mjs --limiter none|rtss|frametempo|frametempo-async|frametempo-rtss|engine|engine-async|driver|framepacer [--profile Key=value,...] --fps 240 [--seconds 6] [--warmup 3] [--keep frames.csv]
//               [--scenario uniform|drift|gpu|step|saturated] [--seed 42]
// frametempo: opens dist/FrameTempo.exe minimized, or the one in FRAMETEMPO, and it puts its own engine in the game about 5 s after it opens.
// frametempo-async and engine-async: the same as the ones without it, in the Async mode.
// driver: the limiter of the NVIDIA driver, as FrameTempo sets it without RTSS (cargo build --release --example driver).
// frametempo-rtss: the same on the RTSS path, which tunes itself during the warmup: it must be 45 s for it to choose the latency cut.
// engine: puts engine/target/release/FrameTempoEngine64.dll straight in the game, without FrameTempo.exe (cargo build --release --lib --examples in engine).
//   --then 10=240,15=60 changes the limit that many seconds after the measured part starts, and adds limit_change_worst: the longest frame around the
//   changes, as a multiple of the longer of the two periods.
// PRESENTMON points to the PresentMon 2 console executable and adds the screen_* columns: pace and latency up to the screen, not just up to Windows.
// framepacer: FRAMEPACER_DIR points to a disposable copy of its folder, whose settings.ini is rewritten.
import { spawn, spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const { values: options } = parseArgs({ options: {
  limiter: { type: "string", default: "rtss" }, profile: { type: "string", default: "" }, fps: { type: "string", default: "240" },
  seconds: { type: "string", default: "6" }, warmup: { type: "string", default: "3" }, keep: { type: "string" },
  scenario: { type: "string", default: "uniform" }, seed: { type: "string", default: "42" }, then: { type: "string", default: "" },
} });
const game = fileURLToPath(new URL("../../dist/FrameTempoBench.exe", import.meta.url));
const profilePath = "C:/Program Files (x86)/RivaTuner Statistics Server/Profiles/FrameTempoBench.exe.cfg";
const settings = join(process.env.APPDATA, "FrameTempo", "engine.txt");
const fps = Number(options.fps), warmup = Number(options.warmup);

const usesFrameTempo = options.limiter.startsWith("frametempo"), isAsync = options.limiter.endsWith("-async");

const work = mkdtempSync(join(tmpdir(), "frametempo-bench-"));
const saved = join(work, "saved.cfg"), hadProfile = existsSync(profilePath);
if (hadProfile) copyFileSync(profilePath, saved);
let result, app, savedSettings;
try {
  writeFileSync(profilePath, profileText());
  if (options.limiter === "framepacer") await startFramepacer();
  if (usesFrameTempo) await startFrameTempo();
  if (options.limiter.startsWith("engine")) startEngine();
  if (options.limiter === "driver") limitWithDriver(options.fps);
  const log = join(work, "frames.csv"), screenLog = join(work, "screen.csv");
  const monitor = process.env.PRESENTMON && spawn(process.env.PRESENTMON, ["--process_name", "FrameTempoBench.exe", "--output_file", screenLog, "--v1_metrics", "--qpc_time",
    "--terminate_on_proc_exit", "--stop_existing_session", "--session_name", "FrameTempoBenchScreen"], { stdio: "ignore" });
  const hasFinished = monitor && new Promise(resolve => monitor.once("exit", resolve));
  if (monitor) await new Promise(resolve => setTimeout(resolve, 1000));
  const run = spawnSync(game, ["--fullscreen", "--seconds", String(warmup + Number(options.seconds)), "--out", log,
    "--warmup", String(warmup), "--scenario", options.scenario, "--seed", options.seed], { encoding: "utf8" });
  if (run.status !== 0) throw new Error(`The game exited with ${run.status} ${run.error ?? ""}`);
  if (options.keep) copyFileSync(log, options.keep);
  result = analyze(readFileSync(log, "utf8"));
  if (monitor) {
    // PresentMon sometimes misses the end of the game, so its session is closed from outside.
    const patience = setTimeout(() => spawnSync(process.env.PRESENTMON, ["--terminate_existing_session", "--session_name", "FrameTempoBenchScreen"]), 3000);
    await hasFinished;
    clearTimeout(patience);
    if (process.env.KEEP_SCREEN) copyFileSync(screenLog, process.env.KEEP_SCREEN);
    Object.assign(result, analyzeScreen(readFileSync(log, "utf8"), readFileSync(screenLog, "utf8")));
  }
} finally {
  app?.kill();
  if (usesFrameTempo) savedSettings ? writeFileSync(settings, savedSettings) : rmSync(settings, { force: true });
  // On the RTSS path FrameTempo also changes the driver, and it is closed before it can undo that.
  if (options.limiter === "driver" || usesFrameTempo) limitWithDriver();
  if (options.limiter === "framepacer") spawnSync("taskkill", ["/IM", "framepacer.exe", "/F"]);
  if (hadProfile) copyFileSync(saved, profilePath); else rmSync(profilePath, { force: true });
  rmSync(work, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 });
}
console.log(JSON.stringify(result));

async function startFramepacer() {
  const directory = process.env.FRAMEPACER_DIR;
  if (!directory) throw new Error("Set FRAMEPACER_DIR.");
  writeFileSync(join(directory, "settings.ini"), `[framepacer]\r\nversion=1\r\nfps=${fps}\r\nenabled=1\r\n`);
  spawn(join(directory, "framepacer.exe"), { cwd: directory, detached: true, stdio: "ignore" }).unref();
  await new Promise(resolve => setTimeout(resolve, 4000));
}

async function startFrameTempo() {
  const path = process.env.FRAMETEMPO ?? fileURLToPath(new URL("../../dist/FrameTempo.exe", import.meta.url));
  // The benchmark is a program FrameTempo knows nothing about, so its limiter is chosen here as the player would in the menu.
  savedSettings = existsSync(settings) ? readFileSync(settings) : undefined;
  mkdirSync(dirname(settings), { recursive: true });
  writeFileSync(settings, `frametempobench.exe|${options.limiter === "frametempo-rtss" ? "rtss" : "confirmed"}|rtss|${game}\n`);
  app = spawn("powershell", ["-NoProfile", "-Command", `(Start-Process '${path}' -WindowStyle Minimized -PassThru).Id`], { stdio: ["ignore", "pipe", "ignore"] });
  const pid = Number(await new Promise(resolve => app.stdout.once("data", data => resolve(String(data).trim()))));
  app = { kill: () => process.kill(pid) };
  await new Promise(resolve => setTimeout(resolve, 4000));
}

function startEngine() {
  const path = fileURLToPath(new URL("../../engine/target/release/examples/limit.exe", import.meta.url));
  // The tool attaches one second after the game opens.
  const changes = options.then.split(",").filter(Boolean).flatMap(change => change.split("=")).map((value, i) => i % 2 ? value : String(Number(value) + warmup - 1));
  app = spawn(path, ["FrameTempoBench.exe", options.fps, ...changes], {
    stdio: process.env.ENGINE_LOG ? ["ignore", "ignore", "inherit"] : "ignore", env: { ...process.env, ...isAsync && { ASYNC: "1" } },
  });
}

// Without a limit the driver goes back to how it was.
function limitWithDriver(...limit) {
  const path = fileURLToPath(new URL("../../target/release/examples/driver.exe", import.meta.url));
  const run = spawnSync(path, ["FrameTempoBench.exe", ...limit], { encoding: "utf8" });
  if (run.status !== 0) throw new Error(`The driver refused the limit: ${run.error ?? run.stderr}`);
}

function profileText() {
  if (usesFrameTempo) options.profile = `SyncLimiter=${isAsync ? 0 : 1},PassiveWaitLimit=750,ActiveWaitLimit=500,PassiveWaitThreshold=100`;
  // The engine takes its games off RTSS, whose hook would come between the wait and Windows.
  else if (options.limiter !== "rtss") return "[Hooking]\r\nEnableHooking=0\r\n";
  const extra = options.profile.split(",").filter(Boolean).join("\r\n");
  return `[OSD]\r\nEnableOSD=0\r\n[Framerate]\r\nLimit=${fps}\r\nLimitDenominator=1\r\n${extra}\r\n[Hooking]\r\nEnableHooking=1\r\n`;
}

function analyze(csv) {
  const [header, ...lines] = csv.trim().split(/\r?\n/);
  const [, frequency, cpu, start] = header.match(/freq=(\d+) cpu_percent=([\d.]+) start=(\d+)/).map(Number);
  const [, measuredCpu, unmatched] = header.match(/measured_cpu=([\d.]+) unmatched=(\d+)/).map(Number);
  // Out of focus FrameTempo does not tune itself, and Windows treats the game differently.
  const unfocused = Number(header.match(/unfocused=(\d+)/)[1]);
  if (unfocused > 5) throw new Error(`The game was out of focus in ${unfocused} of ${Math.round(5 * (warmup + Number(options.seconds)))} checks.`);
  const us = ticks => ticks / frequency * 1e6;
  const frames = lines.map(line => { const [input, , , handoff] = line.split(",").map(Number); return { input, handoff }; })
    .filter(f => f.input >= start + warmup * frequency);
  if (frames.length < 100) throw new Error(`Only ${frames.length} frames measured.`);
  const intervals = frames.slice(1).map((f, i) => us(f.handoff - frames[i].handoff));
  const errors = intervals.map(value => Math.abs(value - 1e6 / fps));
  // The tool counts from when it found the game, so the moment is known to about a second.
  const changes = options.then.split(",").filter(Boolean).map(change => change.split("=").map(Number));
  const worstChange = changes.map(([second, to], i) => {
    const slowest = 1e6 / Math.min(to, i ? changes[i - 1][1] : fps);
    const around = frames.slice(1).map((f, j) => ({ at: us(f.handoff - start) / 1e6 - warmup, length: intervals[j] })).filter(f => Math.abs(f.at - second) < 1.5);
    return Math.max(...around.map(f => f.length)) / slowest;
  });
  // How far the image moves from the time the game simulated between two frames: this is the visible judder.
  const animation = frames.slice(1).map((f, i) => Math.abs(us((f.handoff - frames[i].handoff) - (f.input - frames[i].input))));
  const latency = frames.map(f => us(f.handoff - f.input));
  return {
    fps: round(1e6 / mean(intervals), 2),
    pace_error_us_p50: round(percentile(errors, 50), 1), pace_error_us_p99: round(percentile(errors, 99), 1),
    pace_stddev_us: round(Math.sqrt(mean(errors.map(e => e * e))), 1), pace_misses: errors.filter(e => e > 500).length,
    latency_us_mean: round(mean(latency)), latency_us_p99: round(percentile(latency, 99)),
    latency_us_p50: round(percentile(latency, 50)), late_percent: round(100 * intervals.filter(v => v > 1e6 / fps + 500).length / intervals.length, 2),
    animation_error_us_p50: round(percentile(animation, 50), 1), animation_error_us_p99: round(percentile(animation, 99), 1),
    game_cpu_percent: round(cpu), measured_cpu_percent: measuredCpu, unmatched, frames: frames.length,
    ...changes.length && { limit_change_worst: round(Math.max(...worstChange), 2) },
  };
}

// Joins each frame of the game with the moment PresentMon saw it reach the screen.
function analyzeScreen(gameCsv, screenCsv) {
  const [header, ...lines] = gameCsv.trim().split(/\r?\n/);
  const [, frequency, start] = header.match(/freq=(\d+).* start=(\d+)/).map(Number);
  const [names, ...rows] = screenCsv.trim().split(/\r?\n/).map(line => line.split(","));
  const [presentAt, untilDisplayed, dropped] = ["QPCTime", "msUntilDisplayed", "Dropped"].map(name => names.indexOf(name));
  const shown = rows.filter(row => row[dropped] === "0").map(row => ({ present: Number(row[presentAt]), screen: Number(row[presentAt]) + Number(row[untilDisplayed]) * frequency / 1000 }));
  const frames = [];
  let next = 0;
  for (const line of lines) {
    const [input, , , handoff] = line.split(",").map(Number);
    while (next < shown.length && shown[next].present < handoff - frequency / 5000) next++;
    if (next < shown.length && Math.abs(shown[next].present - handoff) < frequency / 5000 && input >= start + warmup * frequency) frames.push({ input, screen: shown[next].screen });
  }
  if (frames.length < 100) throw new Error(`Only ${frames.length} frames seen on the screen.`);
  const us = ticks => ticks / frequency * 1e6;
  const intervals = frames.slice(1).map((f, i) => us(f.screen - frames[i].screen)), typical = percentile(intervals, 50);
  const latency = frames.map(f => us(f.screen - f.input));
  return {
    screen_error_us_p50: round(percentile(intervals.map(v => Math.abs(v - typical)), 50), 1), screen_error_us_p99: round(percentile(intervals.map(v => Math.abs(v - typical)), 99), 1),
    screen_latency_us_mean: round(mean(latency)), screen_latency_us_p99: round(percentile(latency, 99)),
  };
}

function mean(values) { return values.reduce((a, b) => a + b, 0) / values.length; }
function percentile(values, p) { const s = [...values].sort((a, b) => a - b); return s[Math.min(s.length - 1, Math.floor(s.length * p / 100))]; }
function round(value, digits = 0) { return Number(value.toFixed(digits)); }
