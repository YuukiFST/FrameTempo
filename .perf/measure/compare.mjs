// Compara o FrameTempo com o framepacer e com cada modo do RTSS em rodadas intercaladas, com a ordem girando, e imprime a mediana de cada um. Requer FRAMEPACER_DIR.
// node compare.mjs [--rounds 5] [--fps 60,144,280] [--scenario uniform,drift,gpu] [--seconds 10]
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const { values: options } = parseArgs({ options: {
  rounds: { type: "string", default: "5" }, fps: { type: "string", default: "60,144,280" },
  scenario: { type: "string", default: "uniform,drift,gpu" }, seconds: { type: "string", default: "10" },
} });
// Os modos do RTSS ficam com as esperas de fábrica, como quem os escolhe na janela dele.
const variants = {
  "FrameTempo": ["--limiter", "frametempo"],
  "framepacer": ["--limiter", "framepacer"],
  "RTSS async": ["--limiter", "rtss", "--profile", "SyncLimiter=0"],
  "RTSS front edge": ["--limiter", "rtss", "--profile", "SyncLimiter=1"],
  "RTSS back edge": ["--limiter", "rtss", "--profile", "SyncLimiter=2"],
  "RTSS Reflex": ["--limiter", "rtss", "--profile", "SyncLimiter=3"],
  "RTSS Reflex, sleep after Present": ["--limiter", "rtss", "--profile", "SyncLimiter=3,ReflexSleep=2"],
};
const limiters = Object.keys(variants);
const columns = ["fps", "pace_error_us_p50", "pace_error_us_p99", "late_percent", "animation_error_us_p99", "latency_us_mean", "latency_us_p99", "measured_cpu_percent", "unmatched"];
const bench = fileURLToPath(new URL("bench.mjs", import.meta.url));

console.log(["scenario", "cap", "limiter", ...columns].join("\t"));
for (const scenario of options.scenario.split(",")) for (const fps of options.fps.split(",")) {
  const runs = Object.fromEntries(limiters.map(limiter => [limiter, []]));
  for (let round = 0; round < Number(options.rounds); round++)
    for (let i = 0; i < limiters.length; i++) {
      const limiter = limiters[(i + round) % limiters.length];
      const run = spawnSync(process.execPath, [bench, ...variants[limiter], "--fps", fps, "--scenario", scenario,
        "--seed", String(round + 1), "--warmup", "9", "--seconds", options.seconds], { encoding: "utf8" });
      if (run.status !== 0) throw new Error(run.stderr);
      runs[limiter].push(JSON.parse(run.stdout));
    }
  for (const limiter of limiters) console.log([scenario, fps, limiter, ...columns.map(column => summary(runs[limiter].map(run => run[column])))].join("\t"));
}

function summary(values) {
  const sorted = [...values].sort((a, b) => a - b);
  return `${sorted[Math.floor(sorted.length / 2)]} (${sorted[0]}-${sorted.at(-1)})`;
}
