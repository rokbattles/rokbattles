import { Ellipsis } from "lucide-react";
import { Avatar } from "@/components/ui/avatar";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dropdown,
  DropdownButton,
  DropdownDivider,
  DropdownItem,
  DropdownLabel,
  DropdownMenu,
} from "@/components/ui/dropdown";
import { TableCell, TableRow } from "@/components/ui/table";
import type { ClaimedGovernor } from "@/lib/types/current-user";
import type { BindActions } from "./bind-actions";

type BindRowProps = BindActions & {
  bind: ClaimedGovernor;
  isSelected: boolean;
  onSelectionChange: (id: number, checked: boolean) => void;
  onManageShares: (id: number) => void;
};

export function BindRow({
  bind,
  isSelected,
  onSelectionChange,
  disabled,
  onSetDefault,
  onFindMore,
  onShare,
  onUnlink,
  onManageShares,
}: BindRowProps) {
  const id = bind.governorId;
  const name = bind.governorName ?? `Governor ${id}`;
  const recipientCount = bind.sharedWith?.length ?? 0;

  return (
    <TableRow data-selected={isSelected || undefined} className="data-selected:bg-white/5">
      <TableCell>
        <Checkbox
          aria-label={`Select ${name}`}
          checked={isSelected}
          disabled={disabled}
          onChange={(checked) => onSelectionChange(id, checked)}
        />
      </TableCell>
      <TableCell>
        <div className="flex items-center gap-2 sm:gap-3">
          <Avatar
            src={bind.governorAvatar}
            initials={name[0]}
            className="size-8 shrink-0 sm:size-9"
            square
          />
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-x-2 whitespace-normal font-medium">
              <span className="min-w-0 wrap-anywhere">{name}</span>
              {bind.default ? <Badge color="emerald">Default</Badge> : null}
            </div>
            <div className="text-xs text-zinc-400">{id}</div>
            {bind.isShared || recipientCount > 0 ? (
              <div className="mt-0.5 text-xs text-zinc-400 sm:hidden">
                {bind.isShared ? "Shared with you" : `Shared with ${recipientCount}`}
              </div>
            ) : null}
          </div>
        </div>
      </TableCell>
      <TableCell className="hidden sm:table-cell">
        {bind.isShared ? (
          <Badge color="sky">Shared with you</Badge>
        ) : recipientCount > 0 ? (
          <Button plain onClick={() => onManageShares(id)} disabled={disabled}>
            Shared with {recipientCount}
          </Button>
        ) : (
          <span className="text-zinc-400">Primary</span>
        )}
      </TableCell>
      <TableCell className="text-right">
        <Dropdown>
          <DropdownButton as={Button} plain disabled={disabled} aria-label={`Actions for ${name}`}>
            <Ellipsis data-slot="icon" aria-hidden="true" />
          </DropdownButton>
          <DropdownMenu className="min-w-48" anchor="bottom end">
            <DropdownItem onClick={() => onSetDefault(id)} disabled={bind.default}>
              <DropdownLabel>Set default</DropdownLabel>
            </DropdownItem>
            {bind.isShared ? null : (
              <>
                <DropdownItem onClick={() => onFindMore(id)}>
                  <DropdownLabel>Find related governors</DropdownLabel>
                </DropdownItem>
                <DropdownItem onClick={() => onShare([bind])}>
                  <DropdownLabel>Share</DropdownLabel>
                </DropdownItem>
                {recipientCount > 0 ? (
                  <DropdownItem onClick={() => onManageShares(id)}>
                    <DropdownLabel>Manage access</DropdownLabel>
                  </DropdownItem>
                ) : null}
              </>
            )}
            <DropdownDivider />
            <DropdownItem onClick={() => onUnlink([bind])}>
              <DropdownLabel>{bind.isShared ? "Leave shared governor" : "Unbind"}</DropdownLabel>
            </DropdownItem>
          </DropdownMenu>
        </Dropdown>
      </TableCell>
    </TableRow>
  );
}
