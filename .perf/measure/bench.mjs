// Mede um limitador de FPS com dist/FrameTempoBench.exe e imprime um JSON. Requer terminal de administrador e RTSS aberto.
// node bench.mjs --limiter none|rtss|framepacer [--profile Chave=valor,...] --fps 144 [--seconds 6] [--warmup 3] [--keep quadros.csv]
// framepacer: FRAMEPACER_DIR aponta para uma cópia descartável da pasta dele, cujo settings.ini é reescrito.
import { spawn, spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const { values: options } = parseArgs({ options: {
  limiter: { type: "string", default: "rtss" }, profile: { type: "string", default: "" }, fps: { type: "string", default: "144" },
  seconds: { type: "string", default: "6" }, warmup: { type: "string", default: "3" }, keep: { type: "string" },
} });
const game = fileURLToPath(new URL("../../dist/FrameTempoBench.exe", import.meta.url));
const profilePath = "C:/Program Files (x86)/RivaTuner Statistics Server/Profiles/FrameTempoBench.exe.cfg";
const fps = Number(options.fps), warmup = Number(options.warmup);

const work = mkdtempSync(join(tmpdir(), "frametempo-bench-"));
const saved = join(work, "saved.cfg"), hadProfile = existsSync(profilePath);
if (hadProfile) copyFileSync(profilePath, saved);
let result;
try {
  writeFileSync(profilePath, profileText());
  if (options.limiter === "framepacer") await startFramepacer();
  const log = join(work, "frames.csv");
  const run = spawnSync(game, ["--fullscreen", "--seconds", String(warmup + Number(options.seconds)), "--out", log], { encoding: "utf8" });
  if (run.status !== 0) throw new Error(`O jogo saiu com ${run.status} ${run.error ?? ""}`);
  if (options.keep) copyFileSync(log, options.keep);
  result = analyze(readFileSync(log, "utf8"));
} finally {
  if (options.limiter === "framepacer") spawnSync("taskkill", ["/IM", "framepacer.exe", "/F"]);
  if (hadProfile) copyFileSync(saved, profilePath); else rmSync(profilePath, { force: true });
  rmSync(work, { recursive: true, force: true });
}
console.log(JSON.stringify(result));

async function startFramepacer() {
  const directory = process.env.FRAMEPACER_DIR;
  if (!directory) throw new Error("Defina FRAMEPACER_DIR.");
  writeFileSync(join(directory, "settings.ini"), `[framepacer]\r\nversion=1\r\nfps=${fps}\r\nenabled=1\r\n`);
  spawn(join(directory, "framepacer.exe"), { cwd: directory, detached: true, stdio: "ignore" }).unref();
  await new Promise(resolve => setTimeout(resolve, 4000));
}

function profileText() {
  if (options.limiter !== "rtss") return "[Hooking]\r\nEnableHooking=0\r\n";
  const extra = options.profile.split(",").filter(Boolean).join("\r\n");
  return `[OSD]\r\nEnableOSD=0\r\n[Framerate]\r\nLimit=${fps}\r\nLimitDenominator=1\r\n${extra}\r\n[Hooking]\r\nEnableHooking=1\r\n`;
}

function analyze(csv) {
  const [header, ...lines] = csv.trim().split(/\r?\n/);
  const [, frequency, cpu, start] = header.match(/freq=(\d+) cpu_percent=([\d.]+) start=(\d+)/).map(Number);
  const us = ticks => ticks / frequency * 1e6;
  const frames = lines.map(line => { const [input, , , handoff] = line.split(",").map(Number); return { input, handoff }; })
    .filter(f => f.input >= start + warmup * frequency);
  if (frames.length < 100) throw new Error(`Só ${frames.length} quadros medidos.`);
  const intervals = frames.slice(1).map((f, i) => us(f.handoff - frames[i].handoff));
  const errors = intervals.map(value => Math.abs(value - 1e6 / fps));
  const latency = frames.map(f => us(f.handoff - f.input));
  return {
    fps: round(1e6 / mean(intervals), 2),
    pace_error_us_p50: round(percentile(errors, 50), 1), pace_error_us_p99: round(percentile(errors, 99), 1),
    pace_stddev_us: round(Math.sqrt(mean(errors.map(e => e * e))), 1), pace_misses: errors.filter(e => e > 500).length,
    latency_us_mean: round(mean(latency)), latency_us_p99: round(percentile(latency, 99)),
    game_cpu_percent: round(cpu), frames: frames.length,
  };
}

function mean(values) { return values.reduce((a, b) => a + b, 0) / values.length; }
function percentile(values, p) { const s = [...values].sort((a, b) => a - b); return s[Math.min(s.length - 1, Math.floor(s.length * p / 100))]; }
function round(value, digits = 0) { return Number(value.toFixed(digits)); }
