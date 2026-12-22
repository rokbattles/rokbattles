"use client";

import { use, useCallback, useEffect, useRef, useState } from "react";
import type { CurrentUser } from "@/lib/types/current-user";
import { GovernorContext } from "@/providers/governor-context";

interface CurrentUserResponse {
  user: CurrentUser | null;
}

type UseCurrentUserOptions = {
  initialUser?: CurrentUser | null;
};

type FetchUserOptions = {
  showLoading?: boolean;
};

export function useCurrentUser(options: UseCurrentUserOptions = {}) {
  const { initialUser } = options;
  const hasInitialUser = initialUser !== undefined;
  const [user, setUser] = useState<CurrentUser | null>(initialUser ?? null);
  const [loading, setLoading] = useState(!hasInitialUser);
  const mountedRef = useRef(true);
  const activeRequest = useRef<AbortController | null>(null);
  const { setGovernors } = use(GovernorContext);

  const fetchUser = useCallback(
    async ({ showLoading = true }: FetchUserOptions = {}) => {
      if (!mountedRef.current) {
        return;
      }

      activeRequest.current?.abort();
      const controller = new AbortController();
      activeRequest.current = controller;
      const { signal } = controller;

      if (showLoading) {
        setLoading(true);
      }

      try {
        const response = await fetch("/proxy/v1/auth/me", { signal });

        if (signal.aborted) {
          return;
        }

        if (response.status === 401) {
          setUser(null);
          setGovernors([]);
          return;
        }

        if (!response.ok) {
          throw new Error("Failed to fetch data");
        }

        const payload = (await response.json()) as CurrentUserResponse;
        if (signal.aborted) return;

        const nextUser = payload?.user ?? null;
        setUser(nextUser);
        setGovernors(nextUser?.claimedGovernors ?? []);
      } catch (err) {
        if (signal.aborted) {
          return;
        }

        console.error("Failed to fetch data", err);
        setUser(null);
        setGovernors([]);
      } finally {
        if (!signal.aborted) {
          activeRequest.current = null;
          if (showLoading) setLoading(false);
        }
      }
    },
    [setGovernors]
  );

  useEffect(() => {
    mountedRef.current = true;
    if (!hasInitialUser) {
      void fetchUser({ showLoading: true });
    }

    return () => {
      mountedRef.current = false;
      activeRequest.current?.abort();
    };
  }, [fetchUser, hasInitialUser]);

  const refresh = useCallback(() => fetchUser({ showLoading: true }), [fetchUser]);

  return {
    user,
    loading,
    refresh,
  };
}
