import {
  CartesianGrid,
  Line,
  LineChart,
  Tooltip as RechartsTooltip,
  ResponsiveContainer,
  type TooltipContentProps,
  XAxis,
  YAxis,
} from "recharts";
import { CombatLabEmptyState } from "@/components/combat-lab/combat-lab-empty-state";
import { Subheading } from "@/components/ui/heading";
import type { SkillPreview } from "@/lib/combat-lab/skill-preview";

export function SkillExpertiseChart({
  accent,
  points,
  decimalFormatter,
}: {
  accent: string;
  points: SkillPreview["expertisePoints"];
  decimalFormatter: Intl.NumberFormat;
}) {
  return (
    <div className="mt-7">
      <Subheading level={4}>Expertise status</Subheading>
      <div className="mt-3 flex flex-wrap gap-x-4 gap-y-2 text-xs font-medium">
        <ChartLegend color={accent} label="Expertised" />
        <ChartLegend color="#a1a1aa" label="Not expertised" />
      </div>
      {points.length === 0 ? (
        <CombatLabEmptyState className="mt-4 min-h-64" />
      ) : (
        <div className="mt-4 h-72">
          <ResponsiveContainer minWidth={0}>
            <LineChart data={points} margin={{ top: 4, right: 4, bottom: 4, left: 4 }}>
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
                tickFormatter={(value) => `${Number(value)}%`}
                tickLine={false}
                width={42}
              />
              <RechartsTooltip
                content={(props) => (
                  <ExpertiseTooltip
                    {...props}
                    decimalFormatter={decimalFormatter}
                    labels={{
                      expertised: "Expertised",
                      notExpertised: "Not expertised",
                    }}
                  />
                )}
              />
              <Line
                dataKey="expertised"
                dot={false}
                isAnimationActive={false}
                stroke={accent}
                strokeWidth={2.5}
                type="monotone"
              />
              <Line
                dataKey="notExpertised"
                dot={false}
                isAnimationActive={false}
                stroke="#a1a1aa"
                strokeWidth={2.25}
                type="monotone"
              />
            </LineChart>
          </ResponsiveContainer>
        </div>
      )}
    </div>
  );
}

function ChartLegend({ color, label }: { color: string; label: string }) {
  return (
    <span className="inline-flex items-center gap-1.5 text-zinc-300">
      <span className="size-2 rounded-full" style={{ backgroundColor: color }} />
      {label}
    </span>
  );
}

function ExpertiseTooltip({
  active,
  decimalFormatter,
  label,
  labels,
  payload,
}: TooltipContentProps & {
  decimalFormatter: Intl.NumberFormat;
  labels: {
    expertised: string;
    notExpertised: string;
  };
}) {
  const point = payload[0]?.payload as SkillPreview["expertisePoints"][number] | undefined;
  if (!(active && point)) return null;

  const statuses = [
    {
      color: payload.find((entry) => entry.dataKey === "expertised")?.color ?? "#2563eb",
      name: labels.expertised,
      usage: point.expertised,
    },
    {
      color: payload.find((entry) => entry.dataKey === "notExpertised")?.color ?? "#a1a1aa",
      name: labels.notExpertised,
      usage: point.notExpertised,
    },
  ];

  return (
    <div
      className="min-w-44 rounded-md border px-3 py-2 text-xs border-white/10 bg-zinc-900 text-white"
      data-chart-tooltip=""
    >
      <div className="mb-2 text-zinc-400">{label}</div>
      <div className="space-y-1">
        {statuses.map((status) => (
          <div className="flex items-center justify-between gap-4" key={status.name}>
            <span className="inline-flex items-center gap-1.5">
              <span className="size-2 rounded-full" style={{ backgroundColor: status.color }} />
              {status.name}
            </span>
            <span className="font-medium tabular-nums">
              {decimalFormatter.format(status.usage)}%
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}
