import type { CombatLabPreviewCategoryScore, CombatLabPreviewDrastc } from "./preview-types";

type Category = keyof CombatLabPreviewDrastc["breakdown"];

const number = new Intl.NumberFormat("en-US", { maximumFractionDigits: 3 });
const rate = new Intl.NumberFormat("en-US", { style: "percent", maximumFractionDigits: 2 });

export function benchmarkValues(key: Category, { value, p10, p90 }: CombatLabPreviewCategoryScore) {
  if (![value, p10, p90].every(Number.isFinite)) return null;

  // Only the theoretical categories use all-zero fields to signal missing inputs.
  const fixed = key === "rage" || key === "assist";
  if (fixed && p10 === 0 && p90 === 0) return null;
  const formatter = key === "consistency" ? rate : number;
  return {
    value: formatter.format(value),
    // Keep scoring order. For Rage the shorter cycle is the higher-scoring bound.
    bounds: `${formatter.format(p10)} → ${formatter.format(p90)}`,
    source: fixed ? "Fixed" : "P10 → P90",
  };
}
