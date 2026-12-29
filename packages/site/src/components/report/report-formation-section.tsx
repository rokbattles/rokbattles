import { cn } from "cn";
import Image from "next/image";
import { ReportInscriptionBadge } from "@/components/report/report-inscription-badge";
import { getFormationInfo } from "@/hooks/use-formation-name";
import { getGameSpriteUrl } from "@/lib/game-sprite";
import { parseArmamentInscriptions } from "@/lib/report/parsers";
import type { BattleCommanderArmament } from "@/lib/types/battle";
import { armamentSlots, ReportArmamentSlot } from "./report-armament-slot";

const emptyFormationSprite = "img_FormationSettingPattern_0.png";
const formationGround = getGameSpriteUrl("img_FormationSettingPageGrassland.png");

const formationGlow = cn(
  "bg-[#193745] [box-shadow:0_0_7px_1px_#67e8f999,0_0_16px_3px_#216fdb55]",
  "before:pointer-events-none before:absolute before:rounded-[inherit] before:border",
  "before:border-x-[#7ce8ff26] before:border-y-[#7ce8ff49] before:content-['']",
  "before:[inset:-4px_-3px] before:[transform:rotate(-28deg)]",
  "after:pointer-events-none after:absolute after:inset-0 after:rounded-[inherit] after:border",
  "after:border-[#b1f2fb] after:content-[''] after:[box-shadow:inset_0_0_6px_1px_#42e8ff80]"
);

type ReportFormationSectionProps = {
  formation?: number;
  armaments?: readonly BattleCommanderArmament[];
};

export function ReportFormationSection({ formation, armaments }: ReportFormationSectionProps) {
  const formationInfo = getFormationInfo(formation);
  const hasFormation = (formation ?? 0) > 0;
  const formationName = formationInfo?.name ?? `Unknown Formation ${formation}`;
  const [formationTitle, formationLevel = ""] = formationName.split(" Formation", 2);

  const formationSprite = formationInfo?.sprite;
  const formationSpriteUrl = getGameSpriteUrl(formationSprite ?? emptyFormationSprite);

  const loadout = armamentSlots.map((slot) => ({
    slot,
    armament: armaments?.find((item) => item.id === slot.id),
  }));

  const inscriptions = loadout.flatMap(({ slot, armament }) =>
    parseArmamentInscriptions(armament?.affix).map((id) => ({ id, key: `${slot.id}-${id}` }))
  );

  return (
    <section
      aria-label="Formation and armaments"
      className="mx-auto w-full max-w-58 min-w-0 space-y-1.5"
    >
      <div
        aria-label="Formation and armament slots"
        role="group"
        className="grid grid-cols-[minmax(0,1fr)_5.5rem_minmax(0,1fr)] grid-rows-2 place-items-center gap-x-1 gap-y-14 py-2"
      >
        <div className="relative col-start-2 row-span-2 row-start-1">
          <div
            className={cn(
              "relative isolate grid size-22 place-items-center rounded-full",
              formationSprite ? formationGlow : "border border-white/10"
            )}
          >
            {formationSprite ? (
              <Image
                src={formationGround}
                alt=""
                width={88}
                height={88}
                className="absolute inset-0 size-full rounded-full object-cover"
                unoptimized
                draggable={false}
              />
            ) : null}
            <Image
              src={formationSpriteUrl}
              alt={hasFormation ? "" : "No formation"}
              width={88}
              height={88}
              className={cn(
                "relative object-contain",
                formationSprite ? "size-full" : "size-12 opacity-[.13]"
              )}
              unoptimized
              draggable={false}
            />
          </div>
          {hasFormation ? (
            <p className="absolute inset-x-[-0.75rem] top-full pt-2 text-center text-xs font-medium whitespace-nowrap text-zinc-300">
              {formationTitle}
              <br />
              Formation{formationLevel}
            </p>
          ) : null}
        </div>
        {loadout.map(({ slot, armament }) => (
          <ReportArmamentSlot key={slot.id} slot={slot} armament={armament} />
        ))}
      </div>
      {inscriptions.length > 0 ? (
        <ul aria-label="Inscriptions" className="grid grid-cols-2 gap-x-2 gap-y-1.5">
          {inscriptions.map(({ id, key }) => (
            <li key={key} className="flex min-w-0 justify-center">
              <ReportInscriptionBadge id={id} />
            </li>
          ))}
        </ul>
      ) : null}
    </section>
  );
}
