import { useState } from "react";
import { Select } from "@/components/ui/select";
import { getLootName } from "@/lib/loot-catalog";
import type { KaruakCeremonyLootDocument } from "@/lib/loot-explorer/api";
import { karuakBosses } from "@/lib/loot-explorer/catalog";
import { decimalFormatter, formatNumber } from "@/lib/loot-explorer/format";
import { karuakQuantity } from "@/lib/loot-explorer/karuak-quantity";

export function KaruakItemComparison({ items }: { items: KaruakCeremonyLootDocument[] }) {
  const [selection, setSelection] = useState("");
  const bosses = karuakBosses.flatMap(({ kind, label }) => {
    const item = items.find((candidate) => candidate.kind === kind);
    return item ? [{ label, item }] : [];
  });
  if (bosses.filter(({ item }) => item.totals.results > 0).length < 2) return null;

  const rewards = new Map<string, string>();
  for (const { item } of bosses) {
    for (const { loot } of item.slots) {
      for (const { type, subType } of loot) {
        const key = `${type}:${subType}`;
        rewards.set(key, getLootName(type, subType) ?? `Item ${key}`);
      }
    }
  }
  const options = [...rewards].sort((a, b) => a[1].localeCompare(b[1], "en"));
  if (!options.length) return null;
  const selected = rewards.has(selection) ? selection : options[0][0];

  return (
    <details className="rounded-lg border border-white/10 text-sm">
      <summary className="cursor-pointer rounded-lg p-3 font-semibold hover:bg-white/5 focus-visible:outline-2 focus-visible:outline-blue-400">
        Compare an item across Karuak bosses
      </summary>
      <div className="space-y-3 px-3 pb-3">
        <Select
          aria-label="Karuak reward"
          className="max-w-sm"
          value={selected}
          onChange={(event) => setSelection(event.target.value)}
        >
          {options.map(([key, label]) => (
            <option key={key} value={key}>
              {label}
            </option>
          ))}
        </Select>
        <p className="text-zinc-400">
          Units per 100 complete results across all five slots. Empty and unmatched results are
          excluded. Small samples can vary widely. Zero means the item was not observed.
        </p>
        <table className="w-full text-right tabular-nums max-sm:text-xs [&_td]:pl-2">
          <caption className="sr-only">Observed units of {rewards.get(selected)} by boss</caption>
          <thead className="text-zinc-400">
            <tr>
              <th scope="col" className="py-2 text-left font-medium">
                Boss
              </th>
              <th scope="col" className="font-medium">
                Results
              </th>
              <th scope="col" className="font-medium">
                Units
              </th>
              <th scope="col" className="font-medium">
                Per 100
              </th>
            </tr>
          </thead>
          <tbody>
            {bosses.map(({ label, item }) => {
              const quantity = karuakQuantity(item, selected);
              return (
                <tr key={item.kind} className="border-t border-white/5">
                  <th scope="row" className="py-2 text-left font-medium">
                    {label}
                  </th>
                  <td className="text-zinc-400">{formatNumber(item.totals.results)}</td>
                  <td>{quantity ? formatNumber(quantity.units) : "—"}</td>
                  <td>
                    {quantity
                      ? quantity.units > 0 && quantity.perHundred < 0.01
                        ? "<0.01"
                        : decimalFormatter.format(quantity.perHundred)
                      : "—"}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </details>
  );
}
