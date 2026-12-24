"use client";

import { useEffect, useState } from "react";
import { Subheading } from "@/components/ui/heading";
import { type BarbarianLootDocument, fetchLootExplorerItems } from "@/lib/loot-explorer/api";
import {
  barbarianFamilies,
  findBarbarianFamily,
  levelOptions,
  resolveActiveLevels,
} from "@/lib/loot-explorer/catalog";
import { BarbarianYields } from "./barbarian-yields";
import { LootExplorerFilters } from "./loot-explorer-filters";
import { LootExplorerLayout } from "./loot-explorer-layout";
import { LootExplorerStatus } from "./loot-explorer-status";
import { LootExplorerSummary } from "./loot-explorer-summary";
import { LootTable } from "./loot-table";

export function BarbarianExplorer({
  selectedType,
  selectedLevels,
}: {
  selectedType?: string;
  selectedLevels: number[];
}) {
  const [items, setItems] = useState<BarbarianLootDocument[]>([]);
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");

  useEffect(() => {
    let ignore = false;

    setStatus("loading");
    fetchLootExplorerItems<BarbarianLootDocument>("barbarians")
      .then((response) => {
        if (ignore) {
          return;
        }
        setItems(response.items);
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
    return <LootExplorerStatus active="barbarians" message="Loading loot explorer data..." />;
  }

  if (status === "error") {
    return <LootExplorerStatus active="barbarians" message="Failed to load loot explorer data." />;
  }

  const availableFamilies = barbarianFamilies.filter((option) => items.some(option.matches));
  const levelOptionsByType = Object.fromEntries(
    availableFamilies.map((option) => [option.key, levelOptions(items.filter(option.matches))])
  );
  const family = findBarbarianFamily(selectedType, items);
  const familyItems = items.filter(family.matches);
  const levels = levelOptionsByType[family.key] ?? [];
  const activeLevels = resolveActiveLevels({
    allowMultiple: true,
    options: levels,
    selectedLevels,
  });
  const visibleItems = familyItems
    .filter((item) => activeLevels.includes(item.level))
    .sort((left, right) => left.level - right.level || left.kind - right.kind);
  const totals = visibleItems.reduce(
    (acc, item) => ({
      results: acc.results + item.totals.results,
      apUsed: acc.apUsed + item.totals.apUsed,
      honor: acc.honor + item.totals.honorPointsGained,
      xp: acc.xp + item.totals.xpGained,
    }),
    { results: 0, apUsed: 0, honor: 0, xp: 0 }
  );
  const generatedAt = visibleItems[0]?.refreshedAt ?? familyItems[0]?.refreshedAt;

  return (
    <LootExplorerLayout active="barbarians">
      <LootExplorerFilters
        typeOptions={availableFamilies.map((option) => ({
          value: option.key,
          label: option.label,
        }))}
        selectedType={family.key}
        levelOptions={levels}
        levelOptionsByType={levelOptionsByType}
        selectedLevels={activeLevels}
      />
      <LootExplorerSummary
        generatedAt={generatedAt}
        items={[
          { label: "Results", value: totals.results },
          { label: "AP used", value: totals.apUsed },
          { label: "Honor gained", value: totals.honor },
          { label: "XP gained", value: totals.xp },
        ]}
      />
      <BarbarianYields items={visibleItems} />
      <div className="space-y-8">
        {visibleItems.map((item) => (
          <section key={`${item.kind}:${item.level}`} className="space-y-3">
            <Subheading>{`${family.label} level ${item.level.toString()}`}</Subheading>
            <LootTable loot={item.loot} />
          </section>
        ))}
      </div>
    </LootExplorerLayout>
  );
}
