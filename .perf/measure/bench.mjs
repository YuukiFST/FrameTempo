// Mede um limitador de FPS com dist/FrameTempoBench.exe e imprime um JSON. Requer terminal de administrador e RTSS aberto.
// node bench.mjs --limiter none|rtss|frametempo|framepacer [--profile Chave=valor,...] --fps 144 [--seconds 6] [--warmup 3] [--keep quadros.csv]
//               [--scenario uniform|drift|gpu|step] [--seed 42]
// frametempo: abre dist/FrameTempo.exe minimizado e deixa que ele se ajuste durante o aquecimento, que precisa de 45 s para ele escolher o corte de latência.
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
  scenario: { type: "string", default: "uniform" }, seed: { type: "string", default: "42" },
} });
const game = fileURLToPath(new URL("../../dist/FrameTempoBench.exe", import.meta.url));
const profilePath = "C:/Program Files (x86)/RivaTuner Statistics Server/Profiles/FrameTempoBench.exe.cfg";
const fps = Number(options.fps), warmup = Number(options.warmup);

const work = mkdtempSync(join(tmpdir(), "frametempo-bench-"));
const saved = join(work, "saved.cfg"), hadProfile = existsSync(profilePath);
if (hadProfile) copyFileSync(profilePath, saved);
let result, app;
try {
  writeFileSync(profilePath, profileText());
  if (options.limiter === "framepacer") await startFramepacer();
  if (options.limiter === "frametempo") await startFrameTempo();
  const log = join(work, "frames.csv");
  const run = spawnSync(game, ["--fullscreen", "--seconds", String(warmup + Number(options.seconds)), "--out", log,
    "--warmup", String(warmup), "--scenario", options.scenario, "--seed", options.seed], { encoding: "utf8" });
  if (run.status !== 0) throw new Error(`O jogo saiu com ${run.status} ${run.error ?? ""}`);
  if (options.keep) copyFileSync(log, options.keep);
  result = analyze(readFileSync(log, "utf8"));
} finally {
  app?.kill();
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

async function startFrameTempo() {
  const path = fileURLToPath(new URL("../../dist/FrameTempo.exe", import.meta.url));
  app = spawn("powershell", ["-NoProfile", "-Command", `(Start-Process '${path}' -WindowStyle Minimized -PassThru).Id`], { stdio: ["ignore", "pipe", "ignore"] });
  const pid = Number(await new Promise(resolve => app.stdout.once("data", data => resolve(String(data).trim()))));
  app = { kill: () => process.kill(pid) };
  await new Promise(resolve => setTimeout(resolve, 4000));
}

function profileText() {
  if (options.limiter === "frametempo") options.profile = "SyncLimiter=1,PassiveWaitLimit=750,ActiveWaitLimit=500,PassiveWaitThreshold=100";
  else if (options.limiter !== "rtss") return "[Hooking]\r\nEnableHooking=0\r\n";
  const extra = options.profile.split(",").filter(Boolean).join("\r\n");
  return `[OSD]\r\nEnableOSD=0\r\n[Framerate]\r\nLimit=${fps}\r\nLimitDenominator=1\r\n${extra}\r\n[Hooking]\r\nEnableHooking=1\r\n`;
}

function analyze(csv) {
  const [header, ...lines] = csv.trim().split(/\r?\n/);
  const [, frequency, cpu, start] = header.match(/freq=(\d+) cpu_percent=([\d.]+) start=(\d+)/).map(Number);
  const [, measuredCpu, unmatched] = header.match(/measured_cpu=([\d.]+) unmatched=(\d+)/).map(Number);
  // Fora de foco o FrameTempo não se ajusta, e o Windows trata o jogo de outro jeito.
  const unfocused = Number(header.match(/unfocused=(\d+)/)[1]);
  if (unfocused > 5) throw new Error(`O jogo ficou sem foco em ${unfocused} de ${Math.round(5 * (warmup + Number(options.seconds)))} verificações.`);
  const us = ticks => ticks / frequency * 1e6;
  const frames = lines.map(line => { const [input, , , handoff] = line.split(",").map(Number); return { input, handoff }; })
    .filter(f => f.input >= start + warmup * frequency);
  if (frames.length < 100) throw new Error(`Só ${frames.length} quadros medidos.`);
  const intervals = frames.slice(1).map((f, i) => us(f.handoff - frames[i].handoff));
  const errors = intervals.map(value => Math.abs(value - 1e6 / fps));
  // Quanto a imagem anda diferente do tempo que o jogo simulou entre dois quadros: é o tremor visível.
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
  };
}

function mean(values) { return values.reduce((a, b) => a + b, 0) / values.length; }
function percentile(values, p) { const s = [...values].sort((a, b) => a - b); return s[Math.min(s.length - 1, Math.floor(s.length * p / 100))]; }
function round(value, digits = 0) { return Number(value.toFixed(digits)); }
