import { useState } from "react";
import { Select } from "@/components/ui/select";
import { getCommanderName, isPrimeCommander } from "@/lib/commander";
import { groupByOpposingCommander } from "@/lib/report/opposing-commanders";
import type { ReportEntry } from "@/lib/types/report";
import { ReportEntryList } from "./report-entry-list";

export function ReportBattles({ entries }: { entries: ReportEntry[] }) {
  const [selected, setSelected] = useState("");
  const groups = groupByOpposingCommander(entries);
  const options = Array.from(groups, ([id, group]) => {
    const name = getCommanderName(id) ?? `Commander #${id}`;
    return {
      id,
      count: group.length,
      label: isPrimeCommander(id) ? `${name} (Prime)` : name,
    };
  }).sort((a, b) => b.count - a.count || a.label.localeCompare(b.label, "en"));
  const visible = groups.get(Number(selected)) ?? entries;

  return (
    <div className="space-y-5">
      {options.some((option) => option.count < entries.length) ? (
        <div className="space-y-2">
          <label htmlFor="opposing-commander" className="text-sm font-medium">
            Opposing commander
          </label>
          <Select
            id="opposing-commander"
            value={selected}
            onChange={(event) => setSelected(event.target.value)}
            className="max-w-sm"
          >
            <option value="">All battles ({entries.length})</option>
            {options.map(({ id, count, label }) => (
              <option key={id} value={id}>
                {label} ({count})
              </option>
            ))}
          </Select>
          <p role="status" className="text-sm text-zinc-400">
            Showing {visible.length} of {entries.length} battles. Matches either commander position.
            The summary covers the whole report.
          </p>
        </div>
      ) : null}
      <ReportEntryList key={selected} entries={visible} />
    </div>
  );
}
