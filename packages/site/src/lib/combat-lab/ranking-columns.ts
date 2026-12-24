import type { CombatLabRankingSort } from "./rankings-api";

export const breakdownColumns: Array<{
  key: Exclude<CombatLabRankingSort, "overall">;
  label: string;
  title: string;
}> = [
  { key: "damage", label: "D", title: "Damage" },
  { key: "rage", label: "R", title: "Rage" },
  { key: "assist", label: "A", title: "Assist" },
  { key: "sustainability", label: "S", title: "Sustainability" },
  { key: "trade", label: "T", title: "Trade" },
  { key: "consistency", label: "C", title: "Consistency" },
];
