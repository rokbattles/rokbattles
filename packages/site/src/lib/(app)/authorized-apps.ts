import { cookies, headers } from "next/headers";
import { cache } from "react";
import type { AppPermission } from "@/lib/(app)/developer-apps";

export type AuthorizedApp = {
  id: string;
  name: string;
  authorizedOn: number;
  termsUrl: string | null;
  privacyUrl: string | null;
  permissions: AppPermission[];
};

export const getAuthorizedApps = cache(async (): Promise<AuthorizedApp[] | null> => {
  const [cookieStore, requestHeaders] = await Promise.all([cookies(), headers()]);
  const sid = cookieStore.get("sid")?.value;
  if (!sid) {
    return null;
  }

  const api = process.env.API_URL || "http://localhost:8001";
  const apiHeaders = new Headers({ Cookie: `sid=${sid}` });

  // The API rate limiter uses the client IP supplied by Cloudflare.
  const clientIp = requestHeaders.get("cf-connecting-ip");
  if (clientIp !== null) {
    apiHeaders.set("cf-connecting-ip", clientIp);
  }

  const response = await fetch(`${api}/v1/auth/authorized-apps`, {
    headers: apiHeaders,
    cache: "no-store",
  });

  return response.ok ? ((await response.json()) as AuthorizedApp[]) : null;
});
