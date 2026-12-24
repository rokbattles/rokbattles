import { Subheading } from "@/components/ui/heading";
import type { StrangeIncidentsLootDocument } from "@/lib/loot-explorer/api";
import { formatNumber, formatPercent } from "@/lib/loot-explorer/format";

export function IncidentSlotCoverage({ item }: { item: StrangeIncidentsLootDocument }) {
  const { results, matchedResults, unmatchedResults, emptyResults } = item.totals;

  return (
    <section aria-labelledby="incident-coverage" className="space-y-3 text-sm">
      <Subheading id="incident-coverage">Reward slot coverage</Subheading>
      <p className="text-zinc-300">
        {formatNumber(matchedResults)} of {formatNumber(results)} results matched the inferred slot
        order. Drop rates exclude {formatNumber(unmatchedResults)} unmatched results. The result
        count already excludes {formatNumber(emptyResults)} empty reward lists.
      </p>
      {matchedResults > 0 ? (
        <>
          <p className="text-zinc-400">How often each slot contained an item in matched results</p>
          <ul className="divide-y divide-white/5">
            {item.slots.map((slot) => {
              const filled = slot.results - slot.noItemResults;
              const share = slot.results > 0 ? filled / slot.results : null;
              return (
                <li
                  key={slot.slot}
                  className="grid grid-cols-[3rem_1fr_4rem] items-center gap-x-3 gap-y-1 py-2 tabular-nums md:grid-cols-[3rem_1fr_5rem_17rem]"
                >
                  <span className="font-medium">Slot {slot.slot}</span>
                  <div
                    aria-hidden="true"
                    className="h-1.5 overflow-hidden rounded-full bg-white/10"
                  >
                    <div
                      className="h-full rounded-full bg-blue-400"
                      style={{ width: `${100 * (share ?? 0)}%` }}
                    />
                  </div>
                  <span className="text-right">{share == null ? "—" : formatPercent(share)}</span>
                  <p className="text-xs text-zinc-400 max-md:col-span-full md:text-right">
                    {formatNumber(filled)} filled · {formatNumber(slot.noItemResults)} empty
                  </p>
                </li>
              );
            })}
          </ul>
        </>
      ) : (
        <p className="text-zinc-400">No matched results yet. Slot rates are unavailable.</p>
      )}
    </section>
  );
}
