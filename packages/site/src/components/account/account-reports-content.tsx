"use client";

import { use } from "react";
import ReportsTable from "@/components/reports/reports-table";
import type { ReportsBattleKind } from "@/lib/reports-query";
import { GovernorContext } from "@/providers/governor-context";

type AccountReportsContentProps = {
  title: string;
  kind: ReportsBattleKind;
};

export function AccountReportsContent({ title, kind }: AccountReportsContentProps) {
  const governorContext = use(GovernorContext);

  if (!governorContext) {
    throw new Error("Reports page must be used within a GovernorProvider");
  }

  const { activeGovernor } = governorContext;

  if (!activeGovernor) {
    return null;
  }

  return <ReportsTable title={title} account={{ governorId: activeGovernor.governorId, kind }} />;
}
