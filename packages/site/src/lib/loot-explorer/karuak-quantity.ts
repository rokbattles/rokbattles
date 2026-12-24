import type { KaruakCeremonyLootDocument } from "./api";

// A result can contain the same item in several slots. Units add across slots, drop rates do not.
export function karuakQuantity(item: KaruakCeremonyLootDocument, rewardKey: string) {
  if (item.totals.results <= 0) return null;

  let units = 0;
  for (const slot of item.slots) {
    for (const reward of slot.loot) {
      if (`${reward.type}:${reward.subType}` === rewardKey) units += reward.totalQuantity;
    }
  }

  return { units, perHundred: (100 * units) / item.totals.results };
}
