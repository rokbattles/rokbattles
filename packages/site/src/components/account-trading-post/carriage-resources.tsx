import { getLootSprites } from "@/lib/loot-catalog";
import type { CarriageCounterparty, CarriageResource } from "@/lib/types/carriage";

const exactAmountFormatter = new Intl.NumberFormat("en-US");
const compactAmountFormatter = new Intl.NumberFormat("en-US", {
  notation: "compact",
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

export const tradingResources = [
  { type: 1, name: "Food" },
  { type: 2, name: "Wood" },
  { type: 3, name: "Stone" },
  { type: 4, name: "Gold" },
].map((resource) => ({ ...resource, spriteUrls: getLootSprites(1, resource.type) }));

export function counterpartyName(counterparty: CarriageCounterparty) {
  return counterparty.name.trim() || `Governor ${counterparty.governorId}`;
}

export function amountFor(resources: CarriageResource[], type: number) {
  return resources.find((resource) => resource.type === type)?.amount ?? 0;
}

export function ResourceAmount({ amount }: { amount: number }) {
  const exact = exactAmountFormatter.format(amount);

  return (
    <span title={exact} className="relative tabular-nums">
      {amount >= 1000 ? (
        <>
          <span aria-hidden="true">{compactAmountFormatter.format(amount)}</span>
          <span className="sr-only">{exact}</span>
        </>
      ) : (
        exact
      )}
    </span>
  );
}
