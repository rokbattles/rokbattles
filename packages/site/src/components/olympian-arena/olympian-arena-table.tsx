"use client";

import { use } from "react";
import ReportsTableHead from "@/components/reports/reports-table-head";
import { Button } from "@/components/ui/button";
import { Pagination } from "@/components/ui/pagination";
import { Table, TableBody } from "@/components/ui/table";
import { useOlympianArenaDuels } from "@/hooks/use-olympian-arena-duels";
import { GovernorContext } from "@/providers/governor-context";
import ReportsEmptyStateRow from "../reports/reports-empty-state-row";
import ReportsErrorRow from "../reports/reports-error-row";
import ReportsSkeletonRows from "../reports/reports-skeleton-rows";
import OlympianArenaRow from "./olympian-arena-row";

type OlympianArenaTableProps = {
  governorId?: number;
  skeletonCount?: number;
};

export function AccountOlympianArenaTable() {
  const governorId = use(GovernorContext)?.activeGovernor?.governorId;
  return governorId == null ? null : <OlympianArenaTable governorId={governorId} />;
}

export default function OlympianArenaTable({
  governorId,
  skeletonCount = 10,
}: OlympianArenaTableProps) {
  const {
    data,
    pageQuery,
    loadedAt,
    loading,
    error,
    nextAfter,
    previousBefore,
    loadNextPage,
    loadPreviousPage,
  } = useOlympianArenaDuels(governorId);

  const handleNextPage = async () => {
    await loadNextPage();
    window.scrollTo({ top: 0, behavior: "smooth" });
  };

  const handlePreviousPage = async () => {
    await loadPreviousPage();
    window.scrollTo({ top: 0, behavior: "smooth" });
  };

  return (
    <>
      <Table className="mt-4 [--gutter:--spacing(6)] lg:[--gutter:--spacing(10)]">
        <ReportsTableHead resultLabel="Win Count" />
        <TableBody>
          {data.map((duel) => (
            <OlympianArenaRow
              key={duel.duelId}
              duel={duel}
              now={loadedAt}
              href={
                governorId != null
                  ? `/account/olympian-arena/${duel.duelId}${pageQuery}`
                  : `/olympian-arena/${duel.duelId}`
              }
            />
          ))}
          {loading && data.length === 0 ? <ReportsSkeletonRows count={skeletonCount} /> : null}
          {!loading && !error && data.length === 0 ? <ReportsEmptyStateRow colSpan={7} /> : null}
          {error ? <ReportsErrorRow colSpan={7} error={error} /> : null}
        </TableBody>
      </Table>
      <Pagination className="mt-4">
        <span className="grow basis-0">
          <Button
            plain
            type="button"
            onClick={() => void handlePreviousPage()}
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
            onClick={() => void handleNextPage()}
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
