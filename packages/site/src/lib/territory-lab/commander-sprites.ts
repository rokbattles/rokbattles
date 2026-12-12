import { getCommanderSprites } from "@/lib/commander";
import { commanderOptions } from "@/lib/commander-options";

// Shares store the same English display names used by the commander selector.
export const routeCommanderNames = commanderOptions.map(({ name }) => name);
const commanderIds = new Map(commanderOptions.map(({ id, name }) => [name, id]));

export function routeCommanderSprite(name: string): string | undefined {
  // The generated profile is [mask, rarity background, portrait]. Keep only the
  // transparent portrait, so it can sit directly on the map.
  return getCommanderSprites(commanderIds.get(name))?.find(
    (url) => !url.includes("/img_icon_HeroProfile_BG")
  );
}
