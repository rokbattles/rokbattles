"use client";

import { createSerializer, parseAsInteger, parseAsString, useQueryStates } from "nuqs";
import { useEffect, useState } from "react";
import { type ArenaResult, accountArenaEndpoint, loadArenaReports } from "@/lib/olympian-arena-api";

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

const cursorParams = {
  after: parseAsString,
  before: parseAsString,
  cursorGovernor: parseAsInteger,
};
const serializeCursor = createSerializer(cursorParams);

export function useOlympianArenaDuels(governorId?: number) {
  const endpoint =
    governorId == null ? "/proxy/v1/reports/duelbattle2" : accountArenaEndpoint(governorId);
  const [{ after, before, cursorGovernor }, setCursor] = useQueryStates(cursorParams);
  const staleCursor = governorId != null && cursorGovernor != null && cursorGovernor !== governorId;
  const query = staleCursor ? "" : serializeCursor(before ? { before } : { after });
  const [page, setPage] = useState<DuelPage | null>(null);

  useEffect(() => {
    // Browser Back can restore another governor's cursor after switching on a duel.
    if (staleCursor) void setCursor(null);
  }, [staleCursor, setCursor]);

  useEffect(() => {
    const controller = new AbortController();
    void loadArenaReports<OlympianArenaApiResponse>(`${endpoint}${query}`, controller.signal).then(
      (result) => {
        if (!controller.signal.aborted) setPage({ endpoint, query, ...result });
      }
    );
    return () => controller.abort();
  }, [endpoint, query]);

  const current = page?.endpoint === endpoint ? page : null;
  const loading = current?.query !== query;
  const nextAfter = current?.data?.nextAfter ?? null;
  const previousBefore = current?.data?.previousBefore ?? null;

  async function loadPage(after: string | null, before: string | null) {
    if (loading || (!after && !before)) return;

    try {
      await setCursor({ after, before, cursorGovernor: governorId ?? null });
    } catch (err) {
      const error = err instanceof Error ? err.message : "Failed to change page";
      setPage({ endpoint, query, data: null, loadedAt: null, error });
    }
  }

  return {
    data: current?.data?.items ?? [],
    pageQuery: current?.query ? serializeCursor(current.query, { cursorGovernor: governorId }) : "",
    loadedAt: current?.loadedAt ?? null,
    loading,
    error: current?.error ?? null,
    nextAfter,
    previousBefore,
    loadNextPage: () => loadPage(nextAfter, null),
    loadPreviousPage: () => loadPage(null, previousBefore),
  };
}
