"use client";

import { useSearchParams } from "next/navigation";
import { use } from "react";
import { ResourcesFiltersClient } from "@/components/account-resources/resources-filters-client";
import { Text } from "@/components/ui/text";
import { toDateInput, todayUtcStartMillis } from "@/lib/loot/date";
import { resolveResourceRange } from "@/lib/resources/date-range";
import { GovernorContext } from "@/providers/governor-context";
import { CarriageTransfers } from "./carriage-transfers";

export function AccountCarriageTransfers() {
  const governorId = use(GovernorContext)?.activeGovernor?.governorId;
  const searchParams = useSearchParams();

  const today = toDateInput(todayUtcStartMillis());
  const range = resolveResourceRange(searchParams.get("start"), searchParams.get("end"), today);

  return governorId == null ? (
    <Text>Select a governor to view carriage transfers.</Text>
  ) : (
    <div className="space-y-6">
      <ResourcesFiltersClient
        startDate={range.start}
        endDate={range.end}
        maxDate={today}
        rangeLabel="Trading Post"
      />
      <CarriageTransfers
        key={`${governorId}:${range.start}:${range.end}`}
        governorId={governorId}
        range={range}
      />
    </div>
  );
}
