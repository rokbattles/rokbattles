"use client";

import { SettingsLink } from "@/components/(app)/account/settings/settings-link";
import { useAuthorizedApps } from "@/hooks/(app)/use-authorized-apps";

export function AuthorizedAppsLink() {
  const { apps } = useAuthorizedApps();
  const value =
    apps === undefined
      ? "…"
      : apps === null
        ? "View apps"
        : `${apps.length} ${apps.length === 1 ? "app" : "apps"}`;

  return <SettingsLink href="/account/settings/apps" label="Authorized Apps" value={value} />;
}
