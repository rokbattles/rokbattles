import { Subheading } from "@/components/ui/heading";
import { compact, elapsedTime, observations, percent, pointTime } from "@/lib/report/rgi";
import type { BattleRgi } from "@/lib/types/battle";

function SummaryMetric({
  label,
  value,
  time,
  detail,
}: {
  label: string;
  value: number;
  time: string;
  detail: string;
}) {
  return (
    <div className="grid grid-cols-[1fr_auto] items-center gap-x-2 gap-y-1 px-4 py-3 sm:block sm:space-y-1.5 sm:py-4">
      <dt className="text-sm font-medium text-zinc-200">{label}</dt>
      <dd className="row-span-2 text-right tabular-nums sm:text-left">
        <span className="text-xl font-semibold tracking-tight text-white sm:text-2xl">
          {percent.format(value)}
        </span>
        <span className="block text-xs text-zinc-400 sm:ml-2 sm:inline-block">{time}</span>
      </dd>
      <dd className="text-xs/5 text-zinc-400">{detail}</dd>
    </div>
  );
}

export function ReportRgiSummary({ replay }: { replay: BattleRgi }) {
  if (!replay.analysis) return null;
  const { lowestStrength, lowestCoverage, peakRisk } = replay.analysis;
  const threshold = Math.floor(replay.openingTroops / 4);

  return (
    <div className="rounded-md border border-white/10">
      <dl className="grid divide-y divide-white/10 bg-white/5 sm:auto-cols-fr sm:grid-flow-col sm:divide-x sm:divide-y-0">
        <SummaryMetric
          label="Lowest recorded strength"
          value={lowestStrength.troops / replay.openingTroops}
          time={`at ${elapsedTime(lowestStrength.elapsed)}`}
          detail={`${compact.format(lowestStrength.troops)} of ${compact.format(replay.openingTroops)} opening troops`}
        />
        {lowestCoverage && (
          <SummaryMetric
            label="Lowest reinforcement coverage"
            value={lowestCoverage.ratio}
            time={pointTime(lowestCoverage)}
            detail="Arrivals as a share of estimated need"
          />
        )}
        {peakRisk && (
          <SummaryMetric
            label="Peak critical risk"
            value={peakRisk.probability}
            time={`at ${elapsedTime(peakRisk.elapsed)}`}
            detail={`Chance of reaching ${compact.format(threshold)} troops or fewer within 60 seconds`}
          />
        )}
      </dl>
      <div className="space-y-2 border-t border-white/10 p-4">
        <Subheading level={3}>Key observations</Subheading>
        <ul className="space-y-2 text-sm/5 text-zinc-300">
          {observations(replay).map((item) => (
            <li key={item.text} className="grid gap-x-3 gap-y-0.5 sm:grid-cols-[7.5rem_1fr]">
              <span className="text-xs/5 font-medium text-sky-300 tabular-nums">
                {pointTime(item)}
              </span>
              <span>{item.text}</span>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}
