"use client";

import ReportMapCell from "@/components/reports/report-map-cell";
import { ReportMatchupCells } from "@/components/reports/report-matchup-cells";
import ReportTimeCell from "@/components/reports/report-time-cell";
import { TableCell, TableRow } from "@/components/ui/table";
import type { OlympianArenaDuelSummary } from "@/lib/types/duelbattle2";

const numberFormatter = new Intl.NumberFormat("en-US", {
  maximumFractionDigits: 0,
});

function formatKillCount(value: number): string {
  if (!Number.isFinite(value)) {
    return "+0";
  }

  const normalized = Math.round(value);
  const sign = normalized >= 0 ? "+" : "";
  return `${sign}${numberFormatter.format(normalized)}`;
}

function formatTradePercent(value: number): string {
  if (!Number.isFinite(value)) {
    return "0%";
  }

  return `${Math.round(value)}%`;
}

export default function OlympianArenaRow({
  duel,
  href,
  now,
}: {
  duel: OlympianArenaDuelSummary;
  href: string;
  now: Date | null;
}) {
  return (
    <TableRow className="relative isolate hover:bg-white/2.5 focus-within:bg-white/2.5 [&>td:first-child]:static">
      <ReportMapCell
        mapcode={duel.kvkMapcode}
        banner={duel.kvkBanner}
        href={href}
        time={duel.mailTime}
      />
      <ReportMatchupCells
        sender={duel.entry.sender}
        opponent={duel.entry.opponent}
        battles={duel.battles}
        tradeLabel={formatTradePercent(duel.tradePercent)}
        showSkins={false}
      />
      <TableCell className="hidden w-1/8 text-right tabular-nums sm:table-cell">
        {formatKillCount(duel.killCount)}
      </TableCell>
      <TableCell className="hidden w-1/8 text-right tabular-nums sm:table-cell">
        {duel.winStreak.toLocaleString()}
      </TableCell>
      <ReportTimeCell time={duel.mailTime} now={now} />
    </TableRow>
  );
}
