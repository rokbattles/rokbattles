import { reportTradeSplit } from "@/lib/report-trade-split";
import type { ReportsListItem } from "@/lib/types/reports-list";

const outcomes = [
  ["ahead", "Sender ahead"],
  ["even", "Equal points"],
  ["behind", "Opponent ahead"],
  ["noPoints", "Neither scored"],
] as const;

export function ReportTradeSplit({ reports }: { reports: ReportsListItem[] }) {
  const { single, multiple } = reportTradeSplit(reports);

  return (
    <details className="mb-4 rounded-lg border border-white/10 text-sm">
      <summary className="cursor-pointer rounded-lg px-3 py-2.5 font-medium hover:bg-white/5 focus-visible:outline-2 focus-visible:outline-blue-400">
        Kill point trades on this page · {reports.length}{" "}
        {reports.length === 1 ? "report" : "reports"}
      </summary>
      <div className="px-3 pb-3">
        <p className="mb-2 text-zinc-400">
          Each report counts once. This compares kill points directly, before rounding Trade %.
          Multi-battle totals include all opposing marches. Filters can match either side.
        </p>
        <table className="w-full max-w-2xl text-right tabular-nums max-sm:text-xs">
          <caption className="sr-only">Reports by kill point outcome and battle count</caption>
          <thead className="text-zinc-400">
            <tr>
              <th scope="col" className="py-2 text-left font-medium">
                Outcome
              </th>
              <th scope="col" className="font-medium">
                1 battle
              </th>
              <th scope="col" className="font-medium">
                2+ battles
              </th>
              <th scope="col" className="font-medium">
                Total
              </th>
            </tr>
          </thead>
          <tbody className="divide-y divide-white/5">
            {outcomes.map(([key, label]) => (
              <tr key={key}>
                <th scope="row" className="py-1.5 text-left font-normal">
                  {label}
                </th>
                <td>{single[key]}</td>
                <td>{multiple[key]}</td>
                <td className="font-semibold">{single[key] + multiple[key]}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </details>
  );
}
