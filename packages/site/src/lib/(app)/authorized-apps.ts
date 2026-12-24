import type { AppPermission } from "@/lib/(app)/developer-apps";

export type AuthorizedApp = {
  id: string;
  name: string;
  authorizedOn: number;
  termsUrl: string | null;
  privacyUrl: string | null;
  permissions: AppPermission[];
};

const endpoint = "/proxy/v1/auth/authorized-apps";

export async function fetchAuthorizedApps(signal: AbortSignal): Promise<AuthorizedApp[]> {
  const response = await fetch(endpoint, { cache: "no-store", signal });
  if (!response.ok) throw new Error("Unable to load authorized apps");
  return response.json();
}

export async function deauthorizeApp(id: string): Promise<void> {
  const response = await fetch(`${endpoint}/${encodeURIComponent(id)}`, { method: "DELETE" });
  if (!response.ok) throw new Error("Unable to deauthorize app");
}
