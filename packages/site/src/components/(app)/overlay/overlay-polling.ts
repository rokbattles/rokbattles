const POLL_INTERVAL_MS = 3000;
const MAX_FALLBACK_MS = 60_000;
const MAX_RETRY_AFTER_MS = 5 * 60_000;

type PollCallbacks<T> = {
  onFeed(feed: T): void;
  onUnavailable(): void;
  onReconnect(): void;
};

function retryAfterMs(header: string | null): number | undefined {
  const value = header?.trim();
  if (!value) {
    return undefined;
  }

  // Retry-After accepts whole seconds or an HTTP-date. Don't let Date.parse
  // mistake malformed numeric delays (e.g. "1.5") for calendar dates.
  let milliseconds: number;
  if (/^\d+$/.test(value)) {
    milliseconds = Number(value) * 1000;
  } else if (/^[a-z]{3,9}[ ,]/i.test(value)) {
    milliseconds = Date.parse(value) - Date.now();
  } else {
    return undefined;
  }

  return Number.isNaN(milliseconds)
    ? undefined
    : Math.min(MAX_RETRY_AFTER_MS, Math.max(POLL_INTERVAL_MS, milliseconds));
}

export function startOverlayPolling<T>(token: string, callbacks: PollCallbacks<T>): () => void {
  const controller = new AbortController();
  let timer: ReturnType<typeof setTimeout>;
  let delay = POLL_INTERVAL_MS;
  let fallback = POLL_INTERVAL_MS;

  async function poll(): Promise<void> {
    try {
      const response = await fetch(`/proxy/v1/overlay/${token}`, {
        cache: "no-store",
        credentials: "omit",
        referrerPolicy: "no-referrer",
        signal: AbortSignal.any([controller.signal, AbortSignal.timeout(10_000)]),
      });

      if (controller.signal.aborted) {
        return;
      }

      if (response.status === 404 || response.status === 401) {
        callbacks.onUnavailable();
        return;
      }

      if (response.status === 429) {
        fallback = Math.min(MAX_FALLBACK_MS, fallback * 2);
        delay = retryAfterMs(response.headers.get("Retry-After")) ?? fallback;
        callbacks.onReconnect();
      } else {
        if (!response.ok) {
          throw new Error("Overlay feed unavailable");
        }

        const next: T = await response.json();

        if (controller.signal.aborted) {
          return;
        }

        delay = POLL_INTERVAL_MS;
        fallback = POLL_INTERVAL_MS;
        callbacks.onFeed(next);
      }
    } catch {
      if (controller.signal.aborted) {
        return;
      }

      callbacks.onReconnect();
    }

    timer = setTimeout(poll, delay);
  }

  void poll();

  return () => {
    controller.abort();
    clearTimeout(timer);
  };
}
