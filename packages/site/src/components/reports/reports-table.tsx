"use client";

import { cn } from "cn";
import { useDeferredValue, useState } from "react";
import ReportsTableHead from "@/components/reports/reports-table-head";
import { Button } from "@/components/ui/button";
import { Pagination } from "@/components/ui/pagination";
import { Table, TableBody } from "@/components/ui/table";
import { useReportsPage } from "@/hooks/use-reports-page";
import type { AccountReports } from "@/lib/reports-query";
import type { ReportsListItem } from "@/lib/types/reports-list";
import ReportsEmptyStateRow from "./reports-empty-state-row";
import ReportsErrorRow from "./reports-error-row";
import ReportsFilterBar from "./reports-filter-bar";
import ReportsOverviewDrawer from "./reports-overview-drawer";
import ReportsSkeletonRows from "./reports-skeleton-rows";
import ReportsTableRow from "./reports-table-row";

const FIRST_PAINT_ROWS = 25;

type ReportsTableProps = {
  title: string;
  account?: AccountReports;
  skeletonCount?: number;
};

export default function ReportsTable({ title, account, skeletonCount = 10 }: ReportsTableProps) {
  const {
    data,
    loadedAt,
    loading,
    error,
    retry,
    nextAfter,
    previousBefore,
    filters,
    reportHref,
    applyFilters,
    changePage,
  } = useReportsPage(account);

  // Paint the first screen before mounting the remaining portraits and links.
  const largePage = data.length > FIRST_PAINT_ROWS ? loadedAt : null;
  const deferredPage = useDeferredValue(largePage);
  const rows = deferredPage === largePage ? data : data.slice(0, FIRST_PAINT_ROWS);
  const [overviewRow, setOverviewRow] = useState<ReportsListItem | null>(null);

  return (
    <>
      <ReportsFilterBar
        title={title}
        filters={filters}
        apply={applyFilters}
        personal={!!account}
        loading={loading}
      />
      <Table
        aria-busy={loading}
        inert={loading && data.length > 0}
        className={cn(
          "@container mt-4 transition-opacity aria-busy:opacity-50 [--gutter:--spacing(6)] lg:[--gutter:--spacing(10)]",
          // Keep both commander pairs and their trade visible together on phones.
          "@max-4xl:[&_table]:text-xs @max-4xl:[&_th]:min-w-0 @max-4xl:[&_tr>*]:px-1",
          "@max-4xl:[&_tr>:first-child]:whitespace-normal @max-4xl:[&_[role=img]]:size-7",
          "max-sm:[&_tr>:first-child]:pl-2 max-sm:[&_tr>:last-child]:pr-2 max-sm:[&_td]:before:max-w-[60vw]",
          "@max-sm:[&_tr>*]:px-0.5 @max-sm:[&_tr>:last-child]:whitespace-normal @max-sm:[&_[role=img]]:size-6"
        )}
      >
        <ReportsTableHead resultLabel="Duration" />
        <TableBody>
          {rows.map((report) => (
            <ReportsTableRow
              key={report.mailId}
              report={report}
              href={reportHref(report.mailId)}
              now={loadedAt}
              onOpenOverview={setOverviewRow}
            />
          ))}
          {loading && data.length === 0 ? <ReportsSkeletonRows count={skeletonCount} /> : null}
          {!loading && !error && data.length === 0 ? <ReportsEmptyStateRow colSpan={7} /> : null}
          {error ? <ReportsErrorRow colSpan={7} error={error} retry={retry} /> : null}
        </TableBody>
      </Table>
      <Pagination className="mt-4">
        <span className="grow basis-0">
          <Button
            plain
            type="button"
            onClick={() => changePage("previous")}
            disabled={!previousBefore || loading}
            aria-label="Previous page"
            autoComplete="off"
          >
            Previous
          </Button>
        </span>
        <span className="flex grow basis-0 justify-end">
          <Button
            plain
            type="button"
            onClick={() => changePage("next")}
            disabled={!nextAfter || loading}
            aria-label="Next page"
            autoComplete="off"
          >
            Next
          </Button>
        </span>
      </Pagination>
      <ReportsOverviewDrawer
        report={overviewRow}
        reportHref={overviewRow ? reportHref(overviewRow.mailId) : "#"}
        onClose={() => setOverviewRow(null)}
      />
    </>
  );
}
