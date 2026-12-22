"use client";

import { useMemo } from "react";
import type {
  CombatLabPreviewLoadouts,
  CombatLabPreviewRangeKey,
} from "@/lib/combat-lab/preview-types";
import { createSkillPreview } from "@/lib/combat-lab/skill-preview";
import { SkillCard } from "./skill-card";

export function CombatLabSkills({
  primaryCommanderName,
  rangeKey,
  secondaryCommanderName,
  skills,
}: {
  primaryCommanderName: string;
  rangeKey: CombatLabPreviewRangeKey;
  secondaryCommanderName: string;
  skills?: CombatLabPreviewLoadouts["skills"] | null;
}) {
  const skillPreviews = useMemo(
    () => [
      createSkillPreview("primary", skills?.primary, rangeKey),
      createSkillPreview("secondary", skills?.secondary, rangeKey),
    ],
    [rangeKey, skills]
  );

  return (
    <>
      {skillPreviews.map((preview) => (
        <SkillCard
          commanderName={preview.role === "primary" ? primaryCommanderName : secondaryCommanderName}
          key={preview.role}
          preview={preview}
        />
      ))}
    </>
  );
}
