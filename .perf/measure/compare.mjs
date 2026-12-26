// Compares FrameTempo with framepacer and every RTSS mode in interleaved rounds, rotating the order, and prints the median of each. framepacer only takes part when FRAMEPACER_DIR is set,
// and a previous FrameTempo.exe when PREVIOUS points to it.
// Two rounds that agree are enough; only a load where they disagree gets a third. The full run is for a release (about 25 minutes);
// for a single change, one load at one limit is enough: --scenario uniform --fps 240.
// node compare.mjs [--rounds 2] [--fps 165,240] [--scenario uniform,drift,gpu,saturated] [--seconds 10] [--only "FrameTempo,RTSS front edge"]
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const { values: options } = parseArgs({ options: {
  rounds: { type: "string", default: "2" }, fps: { type: "string", default: "165,240" },
  only: { type: "string" }, scenario: { type: "string", default: "uniform,drift,gpu,saturated" }, seconds: { type: "string", default: "10" },
} });
// The RTSS modes keep the factory waits, as for someone who picks them in its own window.
const variants = {
  "FrameTempo": ["--limiter", "frametempo"],
  "FrameTempo Async": ["--limiter", "frametempo-async"],
  "FrameTempo on the driver": ["--limiter", "driver"],
  "FrameTempo on RTSS": ["--limiter", "frametempo-rtss"],
  // Another version of it, to see what changed. Those without an engine always go through RTSS.
  ...process.env.PREVIOUS && { "FrameTempo before": ["--limiter", "frametempo-rtss"] },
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
// How far two rounds may be apart and still agree: smaller than any difference worth reporting.
const AGREEMENT = { pace_error_us_p99: 100, latency_us_mean: 100, measured_cpu_percent: 3, screen_error_us_p99: 100, screen_latency_us_mean: 100 };
// On RTSS FrameTempo learns for 30 s, and the load changes over time: in drift everyone waits the same so they measure the same frames.
// The engine enters the game after a few seconds and learns for one, or for about 15 when some heavy frames come at even intervals.
const WARMUP = "40", ENGINE_WARMUP = "30", STATIONARY_WARMUP = "5";
const bench = fileURLToPath(new URL("bench.mjs", import.meta.url));

console.log(["scenario", "cap", "limiter", ...columns].join("\t"));
for (const scenario of options.scenario.split(",")) for (const fps of limits(scenario)) {
  const runs = Object.fromEntries(limiters.map(limiter => [limiter, []]));
  for (let round = 0; round < Number(options.rounds) || (round === 2 && !Object.values(runs).every(agree)); round++)
    for (let i = 0; i < limiters.length; i++) {
      const limiter = limiters[(i + round) % limiters.length];
      const run = measure(process.execPath, [bench, ...variants[limiter], "--fps", fps, "--scenario", scenario,
        "--seed", String(round + 1), "--warmup", warmup(limiter, scenario), "--seconds", options.seconds],
        { encoding: "utf8", env: { ...process.env, ...limiter === "FrameTempo before" && { FRAMETEMPO: process.env.PREVIOUS } } });
      if (run.status !== 0) throw new Error(run.stderr);
      runs[limiter].push(JSON.parse(run.stdout));
    }
  for (const limiter of limiters) console.log([scenario, fps, limiter, ...columns.map(column => summary(runs[limiter].map(run => run[column])))].join("\t"));
}

function warmup(limiter, scenario) {
  if (scenario === "drift" || ["FrameTempo on RTSS", "FrameTempo before"].includes(limiter)) return WARMUP;
  return ["FrameTempo", "FrameTempo Async"].includes(limiter) ? ENGINE_WARMUP : STATIONARY_WARMUP;
}

// The card at its limit never reaches any of them, so one is enough.
function limits(scenario) {
  const all = options.fps.split(",");
  return scenario === "saturated" ? all.slice(-1) : all;
}

function agree(runs) {
  return Object.entries(AGREEMENT).every(([column, tolerance]) => {
    const values = runs.map(run => run[column]).filter(value => value !== undefined);
    return values.length === 0 || Math.max(...values) - Math.min(...values) <= tolerance;
  });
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
  const middle = (sorted[Math.floor((sorted.length - 1) / 2)] + sorted[Math.floor(sorted.length / 2)]) / 2;
  return `${Number(middle.toFixed(2))} (${sorted[0]}-${sorted.at(-1)})`;
}
