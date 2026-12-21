"use client";

import { UserRound } from "lucide-react";
import { CommanderIcon } from "@/components/commander-icon";
import {
  commanderSlotLabel,
  getCommanderLabel,
  type CommanderSlot as Slot,
} from "./filter-options";

export function CommanderSelection({ slot, id }: { slot: Slot; id: number | null }) {
  const name = id ? getCommanderLabel(id) : commanderSlotLabel(slot, null);
  return (
    <span className="flex min-w-0 items-center gap-1.5 text-left">
      <span
        aria-hidden
        className="grid size-9 shrink-0 place-items-center max-[360px]:size-7 group-data-short/sheet:size-7"
      >
        {id ? (
          <CommanderIcon id={id} alt={name} awakened className="size-full" sizes="36px" />
        ) : (
          <UserRound className="size-5 text-zinc-500" />
        )}
      </span>
      <span
        title={name}
        className="line-clamp-2 text-[13px]/4 font-medium wrap-anywhere max-[360px]:text-xs"
      >
        {name}
      </span>
    </span>
  );
}
