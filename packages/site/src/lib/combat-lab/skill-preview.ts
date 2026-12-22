import type { CombatLabPreviewRangeKey, CombatLabPreviewSkillUsage } from "./preview-types";

const dateFormatter = new Intl.DateTimeFormat("en-US", {
  month: "short",
  day: "numeric",
  timeZone: "UTC",
});

const DAY_MS = 24 * 60 * 60 * 1_000;

export const skillPairs = Array.from({ length: 25 }, (_, index) => {
  const first = Math.floor(index / 5) + 1;
  const second = (index % 5) + 1;
  return `${first}${second}`;
});

type SkillRole = "primary" | "secondary";

type SkillHeatmapPoint = {
  count: number;
  skills: string;
  x: number;
};

export type SkillPreview = {
  expertisePoints: SkillExpertiseChartPoint[];
  heatmap: SkillHeatmapPoint[];
  heatmapTotal: number;
  maxValue: number;
  role: SkillRole;
};

type SkillExpertiseChartPoint = {
  date: string;
  expertised: number;
  notExpertised: number;
};

type SkillExpertiseBucket = {
  bucketStartMs: number;
  expertisedCount: number;
  notExpertisedCount: number;
  sampleSize: number;
};

export function createSkillPreview(
  role: SkillRole,
  usage: CombatLabPreviewSkillUsage | undefined,
  rangeKey: CombatLabPreviewRangeKey
): SkillPreview {
  const counts = new Map(usage?.builds.map((build) => [build.skills, build.count]) ?? []);
  const heatmap = skillPairs.flatMap((rowPair) =>
    skillPairs.map((columnPair, x) => ({
      count: counts.get(`${columnPair}${rowPair}`) ?? 0,
      skills: `${columnPair}${rowPair}`,
      x,
    }))
  );
  const heatmapTotal = heatmap.reduce((sum, point) => sum + point.count, 0);

  return {
    expertisePoints: aggregateExpertisePoints(usage?.expertisePoints ?? [], rangeKey),
    heatmap,
    heatmapTotal,
    maxValue: Math.max(1, ...heatmap.map((point) => point.count)),
    role,
  };
}

function aggregateExpertisePoints(
  points: CombatLabPreviewSkillUsage["expertisePoints"],
  rangeKey: CombatLabPreviewRangeKey
): SkillExpertiseChartPoint[] {
  const bucketMs = (rangeKey === "1y" ? 14 : rangeKey === "6m" ? 7 : 1) * DAY_MS;
  const grouped = new Map<number, SkillExpertiseBucket>();

  for (const point of points) {
    const bucketStartMs = Math.floor(point.bucketStartMs / bucketMs) * bucketMs;
    const bucket = grouped.get(bucketStartMs) ?? {
      bucketStartMs,
      expertisedCount: 0,
      notExpertisedCount: 0,
      sampleSize: 0,
    };
    bucket.sampleSize += point.sampleSize;
    bucket.expertisedCount += point.expertisedCount;
    bucket.notExpertisedCount += point.notExpertisedCount;
    grouped.set(bucketStartMs, bucket);
  }

  return Array.from(grouped.values())
    .filter((point) => point.sampleSize > 0)
    .sort((left, right) => left.bucketStartMs - right.bucketStartMs)
    .map((point) => ({
      date: dateFormatter.format(point.bucketStartMs),
      expertised: percent(point.expertisedCount, point.sampleSize),
      notExpertised: percent(point.notExpertisedCount, point.sampleSize),
    }));
}

function percent(count: number, total: number) {
  return total > 0 ? (count / total) * 100 : 0;
}
