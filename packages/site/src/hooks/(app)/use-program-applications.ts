"use client";

import { useCallback, useEffect, useState } from "react";
import { fetchProgramApplications } from "@/lib/(app)/program-applications";
import type { ProgramApplication } from "@/lib/(app)/types/program-application";

export function useProgramApplications(enabled: boolean) {
  const [applications, setApplications] = useState<ProgramApplication[] | null>(null);
  const [loading, setLoading] = useState(enabled);

  const load = useCallback(async (signal?: AbortSignal) => {
    try {
      const applications = await fetchProgramApplications(signal);

      if (!signal?.aborted) setApplications(applications);
    } catch {
      if (!signal?.aborted) setApplications(null);
    } finally {
      if (!signal?.aborted) setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!enabled) {
      setApplications(null);
      setLoading(false);
      return;
    }

    const controller = new AbortController();
    setLoading(true);

    void load(controller.signal);

    return () => controller.abort();
  }, [enabled, load]);

  async function refresh() {
    setLoading(true);
    await load();
  }

  function recordApplication(application: ProgramApplication) {
    setApplications((current) => [
      ...(current ?? []).filter((item) => item.program !== application.program),
      application,
    ]);
  }

  return {
    applications: applications ?? [],
    statusAvailable: applications !== null,
    loading,
    refresh,
    recordApplication,
  };
}
