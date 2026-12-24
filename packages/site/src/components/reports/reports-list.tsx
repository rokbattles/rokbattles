"use client";

import { cn } from "cn";
import type { ReactNode } from "react";
import ReportsTableHead from "@/components/reports/reports-table-head";
import { Button } from "@/components/ui/button";
import { Pagination } from "@/components/ui/pagination";
import { Table, TableBody } from "@/components/ui/table";
import type { useReportsPage } from "@/hooks/use-reports-page";
import ReportsEmptyStateRow from "./reports-empty-state-row";
import ReportsErrorRow from "./reports-error-row";
import ReportsFilterBar from "./reports-filter-bar";
import ReportsSkeletonRows from "./reports-skeleton-rows";

type ReportsListProps = {
  title: string;
  resultLabel: string;
  page: ReturnType<typeof useReportsPage>;
  summary?: ReactNode;
  children: ReactNode;
};

export default function ReportsList({
  title,
  resultLabel,
  page,
  summary,
  children,
}: ReportsListProps) {
  const {
    data,
    loading,
    error,
    retry,
    nextAfter,
    previousBefore,
    filters,
    arena,
    personal,
    applyFilters,
    changePage,
  } = page;

  return (
    <>
      <ReportsFilterBar
        title={title}
        filters={filters}
        apply={applyFilters}
        personal={personal}
        arena={arena}
        loading={loading}
      />
      {summary}
      <Table
        aria-busy={loading}
        inert={loading && data.length > 0}
        className={cn(
          "@container transition-opacity aria-busy:opacity-50 [--gutter:--spacing(6)] lg:[--gutter:--spacing(10)]",
          // Keep both commander pairs and their trade visible together on phones.
          "@max-4xl:[&_table]:text-xs @max-4xl:[&_th]:min-w-0 @max-4xl:[&_tr>*]:px-1",
          "@max-4xl:[&_tr>:first-child]:whitespace-normal @max-4xl:[&_[role=img]]:size-7",
          "max-sm:[&_tr>:first-child]:pl-2 max-sm:[&_tr>:last-child]:pr-2 max-sm:[&_td]:before:max-w-[60vw]",
          "@max-sm:[&_tr>*]:px-0.5 @max-sm:[&_tr>:last-child]:whitespace-normal @max-sm:[&_[role=img]]:size-6"
        )}
      >
        <ReportsTableHead resultLabel={resultLabel} />
        <TableBody>
          {children}
          {loading && data.length === 0 ? <ReportsSkeletonRows /> : null}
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
    </>
  );
}
