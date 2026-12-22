"use client";

import { useEffect, useState } from "react";
import { fetchKaharTreasureLoot, type KaharTreasureLootDocument } from "@/lib/loot-explorer/api";
import { LootExplorerLayout } from "./loot-explorer-layout";
import { LootExplorerStatus } from "./loot-explorer-status";
import { LootExplorerSummary } from "./loot-explorer-summary";
import { LootSlots } from "./loot-slots";

export function KaharTreasureExplorer() {
  const [item, setItem] = useState<KaharTreasureLootDocument | null>(null);
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");

  useEffect(() => {
    let ignore = false;

    setStatus("loading");

    fetchKaharTreasureLoot()
      .then((response) => {
        if (ignore) {
          return;
        }

        setItem(response);
        setStatus("ready");
      })
      .catch(() => {
        if (!ignore) {
          setStatus("error");
        }
      });

    return () => {
      ignore = true;
    };
  }, []);

  if (status === "loading") {
    return <LootExplorerStatus active="kahars-treasure" message="Loading loot explorer data..." />;
  }

  if (status === "error") {
    return (
      <LootExplorerStatus active="kahars-treasure" message="Failed to load loot explorer data." />
    );
  }

  return <KaharTreasureExplorerContent item={item} />;
}

export function KaharTreasureExplorerContent({ item }: { item: KaharTreasureLootDocument | null }) {
  return (
    <LootExplorerLayout active="kahars-treasure">
      <LootExplorerSummary
        generatedAt={item?.refreshedAt}
        items={[
          { label: "Results", value: item?.totals.results ?? 0 },
          { label: "AP used", value: item?.totals.apUsed ?? 0 },
        ]}
      />
      <LootSlots slots={item?.slots} />
    </LootExplorerLayout>
  );
}
