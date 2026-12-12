import { commanderMap } from "@/lib/commander";

export const commanderOptions = Object.entries(commanderMap)
  .map(([id, { name, prime, rarity }]) => ({
    id: Number(id),
    name: prime ? `${name} (Prime)` : name,
    rarity,
  }))
  .sort((a, b) => a.name.localeCompare(b.name));
