"use client";

import { use } from "react";
import ReportsList from "@/components/reports/reports-list";
import { useReportsPage } from "@/hooks/use-reports-page";
import type { OlympianArenaDuelSummary } from "@/lib/types/duelbattle2";
import { GovernorContext } from "@/providers/governor-context";
import OlympianArenaRow from "./olympian-arena-row";

export function AccountOlympianArenaTable() {
  const governorId = use(GovernorContext)?.activeGovernor?.governorId;
  return governorId == null ? null : <OlympianArenaTable governorId={governorId} />;
}

export default function OlympianArenaTable({ governorId }: { governorId?: number }) {
  const page = useReportsPage<OlympianArenaDuelSummary>({ kind: "arena", governorId });
  const path = page.personal ? "/account/olympian-arena" : "/olympian-arena";

  return (
    <ReportsList title="Olympian Arena Reports" resultLabel="Win Count" page={page}>
      {page.data.map((duel) => (
        <OlympianArenaRow
          key={duel.duelId}
          duel={duel}
          now={page.loadedAt}
          href={`${path}/${duel.duelId}${page.search}`}
        />
      ))}
    </ReportsList>
  );
}
