import { cn } from "cn";
import Image from "next/image";
import { getCommanderSprites, isPrimeCommander } from "@/lib/commander";
import { getGameSpriteUrl } from "@/lib/game-sprite";

type CommanderIconProps = {
  id: number | null | undefined;
  alt: string;
  awakened?: boolean | null;
  skinId?: number | null;
  className?: string;
  loading?: "eager" | "lazy";
  sizes?: string;
};

export function CommanderIcon({
  id,
  alt,
  awakened = false,
  skinId,
  className,
  loading = "lazy",
  sizes = "32px",
}: CommanderIconProps) {
  const spriteUrls = getCommanderSprites(id, awakened === true, skinId);

  const portrait = spriteUrls?.at(-1);
  if (!spriteUrls || !portrait) {
    return null;
  }

  // Paint the shared frame and background behind the lazy-loaded portrait
  // in CSS's front-to-back order, saving two image nodes per commander.
  const backgroundImage = spriteUrls
    .slice(0, -1)
    .reverse()
    .map((url) => `url("${url}")`)
    .join(", ");

  return (
    <span
      aria-label={alt}
      className={cn(
        "relative inline-grid size-8 shrink-0 align-middle *:col-start-1 *:row-start-1",
        className
      )}
      role="img"
    >
      <Image
        key={portrait}
        alt=""
        className="bg-contain bg-center bg-no-repeat object-contain"
        style={{ backgroundImage }}
        fill
        loading={loading}
        sizes={sizes}
        src={portrait}
        unoptimized
      />
      {isPrimeCommander(id) ? (
        <span
          className="pointer-events-none absolute"
          style={{
            left: `${((130 - 75 - 20) / 260) * 100}%`,
            top: `${((130 + 48.7 - 20) / 260) * 100}%`,
            width: `${(40 / 260) * 100}%`,
            height: `${(40 / 260) * 100}%`,
          }}
        >
          <Image
            alt=""
            fill
            loading={loading}
            sizes={sizes}
            src={getGameSpriteUrl("img_HeroSystemSpIcon.png")}
            unoptimized
          />
        </span>
      ) : null}
    </span>
  );
}
