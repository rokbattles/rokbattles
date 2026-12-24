"use client";

import { useMemo } from "react";
import {
  CartesianGrid,
  Line,
  LineChart,
  Tooltip as RechartsTooltip,
  ResponsiveContainer,
  XAxis,
  YAxis,
} from "recharts";
import { CombatLabEmptyState } from "@/components/combat-lab/combat-lab-empty-state";
import { Subheading } from "@/components/ui/heading";
import { getFormationName } from "@/hooks/use-formation-name";
import type {
  CombatLabPreviewFormationUsagePoint,
  CombatLabPreviewRangeKey,
} from "@/lib/combat-lab/preview-types";
import { ChartTooltip } from "./chart-tooltip";
import {
  DAY_MS,
  dateFormatter,
  decimalFormatter,
  numberOrZero,
  trendBucketDays,
} from "./chart-values";

const formationColors = [
  "#0891b2",
  "#2563eb",
  "#7c3aed",
  "#e11d48",
  "#059669",
  "#d97706",
  "#9333ea",
  "#db2777",
  "#65a30d",
  "#ea580c",
  "#4f46e5",
  "#0d9488",
  "#ca8a04",
  "#c026d3",
  "#0284c7",
  "#16a34a",
] as const;

export function CombatLabFormationChart({
  points,
  rangeKey,
}: {
  points: CombatLabPreviewFormationUsagePoint[];
  rangeKey: CombatLabPreviewRangeKey;
}) {
  const { chartData, series } = useMemo(
    () => aggregateFormationUsage(points, rangeKey, (id) => `Formation ${id.toString()}`),
    [points, rangeKey]
  );
  const seriesByKey = useMemo(
    () => new Map(series.map((formation) => [formation.dataKey, formation.name])),
    [series]
  );

  if (chartData.length === 0 || series.length === 0) {
    return (
      <article className="min-w-0 rounded-md border p-5 xl:col-span-2 border-white/10 bg-zinc-900 sm:p-6">
        <Subheading level={3} className="!text-lg/7">
          Formation
        </Subheading>
        <Subheading level={4} className="mt-3">
          Formation usage
        </Subheading>
        <CombatLabEmptyState className="mt-3 min-h-72 sm:min-h-80" />
      </article>
    );
  }

  return (
    <article className="min-w-0 rounded-md border p-5 xl:col-span-2 border-white/10 bg-zinc-900 sm:p-6">
      <Subheading level={3} className="!text-lg/7">
        Formation
      </Subheading>
      <div className="mt-3">
        <Subheading level={4}>Formation usage</Subheading>
        <div className="mt-3 flex flex-wrap gap-x-4 gap-y-2 text-xs font-medium">
          {series.map((formation) => (
            <span key={formation.id} className="inline-flex items-center gap-1.5 text-zinc-300">
              <span className="size-2 rounded-full" style={{ backgroundColor: formation.color }} />
              {formation.name}
            </span>
          ))}
        </div>
        <div className="mt-2 h-80 sm:h-96">
          <ResponsiveContainer minWidth={0}>
            <LineChart data={chartData} margin={{ top: 4, right: 4, bottom: 4, left: 4 }}>
              <CartesianGrid
                stroke="rgba(113,113,122,.18)"
                strokeDasharray="3 5"
                vertical={false}
              />
              <XAxis
                axisLine={false}
                dataKey="date"
                minTickGap={42}
                tick={{ fill: "#71717a", fontSize: 11 }}
                tickLine={false}
              />
              <YAxis
                axisLine={false}
                domain={[0, 100]}
                tick={{ fill: "#71717a", fontSize: 11 }}
                tickFormatter={(value) => `${Number(value).toFixed(0)}%`}
                tickLine={false}
                width={46}
              />
              <RechartsTooltip
                content={(props) => (
                  <ChartTooltip
                    {...props}
                    formatName={(dataKey) =>
                      seriesByKey.get(String(dataKey)) ?? "Unknown formation"
                    }
                    formatValue={(value) => `${decimalFormatter.format(value)}%`}
                  />
                )}
              />
              {series.map((formation) => (
                <Line
                  key={formation.id}
                  dataKey={formation.dataKey}
                  dot={false}
                  isAnimationActive={false}
                  name={formation.name}
                  stroke={formation.color}
                  strokeWidth={formation.id === 2 ? 2.75 : 1.75}
                  type="monotone"
                />
              ))}
            </LineChart>
          </ResponsiveContainer>
        </div>
      </div>
    </article>
  );
}

type FormationChartSeries = {
  id: number;
  dataKey: string;
  name: string;
  color: string;
};

type FormationChartBucket = {
  bucketStartMs: number;
  sampleSize: number;
  counts: Map<number, number>;
};

type FormationChartData = Record<string, number | string> & {
  bucketStartMs: number;
  date: string;
};

function aggregateFormationUsage(
  points: CombatLabPreviewFormationUsagePoint[],
  rangeKey: CombatLabPreviewRangeKey,
  fallbackName: (id: number) => string
): { chartData: FormationChartData[]; series: FormationChartSeries[] } {
  const bucketMs = trendBucketDays(rangeKey) * DAY_MS;
  const grouped = new Map<number, FormationChartBucket>();
  const totals = new Map<number, number>();

  for (const point of points) {
    const bucketStartMs = Math.floor(point.bucketStartMs / bucketMs) * bucketMs;
    const bucket = grouped.get(bucketStartMs) ?? {
      bucketStartMs,
      sampleSize: 0,
      counts: new Map<number, number>(),
    };
    bucket.sampleSize += numberOrZero(point.sampleSize);
    for (const formation of Array.isArray(point.formations) ? point.formations : []) {
      const count = numberOrZero(formation.count);
      bucket.counts.set(formation.id, (bucket.counts.get(formation.id) ?? 0) + count);
      totals.set(formation.id, (totals.get(formation.id) ?? 0) + count);
    }
    grouped.set(bucketStartMs, bucket);
  }

  const series = Array.from(totals)
    .sort((left, right) => right[1] - left[1] || left[0] - right[0])
    .map(([id]) => ({
      id,
      dataKey: `formation-${id}`,
      name: getFormationName(id) ?? fallbackName(id),
      color: formationColors[(id - 1) % formationColors.length],
    }));
  const chartData = Array.from(grouped.values())
    .sort((left, right) => left.bucketStartMs - right.bucketStartMs)
    .map((bucket) => {
      const row: FormationChartData = {
        bucketStartMs: bucket.bucketStartMs,
        date: dateFormatter.format(bucket.bucketStartMs),
      };
      for (const formation of series) {
        row[formation.dataKey] =
          bucket.sampleSize > 0
            ? ((bucket.counts.get(formation.id) ?? 0) / bucket.sampleSize) * 100
            : 0;
      }
      return row;
    });

  return { chartData, series };
}
