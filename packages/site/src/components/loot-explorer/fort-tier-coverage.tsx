import type { BarbarianFortLootDocument } from "@/lib/loot-explorer/api";
import { formatNumber, formatPercent, formatRange } from "@/lib/loot-explorer/format";

export function FortTierCoverage({ item }: { item: BarbarianFortLootDocument }) {
  const total = item.totals.results;
  if (!total) return <p className="text-sm text-zinc-400">No results for this level yet.</p>;

  const missing = total - item.rewardTiers.reduce((sum, tier) => sum + tier.results, 0);

  return (
    <div className="space-y-2 text-sm/6">
      <p className="text-zinc-400">
        Share of all {formatNumber(total)} results at this level. Damage ranges reflect observed
        reports and may overlap. Select a tier to see its drops.
      </p>
      <ul aria-label="Reward tier distribution" className="divide-y divide-white/5">
        {item.rewardTiers.map(({ tier, results, receiveRate, damagePercentage }) => (
          <li key={tier}>
            <a
              href={`#reward-tier-${tier}`}
              className="grid grid-cols-[auto_1fr_auto] items-center gap-x-4 gap-y-1 rounded-md px-2 py-2 tabular-nums hover:bg-white/5 focus-visible:outline-2 focus-visible:outline-blue-400 sm:grid-cols-[6rem_1fr_10rem_12rem]"
            >
              <span className="font-medium text-blue-300 underline underline-offset-4">
                Tier {tier}
              </span>
              <span aria-hidden="true" className="h-1.5 overflow-hidden rounded-full bg-white/10">
                <span
                  className="block h-full rounded-full bg-blue-400"
                  style={{ width: `${receiveRate * 100}%` }}
                />
              </span>
              <span className="text-right">
                {formatNumber(results)} · {formatPercent(receiveRate)}
              </span>
              <span className="text-zinc-400 max-sm:col-span-full sm:text-right">
                {damagePercentage.min == null || damagePercentage.max == null
                  ? "Damage unavailable"
                  : `${formatRange(damagePercentage, "%")} damage`}
              </span>
            </a>
          </li>
        ))}
      </ul>
      {missing > 0 ? (
        <p className="text-zinc-400">
          No tier recorded for {formatNumber(missing)} of {formatNumber(total)} results (
          {formatPercent(missing / total)}).
        </p>
      ) : null}
    </div>
  );
}
