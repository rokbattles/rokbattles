"use client";

import { CommanderIcon } from "@/components/commander-icon";
import { getCommanderName } from "@/lib/commander";
import type { ReportsListParticipant } from "@/lib/types/reports-list";

function isValidCommanderId(id: number | null | undefined): id is number {
  return typeof id === "number" && Number.isFinite(id) && id > 0;
}

export default function ParticipantCell({
  participant,
  showSkins,
}: {
  participant: ReportsListParticipant;
  showSkins: boolean;
}) {
  const { primaryCommanderId: primaryId, secondaryCommanderId: secondaryId } = participant;
  const unknownLabel = "Unknown commander";

  const primaryName = isValidCommanderId(primaryId)
    ? (getCommanderName(primaryId) ?? String(primaryId))
    : unknownLabel;

  const hasSecondary = isValidCommanderId(secondaryId);
  const secondaryName = hasSecondary
    ? (getCommanderName(secondaryId) ?? String(secondaryId))
    : null;

  return (
    <span className="inline-flex items-center align-middle">
      <span title={primaryName}>
        <CommanderIcon
          alt={`${primaryName} icon`}
          awakened={participant.primaryCommanderAwakened}
          className="size-8"
          skinId={showSkins ? participant.primaryCommanderSkins?.["22"] : undefined}
          id={primaryId}
        />
      </span>
      {hasSecondary ? (
        <span title={secondaryName ?? undefined}>
          <CommanderIcon
            alt={`${secondaryName} icon`}
            awakened={participant.secondaryCommanderAwakened}
            className="size-8"
            skinId={showSkins ? participant.secondaryCommanderSkins?.["22"] : undefined}
            id={secondaryId}
          />
        </span>
      ) : null}
    </span>
  );
}
