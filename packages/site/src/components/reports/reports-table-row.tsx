"use client";

import { Link } from "@/components/ui/link";
import { TableRow } from "@/components/ui/table";
import { formatUtcDateTime } from "@/lib/datetime";
import type { ReportsListItem } from "@/lib/types/reports-list";
import ReportMapCell from "./report-map-cell";
import ReportsTableCells from "./reports-table-cells";

type ReportsTableRowProps = {
  report: ReportsListItem;
  href: string;
  now: Date | null;
  onOpenOverview: (report: ReportsListItem) => void;
};

function isPreviewableViewport() {
  if (typeof window === "undefined") {
    return false;
  }

  return !(
    window.matchMedia("(max-width: 767px)").matches ||
    window.matchMedia("(hover: none) and (pointer: coarse)").matches
  );
}

export default function ReportsTableRow({
  report,
  href,
  now,
  onOpenOverview,
}: ReportsTableRowProps) {
  return (
    <TableRow
      className="relative isolate hover:bg-white/2.5 focus-within:bg-white/2.5 [&>td:first-child]:static"
      onClickCapture={(event) => {
        if (report.battles <= 1 || !isPreviewableViewport()) {
          return;
        }

        if (
          event.button !== 0 ||
          event.metaKey ||
          event.ctrlKey ||
          event.altKey ||
          event.shiftKey
        ) {
          return;
        }

        event.preventDefault();
        onOpenOverview(report);
      }}
    >
      <ReportMapCell mapcode={report.kvkMapcode} banner={report.kvkBanner}>
        {/* One link spans the row. Avoid prefetching detail pages on every filter change. */}
        <Link
          href={href}
          prefetch={false}
          aria-label={`View battle report on ${report.kvkMapcode || "unknown map"}, ${formatUtcDateTime(report.timeStart)}`}
          className="absolute inset-0 z-10 focus:outline-hidden focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-blue-500"
        />
      </ReportMapCell>
      <ReportsTableCells report={report} now={now} />
    </TableRow>
  );
}
