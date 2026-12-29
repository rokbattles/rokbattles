"use client";

import type { ReactElement } from "react";
import { TableCell } from "@/components/ui/table";
import { formatDurationShort } from "@/lib/datetime";
import type { ReportsListItem } from "@/lib/types/reports-list";
import { ReportMatchupCells } from "./report-matchup-cells";
import ReportTimeCell from "./report-time-cell";

type ReportsTableCellsProps = {
  report: ReportsListItem;
  now: Date | null;
};

export default function ReportsTableCells({ report, now }: ReportsTableCellsProps): ReactElement {
  return (
    <>
      <ReportMatchupCells
        sender={report.sender}
        opponent={report.opponent}
        battles={report.battles}
        tradeLabel={`${Math.round(report.tradePercent)}%`}
        showSkins
      />
      <TableCell className="hidden w-1/8 text-right tabular-nums sm:table-cell">
        +{Math.max(0, Math.round(report.killCount)).toLocaleString()}
      </TableCell>
      <TableCell className="hidden w-1/8 text-right tabular-nums sm:table-cell">
        {formatDurationShort(report.timeStart, report.timeEnd)}
      </TableCell>
      <ReportTimeCell time={report.timeStart} now={now} />
    </>
  );
}
