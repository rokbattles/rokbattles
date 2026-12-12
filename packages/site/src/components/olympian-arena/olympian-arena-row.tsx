"use client";

import ParticipantCell from "@/components/reports/participant-cell";
import ReportMapCell from "@/components/reports/report-map-cell";
import ReportTimeCell from "@/components/reports/report-time-cell";
import { Badge } from "@/components/ui/badge";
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
      <TableCell className="text-right">
        <ParticipantCell
          primaryAwakened={duel.entry.sender.primaryCommanderAwakened}
          primaryId={duel.entry.sender.primaryCommanderId}
          secondaryAwakened={duel.entry.sender.secondaryCommanderAwakened}
          secondaryId={duel.entry.sender.secondaryCommanderId}
        />
      </TableCell>
      <TableCell className="w-1/10 text-center tabular-nums">
        {formatTradePercent(duel.tradePercent)}
      </TableCell>
      <TableCell>
        <ParticipantCell
          primaryAwakened={duel.entry.opponent.primaryCommanderAwakened}
          primaryId={duel.entry.opponent.primaryCommanderId}
          secondaryAwakened={duel.entry.opponent.secondaryCommanderAwakened}
          secondaryId={duel.entry.opponent.secondaryCommanderId}
        />
        {duel.battles > 1 ? (
          <Badge
            className="ml-1 align-middle tabular-nums max-sm:px-1 max-sm:py-0 max-sm:text-[11px] max-sm:text-zinc-200"
            title="Battles"
          >
            +{(duel.battles - 1).toLocaleString()}
          </Badge>
        ) : null}
      </TableCell>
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
