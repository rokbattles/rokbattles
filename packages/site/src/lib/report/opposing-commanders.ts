import type { RawReportPayload } from "../types/raw-report";
import type { ReportEntry } from "../types/report";

// Preserve report order. One battle counts once for each distinct commander on the opposing side.
export function groupByOpposingCommander(entries: ReportEntry[]) {
  const groups = new Map<number, ReportEntry[]>();
  for (const entry of entries) {
    const { enemy } = entry.report as RawReportPayload;
    const primary = enemy?.primary_commander?.id;
    const secondary = enemy?.secondary_commander?.id;
    for (const id of new Set([primary, secondary])) {
      if (id == null || !Number.isSafeInteger(id) || id <= 0) continue;
      const group = groups.get(id);
      if (group) group.push(entry);
      else groups.set(id, [entry]);
    }
  }
  return groups;
}
