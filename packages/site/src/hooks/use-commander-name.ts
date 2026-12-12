"use client";

import { commanderMap, getCommanderName as getCommanderNameById } from "@/lib/commander";

export function getCommanderName(id: number | null | undefined) {
  return getCommanderNameById(id);
}

export const commanderOptions = Object.entries(commanderMap)
  .map(([id, { name, prime, rarity }]) => ({
    id: Number(id),
    name: prime ? `${name} (Prime)` : name,
    rarity,
  }))
  .sort((a, b) => a.name.localeCompare(b.name));

export function useCommanderOptions() {
  return commanderOptions;
}
