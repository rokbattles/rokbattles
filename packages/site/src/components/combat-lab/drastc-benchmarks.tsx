import { benchmarkValues } from "@/lib/combat-lab/benchmarks";
import type { CombatLabPreviewDrastc } from "@/lib/combat-lab/preview-types";

const metrics = [
  ["damage", "Damage", "Casualties inflicted per second"],
  ["rage", "Rage", "Theoretical skill cycle, shorter is better"],
  ["assist", "Assist", "Combined support value"],
  ["sustainability", "Sustainability", "Healing minus casualties taken per second"],
  ["trade", "Trade", "Kill point ratio"],
  ["consistency", "Consistency", "Mean of available win and positive trade rates"],
] as const;

export function DrastcBenchmarks({ score }: { score: CombatLabPreviewDrastc }) {
  return (
    <details className="border-t border-white/10 text-sm">
      <summary className="cursor-pointer px-4 py-4 font-semibold hover:bg-white/5 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-blue-400 sm:px-7">
        Score inputs and benchmarks
      </summary>
      <div className="space-y-3 px-4 pb-5 sm:px-7">
        <p className="text-zinc-300">
          {score.samples.toLocaleString("en-US")} battle samples. Benchmarks run from lower to
          higher score. P10 and P90 are reference percentiles. The score itself is not a percentile
          rank.
        </p>
        <dl className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
          {metrics.map(([key, label, description]) => {
            const values = benchmarkValues(key, score.breakdown[key]);
            return (
              <div key={key} className="rounded-lg bg-white/5 p-3">
                <dt className="font-medium">{label}</dt>
                <dd className="mt-1 text-xs/5 text-zinc-400">{description}</dd>
                <dd className="mt-2 tabular-nums">
                  {values ? (
                    <>
                      <span className="font-semibold text-blue-300">{values.value}</span>
                      <span className="mt-1 block text-xs text-zinc-300">
                        {values.source} · {values.bounds}
                      </span>
                    </>
                  ) : (
                    "Input unavailable"
                  )}
                </dd>
              </div>
            );
          })}
        </dl>
      </div>
    </details>
  );
}
