"use client";

import { Checkbox } from "@/components/ui/checkbox";
import { Table, TableBody, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Text } from "@/components/ui/text";
import type { ClaimedGovernor } from "@/lib/types/current-user";
import type { BindActions } from "./bind-actions";
import { BindRow } from "./bind-row";
import { BindSelectionActions } from "./bind-selection-actions";

type BindsListProps = BindActions & {
  binds: ClaimedGovernor[];
  selected: ClaimedGovernor[];
  onSelectionChange: (ids: number[]) => void;
  onManageShares: (id: number) => void;
};

export function BindsList({
  binds,
  selected,
  onSelectionChange,
  onManageShares,
  ...actions
}: BindsListProps) {
  if (binds.length === 0) {
    return <Text>No governors bound yet.</Text>;
  }

  const selectedIds = new Set(selected.map((bind) => bind.governorId));
  const allSelected = selected.length === binds.length;

  const updateSelection = (governorId: number, checked: boolean) => {
    onSelectionChange(
      checked ? [...selectedIds, governorId] : [...selectedIds].filter((id) => id !== governorId)
    );
  };

  return (
    <div className="space-y-3" aria-busy={actions.disabled}>
      <BindSelectionActions selected={selected} {...actions} />
      <Table dense className="[--gutter:--spacing(0)]">
        <caption className="sr-only">Governor binds</caption>
        <TableHead>
          <TableRow>
            <TableHeader className="w-10">
              <Checkbox
                aria-label="Select all governors"
                checked={allSelected}
                indeterminate={!allSelected && selected.length > 0}
                disabled={actions.disabled}
                onChange={() =>
                  onSelectionChange(allSelected ? [] : binds.map((bind) => bind.governorId))
                }
              />
            </TableHeader>
            <TableHeader scope="col">Governor</TableHeader>
            <TableHeader scope="col" className="hidden sm:table-cell">
              Access
            </TableHeader>
            <TableHeader scope="col" className="w-12 text-right">
              <span className="sr-only">Actions</span>
            </TableHeader>
          </TableRow>
        </TableHead>
        <TableBody>
          {binds.map((bind) => (
            <BindRow
              key={bind.governorId}
              bind={bind}
              isSelected={selectedIds.has(bind.governorId)}
              onSelectionChange={updateSelection}
              onManageShares={onManageShares}
              {...actions}
            />
          ))}
        </TableBody>
      </Table>
    </div>
  );
}
