"use client";

import { useSearchParams } from "next/navigation";
import { useQueryStates } from "nuqs";
import { useEffect, useRef, useState } from "react";
import { reportUrlKeys } from "@/lib/report-url-keys";
import {
  loadReportPage,
  normalizeReportFilters,
  ReportFilterError,
  type ReportFilters,
  type ReportsSource,
  reportPageUrl,
  reportParsers,
  serializeReportLocation,
} from "@/lib/reports-query";
import type { ReportsListResponse } from "@/lib/types/reports-list";

type Page<Row> = {
  url: string;
  receiver?: number;
  search?: string;
  response?: ReportsListResponse<Row>;
  loadedAt?: Date;
  error?: string;
};

export function useReportsPage<Row>(source?: ReportsSource) {
  const [location, setParams] = useQueryStates(reportParsers, {
    urlKeys: reportUrlKeys,
    history: "push",
  });
  const { before, after, cursorGovernor, ...params } = location;
  const filters = normalizeReportFilters(params, source);
  const arena = source?.kind === "arena";
  const receiver = source?.governorId;
  const previousReceiver = useRef(receiver);
  const url = reportPageUrl(filters, before, after, source);
  const [page, setPage] = useState<Page<Row> | null>(null);
  const currentPage = page?.receiver === receiver ? page : null;
  const loading = currentPage?.url !== url;

  // History writes can lag behind the displayed results, especially in Safari.
  const searchParams = useSearchParams();
  const search = arena
    ? serializeReportLocation({
        ...filters,
        before,
        after: before ? null : after,
        cursorGovernor: before || after ? receiver : null,
      })
    : serializeReportLocation(searchParams, location);

  useEffect(() => {
    // Back can also restore a previous governor's cursor after switching on a duel.
    const staleCursor =
      arena && receiver != null && cursorGovernor != null && cursorGovernor !== receiver;
    const switched = previousReceiver.current !== receiver;
    previousReceiver.current = receiver;
    if (staleCursor || (switched && (before || after))) {
      void setParams({ before: null, after: null, cursorGovernor: null }, { history: "replace" });
      return;
    }

    if (!loading) return;

    const controller = new AbortController();
    const { signal } = controller;
    void loadReportPage<Row>(url, signal)
      .then((response) => {
        if (!signal.aborted) setPage({ url, receiver, search, response, loadedAt: new Date() });
      })
      .catch((error: unknown) => {
        if (!signal.aborted) {
          setPage({
            url,
            receiver,
            error:
              error instanceof ReportFilterError
                ? error.message
                : "Could not load reports. Please try again.",
          });
        }
      });
    return () => controller.abort();
  }, [after, arena, before, cursorGovernor, loading, receiver, search, setParams, url]);

  function retry() {
    setPage(null);
  }

  function applyFilters(changes: Partial<ReportFilters> | null) {
    if (changes && Object.entries(changes).every(([key, value]) => filters[key] === value)) return;
    void setParams(
      changes
        ? {
            ...normalizeReportFilters({ ...filters, ...changes }, source),
            before: null,
            after: null,
            cursorGovernor: null,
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
      cursorGovernor: arena ? (receiver ?? null) : null,
    });
    window.scrollTo({ top: 0, behavior: "smooth" });
  }

  return {
    filters,
    arena,
    personal: receiver != null,
    search: loading ? (currentPage?.search ?? search) : search,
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
