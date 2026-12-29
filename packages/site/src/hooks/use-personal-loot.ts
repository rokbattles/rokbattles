"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { toDateInput, todayUtcStartMillis } from "@/lib/loot/date";
import type { PersonalLootQueryResult } from "@/lib/types/loot";

export type PersonalLootEndpoint =
  | "barbarians"
  | "barbarian-forts"
  | "baulurs"
  | "lohars-trial"
  | "karuak-ceremony"
  | "kahars-treasure";

type PersonalLootOptions = {
  governorId: number | null | undefined;
  endpoint: PersonalLootEndpoint;
  type?: string;
  levels?: number[];
  startParam?: string | null;
  endParam?: string | null;
};

export type UsePersonalLootResult = {
  data: PersonalLootQueryResult | null;
  loading: boolean;
  error: string | null;
};

export function defaultLootDateRange() {
  const currentYear = new Date().getUTCFullYear();
  return {
    start: `${currentYear}-01-01`,
    end: toDateInput(todayUtcStartMillis()),
  };
}

function buildParams(options: PersonalLootOptions) {
  const defaults = defaultLootDateRange();
  const params = new URLSearchParams({
    start: options.startParam || defaults.start,
    end: options.endParam || defaults.end,
  });

  if (options.type) {
    params.set("type", options.type);
  }

  if (options.levels?.length) {
    params.set("level", options.levels.join(","));
  }

  return params;
}

export function usePersonalLoot(options: PersonalLootOptions): UsePersonalLootResult {
  const { endpoint, governorId, type, levels, startParam, endParam } = options;
  const [data, setData] = useState<PersonalLootQueryResult | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const pending = useRef<{ url: string; controller: AbortController } | null>(null);

  const fetchLoot = useCallback(async () => {
    if (governorId == null || !Number.isFinite(governorId)) {
      pending.current?.controller.abort();
      pending.current = null;
      setData(null);
      setError(null);
      setLoading(false);
      return;
    }

    const params = buildParams({ endpoint, governorId, type, levels, startParam, endParam });
    const url = `/proxy/v1/governor/${governorId}/loot/${endpoint}?${params}`;

    // Navigation can rebuild the levels array while the same request is still in flight.
    if (pending.current?.url === url) return;

    pending.current?.controller.abort();
    const controller = new AbortController();
    pending.current = { url, controller };
    setLoading(true);
    setError(null);

    try {
      const response = await fetch(url, { cache: "no-store", signal: controller.signal });

      if (!response.ok) {
        throw new Error(`Failed to load loot: ${response.status}`);
      }

      const result = (await response.json()) as PersonalLootQueryResult;
      if (!controller.signal.aborted) setData(result);
    } catch (fetchError) {
      if (controller.signal.aborted) return;
      setData(null);
      setError(fetchError instanceof Error ? fetchError.message : "Failed to load loot.");
    } finally {
      if (!controller.signal.aborted) {
        pending.current = null;
        setLoading(false);
      }
    }
  }, [endpoint, endParam, governorId, levels, startParam, type]);

  useEffect(() => {
    void fetchLoot();
  }, [fetchLoot]);

  return { data, loading, error };
}
