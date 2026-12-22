import { Subheading } from "@/components/ui/heading";
import type { BaulurRollSlot, LootDrop } from "@/lib/loot-explorer/api";
import { LootTable } from "./loot-table";

type LootSlotsProps =
  | { slots?: { slot: number; loot: LootDrop[] }[]; noItem?: never }
  | { slots?: BaulurRollSlot[]; noItem: "observed" | "baulur" };

export function LootSlots({ slots, noItem }: LootSlotsProps) {
  return (
    <div className="space-y-8">
      {slots?.map((slot) => (
        <section key={slot.slot} className="space-y-3">
          <Subheading level={3}>{`Slot ${slot.slot.toString()}`}</Subheading>
          <LootTable
            loot={slot.loot}
            noItem={
              noItem &&
              "noItemResults" in slot &&
              (slot.noItemResults > 0 || (noItem === "baulur" && slot.slot > 2))
                ? { dropRate: slot.noItemRate, results: slot.noItemResults }
                : undefined
            }
          />
        </section>
      ))}
    </div>
  );
}
