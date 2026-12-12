"use client";

import { usePathname } from "next/navigation";
import { useState } from "react";
import { useReportsPage } from "@/hooks/use-reports-page";
import { battleReportLinks } from "@/lib/account-reports-source";
import type { AccountReports } from "@/lib/reports-query";
import type { ReportsListItem } from "@/lib/types/reports-list";
import ReportsList from "./reports-list";
import ReportsOverviewDrawer from "./reports-overview-drawer";
import ReportsTableRow from "./reports-table-row";

type ReportsTableProps = {
  title: string;
  account?: AccountReports;
};

export default function ReportsTable({ title, account }: ReportsTableProps) {
  const page = useReportsPage<ReportsListItem>(account);
  const reportHref = battleReportLinks(usePathname(), page.search);
  const [overviewRow, setOverviewRow] = useState<ReportsListItem | null>(null);

  return (
    <>
      <ReportsList title={title} resultLabel="Duration" page={page}>
        {page.data.map((report) => (
          <ReportsTableRow
            key={report.mailId}
            report={report}
            href={reportHref(report.mailId)}
            now={page.loadedAt}
            onOpenOverview={setOverviewRow}
          />
        ))}
      </ReportsList>
      <ReportsOverviewDrawer
        report={overviewRow}
        reportHref={overviewRow ? reportHref(overviewRow.mailId) : "#"}
        onClose={() => setOverviewRow(null)}
      />
    </>
  );
}
