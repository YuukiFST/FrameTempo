// Compara o FrameTempo com o framepacer e com cada modo do RTSS em rodadas intercaladas, com a ordem girando, e imprime a mediana de cada um. O framepacer só entra com FRAMEPACER_DIR definida.
// node compare.mjs [--rounds 5] [--fps 60,144,280] [--scenario uniform,drift,gpu] [--seconds 10] [--only "FrameTempo,RTSS front edge"]
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const { values: options } = parseArgs({ options: {
  rounds: { type: "string", default: "5" }, fps: { type: "string", default: "60,144,280" },
  only: { type: "string" }, scenario: { type: "string", default: "uniform,drift,gpu" }, seconds: { type: "string", default: "10" },
} });
// Os modos do RTSS ficam com as esperas de fábrica, como quem os escolhe na janela dele.
const variants = {
  "FrameTempo": ["--limiter", "frametempo"],
  ...process.env.FRAMEPACER_DIR && { "framepacer": ["--limiter", "framepacer"] },
  "RTSS async": ["--limiter", "rtss", "--profile", "SyncLimiter=0"],
  "RTSS front edge": ["--limiter", "rtss", "--profile", "SyncLimiter=1"],
  "RTSS back edge": ["--limiter", "rtss", "--profile", "SyncLimiter=2"],
  "RTSS Reflex": ["--limiter", "rtss", "--profile", "SyncLimiter=3"],
  "RTSS Reflex, sleep after Present": ["--limiter", "rtss", "--profile", "SyncLimiter=3,ReflexSleep=2"],
};
const limiters = options.only?.split(",") ?? Object.keys(variants);
const columns = ["fps", "pace_error_us_p50", "pace_error_us_p99", "pace_stddev_us", "late_percent", "animation_error_us_p99", "latency_us_mean", "latency_us_p99", "measured_cpu_percent", "unmatched"];
// O FrameTempo aprende por 30 s, e a carga muda com o tempo: todos esperam o mesmo para medirem os mesmos quadros.
const WARMUP = "45";
const bench = fileURLToPath(new URL("bench.mjs", import.meta.url));

console.log(["scenario", "cap", "limiter", ...columns].join("\t"));
for (const scenario of options.scenario.split(",")) for (const fps of options.fps.split(",")) {
  const runs = Object.fromEntries(limiters.map(limiter => [limiter, []]));
  for (let round = 0; round < Number(options.rounds); round++)
    for (let i = 0; i < limiters.length; i++) {
      const limiter = limiters[(i + round) % limiters.length];
      const run = measure(process.execPath, [bench, ...variants[limiter], "--fps", fps, "--scenario", scenario,
        "--seed", String(round + 1), "--warmup", WARMUP, "--seconds", options.seconds], { encoding: "utf8" });
      if (run.status !== 0) throw new Error(run.stderr);
      runs[limiter].push(JSON.parse(run.stdout));
    }
  for (const limiter of limiters) console.log([scenario, fps, limiter, ...columns.map(column => summary(runs[limiter].map(run => run[column])))].join("\t"));
}

// Uma rodada interrompida por outra janela se repete, até três vezes.
function measure(...command) {
  let run;
  for (let attempt = 0; attempt < 3; attempt++) {
    run = spawnSync(...command);
    if (run.status === 0 || !run.stderr.includes("sem foco")) break;
    console.error(run.stderr.match(/O jogo ficou.*/)?.[0]);
  }
  return run;
}

function summary(values) {
  const sorted = [...values].sort((a, b) => a - b);
  return `${sorted[Math.floor(sorted.length / 2)]} (${sorted[0]}-${sorted.at(-1)})`;
}
