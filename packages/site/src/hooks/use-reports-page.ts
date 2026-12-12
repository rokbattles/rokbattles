"use client";

import { usePathname, useSearchParams } from "next/navigation";
import { useQueryStates } from "nuqs";
import { useEffect, useRef, useState } from "react";
import { battleReportLinks } from "@/lib/account-reports-source";
import { reportUrlKeys } from "@/lib/report-url-keys";
import {
  type AccountReports,
  buildReportsQueryParams,
  loadReportPage,
  normalizeReportFilters,
  type ReportFilters,
  reportParsers,
  serializeReportLocation,
} from "@/lib/reports-query";
import type { ReportsListResponse } from "@/lib/types/reports-list";

type Page = {
  query: string;
  receiver?: number;
  search?: string;
  response?: ReportsListResponse;
  loadedAt?: Date;
  error?: string;
};

export function useReportsPage(account?: AccountReports) {
  const [location, setParams] = useQueryStates(reportParsers, {
    urlKeys: reportUrlKeys,
    history: "push",
  });
  // History writes can lag behind the displayed results, especially in Safari.
  // Keep unrelated query parameters while linking to the active filters immediately.
  const search = serializeReportLocation(useSearchParams(), location);
  const { before, after, ...params } = location;
  const filters = normalizeReportFilters(params, account);
  const receiver = account?.governorId;
  const previousReceiver = useRef(receiver);
  const query = buildReportsQueryParams(filters, before, after, account);
  const [page, setPage] = useState<Page | null>(null);
  const currentPage = page?.receiver === receiver ? page : null;
  const loading = currentPage?.query !== query;
  // Leave the old links alone while their replacement is in flight.
  const reportHref = battleReportLinks(
    usePathname(),
    loading ? (currentPage?.search ?? search) : search
  );

  useEffect(() => {
    // A governor switch happens outside the filter bar. Never reuse another governor's cursor.
    if (previousReceiver.current !== receiver) {
      previousReceiver.current = receiver;
      if (before || after) {
        void setParams({ before: null, after: null }, { history: "replace" });
        return;
      }
    }

    if (!loading) return;

    const controller = new AbortController();
    const { signal } = controller;
    void loadReportPage(query, signal)
      .then((response) => {
        if (!signal.aborted) setPage({ query, receiver, search, response, loadedAt: new Date() });
      })
      .catch(() => {
        if (!signal.aborted) {
          setPage({ query, receiver, error: "Could not load reports. Please try again." });
        }
      });
    return () => controller.abort();
  }, [after, before, loading, query, receiver, search, setParams]);

  function retry() {
    setPage(null);
  }

  function applyFilters(changes: Partial<ReportFilters> | null) {
    if (changes && Object.entries(changes).every(([key, value]) => filters[key] === value)) return;
    void setParams(
      changes
        ? {
            ...normalizeReportFilters({ ...filters, ...changes }, account),
            before: null,
            after: null,
          }
        : null
    );
  }

  const { items: data = [], nextAfter, previousBefore } = currentPage?.response ?? {};

  function changePage(direction: "next" | "previous") {
    const cursor = direction === "next" ? nextAfter : previousBefore;
    if (loading || !cursor) return;
    void setParams({
      before: direction === "previous" ? cursor : null,
      after: direction === "next" ? cursor : null,
    });
    window.scrollTo({ top: 0, behavior: "smooth" });
  }

  return {
    filters,
    reportHref,
    applyFilters,
    data,
    loadedAt: currentPage?.loadedAt ?? null,
    loading,
    error: loading ? null : currentPage.error,
    retry,
    nextAfter,
    previousBefore,
    changePage,
  };
}
