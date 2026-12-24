import { parseAsString, useQueryStates } from "nuqs";
import { Select } from "@/components/ui/select";
import { clampScore, scoreFormatter } from "@/lib/combat-lab/format";
import { breakdownColumns } from "@/lib/combat-lab/ranking-columns";
import type { CombatLabRanking } from "@/lib/combat-lab/rankings-api";
import { getCommanderName } from "@/lib/commander";

const difference = new Intl.NumberFormat("en-US", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
  signDisplay: "exceptZero",
});

function commander(id: number) {
  return getCommanderName(id) ?? `Commander #${id}`;
}

function coverage({ confidence }: CombatLabRanking["drastc"]) {
  const percentage = Math.min(99.99, clampScore(confidence.score) * 10);
  return [
    `${scoreFormatter.format(percentage)}%`,
    confidence.uniqueGovernors.toLocaleString("en-US"),
    scoreFormatter.format(confidence.effectiveGovernors),
  ];
}

export function RankingComparison({ items }: { items: CombatLabRanking[] }) {
  const [selection, setSelection] = useQueryStates({ pairA: parseAsString, pairB: parseAsString });
  const options = items.map(({ primaryCommanderId, secondaryCommanderId, drastc }) => ({
    id: `${primaryCommanderId}-${secondaryCommanderId}`,
    label: `${commander(primaryCommanderId)} / ${commander(secondaryCommanderId)}`,
    drastc,
  }));
  const first = options.find((item) => item.id === selection.pairA);
  const second = options.find((item) => item.id === selection.pairB && item !== first);
  const a = first?.drastc;
  const b = second?.drastc;

  return (
    <details
      open={Boolean(a || b)}
      className="mb-5 rounded-lg border border-white/10 text-sm max-sm:-mx-4"
    >
      <summary className="cursor-pointer rounded-lg px-3 py-3 font-semibold hover:bg-white/5 focus-visible:outline-2 focus-visible:outline-blue-400">
        Compare two pairings
      </summary>
      <div className="space-y-4 px-3 pb-4">
        <div className="grid gap-3 sm:grid-cols-2">
          {(["pairA", "pairB"] as const).map((key) => {
            const isFirst = key === "pairA";
            const selected = isFirst ? first : second;
            const other = isFirst ? second : first;
            return (
              <label htmlFor={key} key={key} className="min-w-0 space-y-1.5">
                <span className="block text-zinc-300">{isFirst ? "Pairing A" : "Pairing B"}</span>
                <Select
                  id={key}
                  value={selected?.id ?? ""}
                  onChange={(event) => {
                    void setSelection({
                      pairA: first?.id ?? null,
                      pairB: second?.id ?? null,
                      [key]: event.target.value || null,
                    });
                  }}
                >
                  <option value="">Select a pairing</option>
                  {options.map(({ id, label }) => (
                    <option key={id} disabled={id === other?.id} value={id}>
                      {label}
                    </option>
                  ))}
                </Select>
              </label>
            );
          })}
        </div>
        {a && b && first && second ? (
          <>
            <table className="w-full text-right tabular-nums max-sm:text-xs [&_td]:pl-1.5">
              <caption className="pb-2 text-left text-zinc-300 sm:sr-only">
                <span className="block">A · {first.label}</span>
                <span className="block">B · {second.label}</span>
              </caption>
              <thead className="text-zinc-400">
                <tr>
                  <th scope="col" className="py-2 text-left font-medium">
                    Metric
                  </th>
                  <th scope="col" className="font-medium">
                    A
                  </th>
                  <th scope="col" className="font-medium">
                    B
                  </th>
                  <th scope="col" className="font-medium">
                    A − B
                  </th>
                </tr>
              </thead>
              <tbody>
                {[
                  { title: "DRASTC", left: a.overall, right: b.overall },
                  ...breakdownColumns.map(({ key, title }) => ({
                    title,
                    left: a.breakdown[key],
                    right: b.breakdown[key],
                  })),
                ].map(({ title, left, right }) => (
                  <tr key={title} className="border-t border-white/5">
                    <th scope="row" className="py-1.5 text-left font-medium">
                      {title}
                    </th>
                    <td>{scoreFormatter.format(left)}</td>
                    <td>{scoreFormatter.format(right)}</td>
                    <td className="text-blue-300">{difference.format(left - right)}</td>
                  </tr>
                ))}
                {["Confidence", "Unique governors", "Effective governors"].map((label, index) => (
                  <tr key={label} className="border-t border-white/10 text-zinc-300">
                    <th scope="row" className="py-1.5 text-left font-medium">
                      {label}
                    </th>
                    <td>{coverage(a)[index]}</td>
                    <td>{coverage(b)[index]}</td>
                    <td>—</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <p className="text-zinc-400">
              Confidence measures sample coverage. It does not predict wins. Effective governor
              counts fall when a few governors contribute most of the battles.
            </p>
          </>
        ) : null}
      </div>
    </details>
  );
}
