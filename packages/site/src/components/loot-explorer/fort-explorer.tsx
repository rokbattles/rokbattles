"use client";

import { useEffect, useState } from "react";
import { Subheading } from "@/components/ui/heading";
import { type BarbarianFortLootDocument, fetchLootExplorerItems } from "@/lib/loot-explorer/api";
import {
  findFortFamily,
  fortFamilies,
  levelOptions,
  resolveActiveLevels,
} from "@/lib/loot-explorer/catalog";
import { formatNumber } from "@/lib/loot-explorer/format";
import { FortTierCoverage } from "./fort-tier-coverage";
import { LootExplorerFilters } from "./loot-explorer-filters";
import { LootExplorerLayout } from "./loot-explorer-layout";
import { LootExplorerStatus } from "./loot-explorer-status";
import { LootExplorerSummary } from "./loot-explorer-summary";
import { LootTable } from "./loot-table";

export function FortExplorer({
  selectedType,
  selectedLevels,
}: {
  selectedType?: string;
  selectedLevels: number[];
}) {
  const [items, setItems] = useState<BarbarianFortLootDocument[]>([]);
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");

  useEffect(() => {
    let ignore = false;

    setStatus("loading");
    fetchLootExplorerItems<BarbarianFortLootDocument>("barbarian-forts")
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
    return <LootExplorerStatus active="barbarian-forts" message="Loading loot explorer data..." />;
  }

  if (status === "error") {
    return (
      <LootExplorerStatus active="barbarian-forts" message="Failed to load loot explorer data." />
    );
  }

  const availableFamilies = fortFamilies.filter((option) =>
    items.some((item) => item.kind === option.kind)
  );
  const levelOptionsByType = Object.fromEntries(
    availableFamilies.map((option) => [
      option.key,
      levelOptions(items.filter((item) => item.kind === option.kind)),
    ])
  );
  const family = findFortFamily(selectedType, items);
  const familyItems = items.filter((item) => item.kind === family.kind);
  const levels = levelOptionsByType[family.key] ?? [];
  const activeLevels = resolveActiveLevels({
    allowMultiple: false,
    options: levels,
    selectedLevels,
  });
  const visibleItems = familyItems
    .filter((item) => activeLevels.includes(item.level))
    .sort((left, right) => left.level - right.level);
  const totals = visibleItems.reduce(
    (acc, item) => ({
      results: acc.results + item.totals.results,
      apUsed: acc.apUsed + item.totals.apUsed,
      honor: acc.honor + item.totals.honorPointsGained,
    }),
    { results: 0, apUsed: 0, honor: 0 }
  );
  const generatedAt = visibleItems[0]?.refreshedAt ?? familyItems[0]?.refreshedAt;

  return (
    <LootExplorerLayout active="barbarian-forts">
      <LootExplorerFilters
        typeOptions={availableFamilies.map((option) => ({
          value: option.key,
          label: option.label,
        }))}
        selectedType={family.key}
        levelOptions={levels}
        levelOptionsByType={levelOptionsByType}
        selectedLevels={activeLevels}
        allowMultipleLevels={false}
      />
      <LootExplorerSummary
        generatedAt={generatedAt}
        items={[
          { label: "Results", value: totals.results },
          { label: "AP used", value: totals.apUsed },
          { label: "Honor gained", value: totals.honor },
        ]}
      />
      <div className="space-y-10">
        {visibleItems.map((item) => (
          <section key={`${item.kind}:${item.level}`} className="space-y-5">
            <Subheading>{`${family.label} level ${item.level.toString()}`}</Subheading>
            <FortTierCoverage item={item} />
            {item.rewardTiers.map((tier) => (
              <div key={tier.tier} className="space-y-3">
                <Subheading
                  level={3}
                  id={`reward-tier-${tier.tier}`}
                  tabIndex={-1}
                  className="scroll-mt-6"
                >
                  Reward Tier {tier.tier} · {formatNumber(tier.results)}{" "}
                  {tier.results === 1 ? "result" : "results"}
                </Subheading>
                <LootTable loot={tier.loot} />
              </div>
            ))}
          </section>
        ))}
      </div>
    </LootExplorerLayout>
  );
}
