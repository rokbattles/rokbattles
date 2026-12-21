"use client";

import { LoaderCircle, Map as MapIcon, Swords, Users } from "lucide-react";
import { lazy, useRef, useState } from "react";
import { Heading } from "@/components/ui/heading";
import type { ReportFilters } from "@/lib/reports-query";
import { BattleRoleEditor, BattleTypeEditor, GovernorFilter } from "./battle-filters";
import { CommanderSelection } from "./commander-filter";
import {
  battleRoleChips,
  battleTypeLabel,
  commanderPairLabel,
  commanderSlots,
} from "./filter-options";
import { FilterPopover } from "./filter-popover";

const loadCommanderEditor = () => import("./commander-editor");
const CommanderEditor = lazy(loadCommanderEditor);

function preloadCommanderEditor() {
  // Start on intent, not on initial render. The lazy boundary handles the actual load.
  void loadCommanderEditor().catch(() => undefined);
}

type ReportsFilterBarProps = {
  title: string;
  filters: ReportFilters;
  apply: (changes: Partial<ReportFilters> | null) => void;
  personal: boolean;
  arena: boolean;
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
  arena,
  loading,
}: ReportsFilterBarProps) {
  const group = useRef<HTMLDivElement>(null);
  const [governorReset, setGovernorReset] = useState(0);

  function apply(changes: Partial<ReportFilters> | null, trigger?: HTMLButtonElement | null) {
    if (!changes) setGovernorReset((key) => key + 1);
    update(changes);
    requestAnimationFrame(() => restoreFilterFocus(group.current, trigger));
  }

  const { playerId } = filters;
  const typeLabel = battleTypeLabel(filters);
  const roles = battleRoleChips(filters);
  const selected = commanderSlots.filter(({ key }) => filters[key]);
  const active = Object.values(filters).some(Boolean);

  return (
    <>
      <Heading>{title}</Heading>
      <div
        ref={group}
        role="group"
        aria-label={arena ? "Filter Olympian Arena reports" : "Filter battle reports"}
        className="@container/filters mt-3 grid grid-cols-2 items-stretch gap-2.5 sm:flex sm:flex-wrap"
      >
        {!personal ? (
          <GovernorFilter key={governorReset} playerId={playerId} apply={update} />
        ) : null}
        {!arena && (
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
        )}
        {!arena &&
          !personal &&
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
        <FilterPopover
          wide
          title="Commanders"
          icon={Users}
          label={commanderPairLabel(filters)}
          selection={
            selected.length ? (
              <span className="flex min-w-0 items-center gap-2.5 divide-x divide-white/20">
                {selected.map((slot, index) => (
                  <span key={slot.key} className="min-w-0 not-last:pr-2.5">
                    {index > 0 ? " " : null}
                    <CommanderSelection slot={slot} id={filters[slot.key]} />
                  </span>
                ))}
              </span>
            ) : null
          }
          remove={{ primary: null, secondary: null }}
          filters={filters}
          apply={apply}
          editor={CommanderEditor}
          preloadEditor={preloadCommanderEditor}
        />
      </div>
      <div className="flex h-9 items-center gap-4 text-sm text-zinc-400">
        {active ? (
          <button
            type="button"
            className="-ml-1.5 rounded-lg p-1.5 font-medium hover:text-white focus-visible:outline-2 focus-visible:outline-blue-400"
            onClick={() => apply(null)}
          >
            Clear all
          </button>
        ) : null}
        {loading ? (
          <span role="status" className="flex items-center gap-2 text-xs">
            <LoaderCircle aria-hidden className="size-4 motion-safe:animate-spin" />
            Updating reports
          </span>
        ) : null}
      </div>
    </>
  );
}
