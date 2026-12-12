export type ArenaResult<T> =
  | { data: T; loadedAt: Date; error: null }
  | { data: null; loadedAt: null; error: string };

export function accountArenaEndpoint(governorId: number) {
  return `/proxy/v1/me/governors/${governorId}/reports/duelbattle2`;
}

export async function loadArenaReports<T>(
  url: string,
  signal: AbortSignal
): Promise<ArenaResult<T>> {
  try {
    const response = await fetch(url, { cache: "no-store", signal });
    if (!response.ok) throw new Error("Failed to fetch data");

    const data = (await response.json()) as T;
    return { data, loadedAt: new Date(), error: null };
  } catch (err) {
    const error = err instanceof Error ? err.message : "Failed to fetch data";
    return { data: null, loadedAt: null, error };
  }
}
