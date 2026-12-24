"use client";

import { useEffect, useState } from "react";
import { fetchLootExplorerItems, type StrangeIncidentsLootDocument } from "@/lib/loot-explorer/api";
import { IncidentSlotCoverage } from "./incident-slot-coverage";
import { LootExplorerLayout } from "./loot-explorer-layout";
import { LootExplorerStatus } from "./loot-explorer-status";
import { LootExplorerSummary } from "./loot-explorer-summary";
import { LootSlots } from "./loot-slots";

export function StrangeIncidentsExplorer() {
  const [items, setItems] = useState<StrangeIncidentsLootDocument[]>([]);
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");

  useEffect(() => {
    let ignore = false;

    fetchLootExplorerItems<StrangeIncidentsLootDocument>("strange-incidents")
      .then((response) => {
        if (!ignore) {
          setItems(response.items);
          setStatus("ready");
        }
      })
      .catch(() => {
        if (!ignore) setStatus("error");
      });

    return () => {
      ignore = true;
    };
  }, []);

  if (status === "loading") {
    return (
      <LootExplorerStatus active="strange-incidents" message="Loading loot explorer data..." />
    );
  }

  if (status === "error") {
    return (
      <LootExplorerStatus active="strange-incidents" message="Failed to load loot explorer data." />
    );
  }

  return <StrangeIncidentsExplorerContent items={items} />;
}

export function StrangeIncidentsExplorerContent({
  items,
}: {
  items: StrangeIncidentsLootDocument[];
}) {
  const item = items.find((candidate) => candidate.kind === 70_005);

  return (
    <LootExplorerLayout active="strange-incidents">
      <LootExplorerSummary
        generatedAt={item?.refreshedAt}
        items={[{ label: "Results", value: item?.totals.results ?? 0 }]}
      />
      {item ? <IncidentSlotCoverage item={item} /> : null}
      {item && item.totals.matchedResults > 0 ? (
        <LootSlots slots={item.slots} noItem="observed" />
      ) : null}
    </LootExplorerLayout>
  );
}
