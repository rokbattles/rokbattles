import { Subheading } from "@/components/ui/heading";
import type { BarbarianLootDocument } from "@/lib/loot-explorer/api";
import { barbarianYield } from "@/lib/loot-explorer/barbarian-yield";
import { decimalFormatter, formatNumber } from "@/lib/loot-explorer/format";

export function BarbarianYields({ items }: { items: BarbarianLootDocument[] }) {
  if (!items.length) return null;

  return (
    <section aria-labelledby="barbarian-yields" className="space-y-2">
      <Subheading id="barbarian-yields">Rewards per 100 AP</Subheading>
      <p className="text-sm/6 text-zinc-400">
        Compare selected levels at base AP cost. Honor uses the level reward. XP includes only
        recorded gains and may be understated when reports omit XP.
      </p>
      <table className="w-full text-right text-sm/6 tabular-nums max-sm:text-xs">
        <caption className="sr-only">Honor and recorded XP per 100 AP by level</caption>
        <thead className="text-zinc-400">
          <tr className="border-b border-white/10">
            <th scope="col" className="py-2 text-left font-medium">
              Level
            </th>
            <th scope="col" className="font-medium">
              Results
            </th>
            <th scope="col" className="font-medium">
              Base AP
            </th>
            <th scope="col" className="font-medium">
              Honor
            </th>
            <th scope="col" className="font-medium">
              XP
            </th>
          </tr>
        </thead>
        <tbody>
          {items.map(({ kind, level, data, totals }) => {
            const rates = barbarianYield(totals);
            return (
              <tr key={kind} className="border-b border-white/5">
                <th scope="row" className="py-2.5 text-left font-medium">
                  {level}
                </th>
                <td className="text-zinc-400">{formatNumber(totals.results)}</td>
                <td className="text-zinc-400">{formatNumber(data.apCost)}</td>
                <td>{rates ? decimalFormatter.format(rates.honorPer100) : "—"}</td>
                <td>{rates ? decimalFormatter.format(rates.xpPer100) : "—"}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </section>
  );
}
