import type { TooltipContentProps } from "recharts";

export function ChartTooltip({
  active,
  formatName,
  formatValue,
  label,
  payload,
}: TooltipContentProps & {
  formatName: (dataKey: unknown) => string;
  formatValue: (value: number) => string;
}) {
  if (!(active && payload.length > 0)) {
    return null;
  }

  return (
    <div
      className="min-w-32 rounded-md border px-3 py-2 text-xs border-white/10 bg-zinc-900 text-white"
      data-chart-tooltip=""
    >
      <div className="mb-1.5 text-zinc-400">{label}</div>
      <div className="space-y-1">
        {payload.map((entry) => (
          <div
            key={`${entry.graphicalItemId}-${String(entry.dataKey)}`}
            className="flex items-center justify-between gap-4"
          >
            <span className="inline-flex items-center gap-1.5">
              <span
                className="size-2 rounded-full"
                style={{ backgroundColor: entry.color ?? entry.stroke }}
              />
              {formatName(entry.dataKey)}
            </span>
            <span className="font-medium tabular-nums">{formatValue(Number(entry.value))}</span>
          </div>
        ))}
      </div>
    </div>
  );
}
