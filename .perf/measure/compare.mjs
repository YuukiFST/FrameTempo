// Compares FrameTempo with framepacer and every RTSS mode in interleaved rounds, rotating the order, and prints the median of each. framepacer only takes part when FRAMEPACER_DIR is set.
// node compare.mjs [--rounds 5] [--fps 60,144,280] [--scenario uniform,drift,gpu,saturated] [--seconds 10] [--only "FrameTempo,RTSS front edge"]
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const { values: options } = parseArgs({ options: {
  rounds: { type: "string", default: "5" }, fps: { type: "string", default: "60,144,280" },
  only: { type: "string" }, scenario: { type: "string", default: "uniform,drift,gpu" }, seconds: { type: "string", default: "10" },
} });
// The RTSS modes keep the factory waits, as for someone who picks them in its own window.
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
const columns = ["fps", "pace_error_us_p50", "pace_error_us_p99", "pace_stddev_us", "late_percent", "animation_error_us_p99", "latency_us_mean", "latency_us_p99", "measured_cpu_percent", "unmatched",
  ...process.env.PRESENTMON ? ["screen_error_us_p50", "screen_error_us_p99", "screen_latency_us_mean", "screen_latency_us_p99"] : []];
// FrameTempo learns for 30 s, and the load changes over time: in drift everyone waits the same so they measure the same frames.
const WARMUP = "45", STATIONARY_WARMUP = "5";
const bench = fileURLToPath(new URL("bench.mjs", import.meta.url));

console.log(["scenario", "cap", "limiter", ...columns].join("\t"));
for (const scenario of options.scenario.split(",")) for (const fps of options.fps.split(",")) {
  const runs = Object.fromEntries(limiters.map(limiter => [limiter, []]));
  for (let round = 0; round < Number(options.rounds); round++)
    for (let i = 0; i < limiters.length; i++) {
      const limiter = limiters[(i + round) % limiters.length];
      const run = measure(process.execPath, [bench, ...variants[limiter], "--fps", fps, "--scenario", scenario,
        "--seed", String(round + 1), "--warmup", limiter === "FrameTempo" || scenario === "drift" ? WARMUP : STATIONARY_WARMUP, "--seconds", options.seconds], { encoding: "utf8" });
      if (run.status !== 0) throw new Error(run.stderr);
      runs[limiter].push(JSON.parse(run.stdout));
    }
  for (const limiter of limiters) console.log([scenario, fps, limiter, ...columns.map(column => summary(runs[limiter].map(run => run[column])))].join("\t"));
}

// A round interrupted by another window is repeated, up to three times.
function measure(...command) {
  let run;
  for (let attempt = 0; attempt < 3; attempt++) {
    run = spawnSync(...command);
    if (run.status === 0 || !run.stderr.includes("out of focus")) break;
    console.error(run.stderr.match(/The game was out of focus.*/)?.[0]);
  }
  return run;
}

function summary(values) {
  const sorted = [...values].sort((a, b) => a - b);
  return `${sorted[Math.floor(sorted.length / 2)]} (${sorted[0]}-${sorted.at(-1)})`;
}
