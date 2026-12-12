"use client";

import { use } from "react";
import { GovernorContext } from "@/providers/governor-context";

export function useAccountOlympianArenaEndpoint() {
  const governorId = use(GovernorContext)?.activeGovernor?.governorId;
  return governorId == null ? null : `/proxy/v1/me/governors/${governorId}/reports/duelbattle2`;
}
