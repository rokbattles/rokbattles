import type { BarbarianLootDocument } from "./api";

export function barbarianYield({
  results,
  apUsed,
  honorPointsGained,
  xpGained,
}: BarbarianLootDocument["totals"]) {
  if (results <= 0 || apUsed <= 0) return null;

  return {
    honorPer100: (100 * honorPointsGained) / apUsed,
    xpPer100: (100 * xpGained) / apUsed,
  };
}
