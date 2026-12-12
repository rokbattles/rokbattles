"use client";

import { LoaderCircle, Map as MapIcon, Swords, Users } from "lucide-react";
import { useRef } from "react";
import { Heading } from "@/components/ui/heading";
import type { ReportFilters } from "@/lib/reports-query";
import { BattleRoleEditor, BattleTypeEditor, GovernorFilter } from "./battle-filters";
import { CommanderEditor, CommanderSelection } from "./commander-filter";
import {
  battleRoleChips,
  battleTypeLabel,
  commanderSlotLabel,
  sides,
  visibleCommanderPairs,
} from "./filter-options";
import { FilterPopover } from "./filter-popover";

type ReportsFilterBarProps = {
  title: string;
  filters: ReportFilters;
  apply: (changes: Partial<ReportFilters> | null) => void;
  personal: boolean;
  loading: boolean;
};

// Clear all and removable chips can unmount the focused button.
function restoreFilterFocus(group: HTMLDivElement | null, trigger?: HTMLButtonElement | null) {
  if (document.activeElement !== document.body) return;
  const target = trigger?.isConnected ? trigger : group?.querySelector("button");
  target?.focus({ preventScroll: true });
}

export default function ReportsFilterBar({
  title,
  filters,
  apply: update,
  personal,
  loading,
}: ReportsFilterBarProps) {
  const group = useRef<HTMLDivElement>(null);

  function apply(changes: Partial<ReportFilters> | null, trigger?: HTMLButtonElement | null) {
    update(changes);
    requestAnimationFrame(() => restoreFilterFocus(group.current, trigger));
  }

  const { playerId } = filters;
  const typeLabel = battleTypeLabel(filters);
  const roles = battleRoleChips(filters);
  const active = Object.values(filters).some(Boolean);

  return (
    <>
      <div className="flex min-h-8 items-center justify-between gap-2">
        <Heading>{title}</Heading>
        <div className="flex items-center gap-2">
          {active ? (
            <button
              type="button"
              className="shrink-0 whitespace-nowrap rounded-lg p-1.5 text-sm font-medium text-zinc-400 hover:text-white focus-visible:outline-2 focus-visible:outline-blue-400"
              onClick={() => apply(null)}
            >
              Clear all
            </button>
          ) : null}
          {loading ? (
            <span role="status" className="flex items-center gap-2 text-xs text-zinc-400">
              <LoaderCircle aria-hidden className="size-4 animate-spin" />
              <span className="max-sm:sr-only">Updating reports</span>
            </span>
          ) : null}
        </div>
      </div>
      <div
        ref={group}
        role="group"
        aria-label="Filter battle reports"
        className="mt-4 grid grid-cols-2 items-stretch gap-2.5 sm:flex sm:flex-wrap"
      >
        <FilterPopover
          title="Battle type"
          label={typeLabel || "Battle type"}
          icon={MapIcon}
          selection={typeLabel}
          remove={{ type: null, subtype: null }}
          filters={filters}
          apply={apply}
          editor={BattleTypeEditor}
        />
        {!personal &&
          (roles.length ? roles : [null]).map((role, index) => (
            <FilterPopover
              key={index === 0 ? "role" : "second-role"}
              title="Battle role"
              label={role?.label ?? "Battle role"}
              icon={Swords}
              selection={role?.label}
              remove={role?.remove}
              filters={filters}
              apply={apply}
              editor={BattleRoleEditor}
            />
          ))}
        {visibleCommanderPairs(filters).map((pair) => {
          const [primary, secondary] = pair;
          const selected = pair.filter(({ key }) => filters[key]);
          const label = selected
            .map((slot) => commanderSlotLabel(slot, filters[slot.key]))
            .join(" and ");
          return (
            <FilterPopover
              key={primary.side}
              title={
                primary.side === "either"
                  ? "Commanders · Either side"
                  : `${sides[primary.side]} commanders`
              }
              icon={Users}
              label={label || "Commanders"}
              selection={
                selected.length ? (
                  <span className="flex min-w-0 items-center gap-2.5 divide-x divide-white/20">
                    {selected.map((slot) => (
                      <span key={slot.key} className="min-w-0 not-last:pr-2.5">
                        <CommanderSelection slot={slot} id={filters[slot.key]} />
                      </span>
                    ))}
                  </span>
                ) : null
              }
              remove={{ [primary.key]: null, [secondary.key]: null }}
              filters={filters}
              apply={apply}
              editor={CommanderEditor}
              slot={!filters[primary.key] || filters[secondary.key] ? primary : secondary}
            />
          );
        })}
        {!personal ? <GovernorFilter playerId={playerId} apply={update} /> : null}
      </div>
    </>
  );
}
