import { Badge } from "@/components/ui/badge";
import { TableCell } from "@/components/ui/table";
import type { ReportsListParticipant } from "@/lib/types/reports-list";
import ParticipantCell from "./participant-cell";

type ReportMatchupCellsProps = {
  sender: ReportsListParticipant;
  opponent: ReportsListParticipant;
  battles: number;
  tradeLabel: string;
  showSkins: boolean;
};

export function ReportMatchupCells({
  sender,
  opponent,
  battles,
  tradeLabel,
  showSkins,
}: ReportMatchupCellsProps) {
  return (
    <>
      <TableCell className="text-right">
        <ParticipantCell participant={sender} showSkins={showSkins} />
      </TableCell>
      <TableCell className="w-1/10 text-center tabular-nums">{tradeLabel}</TableCell>
      <TableCell>
        <ParticipantCell participant={opponent} showSkins={showSkins} />
        {battles > 1 ? (
          <Badge
            className="ml-1 align-middle tabular-nums max-sm:px-1 max-sm:py-0 max-sm:text-[11px] max-sm:text-zinc-200"
            title="Battles"
          >
            +{(battles - 1).toLocaleString()}
          </Badge>
        ) : null}
      </TableCell>
    </>
  );
}
