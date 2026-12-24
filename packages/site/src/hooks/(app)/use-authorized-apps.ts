"use client";

import { useEffect, useState } from "react";
import { type AuthorizedApp, fetchAuthorizedApps } from "@/lib/(app)/authorized-apps";

export function useAuthorizedApps() {
  const [apps, setApps] = useState<AuthorizedApp[] | null>();

  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    fetchAuthorizedApps(signal)
      .then((result) => {
        if (!signal.aborted) setApps(result);
      })
      .catch(() => {
        if (!signal.aborted) setApps(null);
      });

    return () => controller.abort();
  }, []);

  function removeApp(id: string) {
    setApps((current) => current?.filter((app) => app.id !== id) ?? current);
  }

  return { apps, removeApp };
}
