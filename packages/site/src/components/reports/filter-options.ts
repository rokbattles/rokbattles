import { commanderOptions } from "@/hooks/use-commander-name";
import { arkMatches, type ReportFilters, seasons } from "@/lib/reports-query";

export const battleTypes = {
  home: "Home",
  kvk: "KvK",
  ark: "Ark of Osiris",
  strife: "Supreme Strife",
} as const;
export const sides = { sender: "Sender", opponent: "Opponent", both: "Either side" } as const;
export const buildings = {
  flag: "Alliance flag",
  fortress: "Alliance fortress",
  other: "Other building",
} as const;

// Some commanders (e.g. both versions of Pelagius) share even their non-Prime name.
export const commanderChoices = commanderOptions.map(({ id, name, rarity }, index) => {
  const shared =
    commanderOptions[index - 1]?.name === name || commanderOptions[index + 1]?.name === name;
  const variant = shared ? ` (${rarity[0].toUpperCase()}${rarity.slice(1)})` : "";
  return { id, name: name + variant };
});

export function getCommanderLabel(id: number) {
  return commanderChoices.find((option) => option.id === id)?.name ?? String(id);
}

export const commanderPairs = {
  either: [
    { key: "primary", side: "either", position: "Primary" },
    { key: "secondary", side: "either", position: "Secondary" },
  ],
  sender: [
    { key: "senderPrimary", side: "sender", position: "Primary" },
    { key: "senderSecondary", side: "sender", position: "Secondary" },
  ],
  opponent: [
    { key: "opponentPrimary", side: "opponent", position: "Primary" },
    { key: "opponentSecondary", side: "opponent", position: "Secondary" },
  ],
} as const;

export type CommanderSlot = (typeof commanderPairs)[keyof typeof commanderPairs][number];

export function visibleCommanderPairs(filters: ReportFilters) {
  // Shared links with side-specific constraints keep those pairs until cleared.
  const legacy = [commanderPairs.sender, commanderPairs.opponent].filter((pair) =>
    pair.some(({ key }) => filters[key])
  );
  return legacy.length ? legacy : [commanderPairs.either];
}

export function commanderSlotLabel(slot: CommanderSlot, id: number | null) {
  const side = slot.side === "either" ? "" : `${sides[slot.side]} · `;
  return `${side}${slot.position} ${id ? getCommanderLabel(id) : "commander"}`;
}

export function battleTypeLabel({ type, subtype }: ReportFilters) {
  const subtypes = type === "kvk" ? seasons : arkMatches;
  const match = subtype ? subtypes[subtype] : null;
  return type && [battleTypes[type], match].filter(Boolean).join(" · ");
}

export function battleRoleChips({ openField, rally, garrison, building }: ReportFilters) {
  const roles: { label: string; remove: Partial<ReportFilters> }[] = [];
  if (openField) roles.push({ label: "Open field", remove: { openField: null } });
  if (rally) roles.push({ label: `Rally · ${sides[rally]}`, remove: { rally: null } });
  if (garrison) {
    roles.push({
      label: `${building ? buildings[building] : "Garrison"} · ${sides[garrison]}`,
      remove: { garrison: null, building: null },
    });
  }
  return roles;
}
