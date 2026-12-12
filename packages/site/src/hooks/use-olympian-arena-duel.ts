"use client";

import { useEffect, useState } from "react";
import { type ArenaResult, accountArenaEndpoint, loadArenaReports } from "@/lib/olympian-arena-api";
import type { DuelBattle2DetailItem, DuelBattle2DetailResponse } from "@/lib/types/duelbattle2";

export type DuelReportEntry = DuelBattle2DetailItem;

type DuelResult = ArenaResult<DuelBattle2DetailResponse> & { url: string };

export function useOlympianArenaDuel(duelId: number | null | undefined, governorId?: number) {
  const endpoint =
    governorId == null ? "/proxy/v1/report/duelbattle2" : accountArenaEndpoint(governorId);
  const url = duelId == null ? null : `${endpoint}/${encodeURIComponent(duelId)}`;
  const [result, setResult] = useState<DuelResult | null>(null);

  useEffect(() => {
    if (!url) return;

    const controller = new AbortController();
    void loadArenaReports<DuelBattle2DetailResponse>(url, controller.signal).then((response) => {
      if (!controller.signal.aborted) setResult({ url, ...response });
    });
    return () => controller.abort();
  }, [url]);

  const current = result?.url === url ? result : null;
  return {
    data: current?.data ?? null,
    loading: url != null && !current,
    error: current?.error ?? null,
  };
}
