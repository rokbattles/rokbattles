"use client";

import { Tabs } from "@base-ui/react/tabs";
import { memo, useId } from "react";
import {
  Bar,
  BarChart,
  CartesianGrid,
  Line,
  LineChart,
  ReferenceDot,
  ReferenceLine,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { ReportRgiSummary } from "@/components/report/report-rgi-summary";
import { Badge } from "@/components/ui/badge";
import { Subheading } from "@/components/ui/heading";
import { compact, elapsedTime, endTime, integer, percent, pointTime } from "@/lib/report/rgi";
import type { BattleRgi } from "@/lib/types/battle";

const signed = new Intl.NumberFormat("en-US", {
  maximumFractionDigits: 0,
  signDisplay: "exceptZero",
});
const recordedColor = "#7dd3fc";
const estimateColor = "#fcd34d";

const metrics = [
  {
    key: "changes",
    label: "Combat performance",
    shortLabel: "Combat",
    question: "Did troop strength hold up as expected?",
    series: [
      { key: "actual", label: "Recorded change", color: recordedColor, dashed: false },
      { key: "expected", label: "Expected change", color: estimateColor, dashed: true },
    ],
    format: signed,
  },
  {
    key: "replacement",
    label: "Reinforcement coverage",
    shortLabel: "Coverage",
    question: "Did reinforcements keep up?",
    series: [
      { key: "arrivalsPerMinute", label: "Arrivals/min", color: recordedColor, dashed: false },
      {
        key: "expectedPerMinute",
        label: "Estimated need/min",
        color: estimateColor,
        dashed: false,
      },
    ],
    format: integer,
  },
  {
    key: "risk",
    label: "Critical strength risk",
    shortLabel: "Risk",
    question: "When was troop strength most at risk?",
    series: [
      { key: "probability", label: "Risk within 60 seconds", color: estimateColor, dashed: false },
    ],
    format: percent,
  },
] as const;

type Metric = (typeof metrics)[number];
type ReplayPoint = BattleRgi[Metric["key"]][number];

function explanation(metric: Metric, replay: BattleRgi) {
  if (metric.key === "changes") {
    const meaning = "Net troop change includes reinforcements and departures.";
    return replay.changes.length === 1
      ? `${meaning} ${replay.model} estimates the change under similar battle conditions.`
      : `${meaning} When the blue line is above the dashed estimate, more troops remained than expected. Below it, fewer remained.`;
  }
  if (metric.key === "replacement") {
    return `${replay.model} estimates the rate needed to maintain troop strength under the recorded pressure. Coverage below 100% means reinforcements arrived more slowly than that estimate.`;
  }
  const threshold = Math.floor(replay.openingTroops / 4);
  const outcome = !replay.analysis
    ? ""
    : replay.analysis.lowestStrength.troops <= threshold
      ? "This report recorded a count at or below that level."
      : "Every recorded count stayed above that level.";
  return `At each point, ${replay.model} estimated the chance of dropping to ${integer.format(threshold)} troops or fewer (25% of opening strength) within the next 60 seconds. ${outcome}`;
}

export const ReportRgiTimeline = memo(function ReportRgiTimeline({
  replay,
}: {
  replay: BattleRgi;
}) {
  const headingId = useId();
  const available = metrics.filter((metric) => replay[metric.key].length > 0);
  if (!available.length) return null;

  return (
    <section className="min-w-0 space-y-4" aria-labelledby={headingId}>
      <header className="flex flex-wrap items-center gap-x-2 gap-y-1">
        <Subheading id={headingId}>Rally/Garrison Intelligence</Subheading>
        <Badge color="sky">{replay.model}</Badge>
      </header>
      <ReportRgiSummary replay={replay} />
      <Tabs.Root
        defaultValue={available[0].key}
        className="min-w-0 rounded-md border border-white/10"
      >
        <Tabs.List aria-label="Battle analysis" className="grid auto-cols-fr grid-flow-col">
          {available.map(({ key, label, shortLabel }) => (
            <Tabs.Tab
              key={key}
              value={key}
              aria-label={label}
              className="min-w-0 border-b-2 border-transparent px-1 py-3 text-xs font-medium text-zinc-400 transition-colors hover:text-white focus-visible:outline-2 focus-visible:outline-inset focus-visible:outline-blue-500 data-active:border-sky-300 data-active:bg-white/5 data-active:text-white sm:text-sm"
            >
              <span className="hidden sm:inline">{label}</span>
              <span className="sm:hidden">{shortLabel}</span>
            </Tabs.Tab>
          ))}
        </Tabs.List>
        {available.map((metric) => (
          <Tabs.Panel
            key={metric.key}
            value={metric.key}
            className="min-w-0 space-y-4 bg-white/5 p-3 sm:p-4"
          >
            <div className="space-y-1">
              <Subheading level={3}>{metric.question}</Subheading>
              <p className="text-sm/5 text-zinc-300">{explanation(metric, replay)}</p>
            </div>
            <ReplayChart metric={metric} replay={replay} />
          </Tabs.Panel>
        ))}
      </Tabs.Root>
    </section>
  );
});

function pointMeaning(point: ReplayPoint, opening: number) {
  if ("actual" in point) {
    const delta = point.actual - point.expected;
    if (!delta) return "Troop change matched the estimate.";
    return `${integer.format(Math.abs(delta))} ${delta > 0 ? "more" : "fewer"} troops than expected`;
  }
  if ("expectedPerMinute" in point) {
    if (!point.expectedPerMinute) return "No replacements estimated for this interval.";
    return `${percent.format(point.arrivalsPerMinute / point.expectedPerMinute)} of estimated need covered`;
  }
  return `Chance of reaching ${compact.format(Math.floor(opening / 4))} troops or fewer within 60 seconds`;
}

function PointDetails({
  point,
  metric,
  opening,
}: {
  point: ReplayPoint;
  metric: Metric;
  opening: number;
}) {
  return (
    <div className="space-y-2 text-xs/5 text-zinc-300">
      <p className="font-medium tabular-nums text-white">{pointTime(point)}</p>
      <dl>
        {metric.series.map(({ key, label, color }) => (
          <div key={key} className="flex flex-wrap items-baseline justify-between gap-x-3">
            <dt>{label}</dt>
            <dd className="font-semibold tabular-nums" style={{ color }}>
              {metric.format.format(point[key])}
            </dd>
          </div>
        ))}
      </dl>
      <p className="border-t border-white/10 pt-2">{pointMeaning(point, opening)}</p>
    </div>
  );
}

function ReplayChart({ metric, replay }: { metric: Metric; replay: BattleRgi }) {
  const data: readonly ReplayPoint[] = replay[metric.key];
  if (data.length === 1) {
    return <PointDetails point={data[0]} metric={metric} opening={replay.openingTroops} />;
  }

  const risk = metric.key === "risk";
  const peak = risk && replay.analysis?.peakRisk;
  const change = metric.key === "changes" && replay.analysis?.notableChange;
  const coverage = metric.key === "replacement";
  const Chart = coverage ? BarChart : LineChart;
  const tick = { fontSize: 11, fill: "#a1a1aa" };
  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-zinc-300">
        <ul aria-label="Chart legend" className="flex flex-wrap gap-x-4 gap-y-1">
          {metric.series.map(({ key, color, dashed, label }) => (
            <li key={key} className="flex items-center gap-2">
              <span
                aria-hidden="true"
                className={coverage ? "size-2.5 rounded-xs" : "w-5 border-t-2"}
                style={
                  coverage
                    ? { backgroundColor: color }
                    : { borderColor: color, borderStyle: dashed ? "dashed" : "solid" }
                }
              />
              {label}
            </li>
          ))}
        </ul>
        <span className="text-zinc-400">
          {coverage ? "Window start" : "Time since first count"} (m:ss)
        </span>
      </div>
      <div className="h-48 min-w-0 sm:h-56" role="group" aria-label={metric.label}>
        <ResponsiveContainer>
          <Chart
            data={data}
            barGap={data.length > 8 ? 0 : 3}
            barCategoryGap="15%"
            accessibilityLayer
            aria-label={`${metric.label} over time. Use the left and right arrow keys to inspect values.`}
            margin={{ top: 8, right: 16, left: 0, bottom: 0 }}
          >
            <CartesianGrid vertical={false} stroke="#ffffff" strokeOpacity={0.08} />
            <XAxis
              dataKey="elapsed"
              type={coverage ? "category" : "number"}
              domain={coverage ? undefined : [0, Math.max(1, endTime(replay))]}
              tickFormatter={elapsedTime}
              allowDecimals={false}
              tick={tick}
              tickLine={false}
              axisLine={false}
              minTickGap={coverage ? 10 : 24}
              tickMargin={10}
            />
            <YAxis
              domain={risk ? [0, 1] : [coverage ? 0 : "auto", "auto"]}
              tickFormatter={(value) => (risk ? percent : compact).format(value)}
              tick={tick}
              width={50}
              axisLine={false}
              tickLine={false}
            />
            {metric.key === "changes" ? (
              <ReferenceLine y={0} stroke="#71717a" ifOverflow="extendDomain" />
            ) : null}
            <Tooltip
              cursor={
                coverage ? { fill: "#ffffff0a" } : { stroke: "#a1a1aa", strokeDasharray: "3 3" }
              }
              content={({ active, payload }) =>
                active && payload[0] ? (
                  <div className="w-56 max-w-[58vw] rounded-md border border-white/10 bg-zinc-900 p-3 shadow-lg">
                    <PointDetails
                      point={payload[0].payload}
                      metric={metric}
                      opening={replay.openingTroops}
                    />
                  </div>
                ) : null
              }
              isAnimationActive={false}
            />
            {metric.series.map(({ key, label, color, dashed }) =>
              coverage ? (
                <Bar
                  key={key}
                  dataKey={key}
                  name={label}
                  fill={color}
                  maxBarSize={48}
                  radius={[3, 3, 0, 0]}
                  isAnimationActive={false}
                />
              ) : (
                <Line
                  key={key}
                  dataKey={key}
                  name={label}
                  stroke={color}
                  strokeWidth={2}
                  strokeDasharray={dashed ? "5 3" : undefined}
                  dot={data.length <= 24 ? { r: 3, fill: color, strokeWidth: 0 } : false}
                  activeDot={{ r: 4 }}
                  isAnimationActive={false}
                />
              )
            )}
            {peak && (
              <ReferenceDot
                x={peak.elapsed}
                y={peak.probability}
                fill={estimateColor}
                stroke="white"
                r={5}
              />
            )}
            {change && (
              <ReferenceDot
                x={change.elapsed}
                y={change.actual}
                fill={recordedColor}
                stroke="white"
                r={5}
              />
            )}
          </Chart>
        </ResponsiveContainer>
      </div>
    </>
  );
}
