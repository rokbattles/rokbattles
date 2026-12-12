"use client";

import { createSerializer, parseAsString, useQueryStates } from "nuqs";
import { useEffect, useRef, useState } from "react";
import { type ArenaResult, loadArenaReports } from "@/lib/olympian-arena-api";

export type OlympianArenaParticipant = {
  primaryCommanderId: number | null;
  primaryCommanderAwakened: boolean | null;
  secondaryCommanderId: number | null;
  secondaryCommanderAwakened: boolean | null;
};

export type OlympianArenaDuelSummary = {
  duelId: number;
  battles: number;
  kvkMapcode: string;
  kvkBanner: string | null;
  winStreak: number;
  mailTime: number;
  killCount: number;
  tradePercent: number;
  entry: {
    sender: OlympianArenaParticipant;
    opponent: OlympianArenaParticipant;
  };
};

type OlympianArenaApiResponse = {
  items: OlympianArenaDuelSummary[];
  nextAfter: string | null;
  previousBefore: string | null;
};

type DuelPage = ArenaResult<OlympianArenaApiResponse> & {
  endpoint: string;
  query: string;
};

const cursorParams = { after: parseAsString, before: parseAsString };
const serializeCursor = createSerializer(cursorParams);

export function useOlympianArenaDuels(endpoint = "/proxy/v1/reports/duelbattle2") {
  const [{ after, before }, setCursor] = useQueryStates(cursorParams);
  const query = serializeCursor(before ? { before } : { after });
  const previousEndpoint = useRef(endpoint);
  const [page, setPage] = useState<DuelPage | null>(null);

  useEffect(() => {
    // A cursor belongs to the governor whose duels supplied it.
    if (previousEndpoint.current !== endpoint) {
      previousEndpoint.current = endpoint;
      if (query) {
        void setCursor(null);
        return;
      }
    }

    const controller = new AbortController();
    void loadArenaReports<OlympianArenaApiResponse>(`${endpoint}${query}`, controller.signal).then(
      (result) => {
        if (!controller.signal.aborted) setPage({ endpoint, query, ...result });
      }
    );
    return () => controller.abort();
  }, [endpoint, query, setCursor]);

  const current = page?.endpoint === endpoint ? page : null;
  const loading = current?.query !== query;
  const nextAfter = current?.data?.nextAfter ?? null;
  const previousBefore = current?.data?.previousBefore ?? null;

  async function loadPage(after: string | null, before: string | null) {
    if (loading || (!after && !before)) return;

    try {
      await setCursor({ after, before });
    } catch (err) {
      const error = err instanceof Error ? err.message : "Failed to change page";
      setPage({ endpoint, query, data: null, loadedAt: null, error });
    }
  }

  return {
    data: current?.data?.items ?? [],
    pageQuery: current?.query ?? "",
    loadedAt: current?.loadedAt ?? null,
    loading,
    error: current?.error ?? null,
    nextAfter,
    previousBefore,
    loadNextPage: () => loadPage(nextAfter, null),
    loadPreviousPage: () => loadPage(null, previousBefore),
  };
}
