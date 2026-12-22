import type { CombatLabPreviewRangeKey } from "@/lib/combat-lab/preview-types";

export const DAY_MS = 24 * 60 * 60 * 1_000;

export const dateFormatter = new Intl.DateTimeFormat("en-US", {
  month: "short",
  day: "numeric",
  timeZone: "UTC",
});

export const decimalFormatter = new Intl.NumberFormat("en-US", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

export function numberOrZero(value: unknown) {
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

export function trendBucketDays(rangeKey: CombatLabPreviewRangeKey) {
  return rangeKey === "1y" ? 14 : rangeKey === "6m" ? 7 : 1;
}
