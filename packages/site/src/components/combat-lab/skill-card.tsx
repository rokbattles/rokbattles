import { CombatLabUsageTooltip } from "@/components/combat-lab/combat-lab-donut";
import { CombatLabEmptyState } from "@/components/combat-lab/combat-lab-empty-state";
import { Subheading } from "@/components/ui/heading";
import { type SkillPreview, skillPairs } from "@/lib/combat-lab/skill-preview";
import { SkillExpertiseChart } from "./skill-expertise-chart";

const decimalFormatter = new Intl.NumberFormat("en-US", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});
const integerFormatter = new Intl.NumberFormat("en-US", { maximumFractionDigits: 0 });

const axisTickIndexes = [0, 6, 12, 18, 24] as const;

export function SkillCard({
  commanderName,
  preview,
}: {
  commanderName: string;
  preview: SkillPreview;
}) {
  const accent = preview.role === "primary" ? "#2563eb" : "#7c3aed";
  const tooltipLabels = { count: "Count", usage: "Usage" };

  return (
    <article className="min-w-0 rounded-md border p-5 border-white/10 bg-zinc-900 sm:p-6">
      <Subheading level={3} className="!text-lg/7">
        Skills: {commanderName}
      </Subheading>
      <Subheading level={4} className="mt-3">
        Skills usage
      </Subheading>
      {preview.heatmapTotal === 0 ? (
        <CombatLabEmptyState className="mt-3" />
      ) : (
        <>
          <div className="mt-3 grid grid-cols-[auto_auto_minmax(0,1fr)] gap-x-2">
            <div className="col-start-3 text-center font-medium text-xs text-zinc-400">
              Skills 1 &amp; 2
            </div>
            <div className="col-start-3 mt-1.5 mb-1.5 grid grid-cols-5 font-medium text-[0.625rem]/4 tabular-nums text-zinc-400">
              {axisTickIndexes.map((index) => (
                <span className="text-center" key={index}>
                  {skillPairs[index]}
                </span>
              ))}
            </div>
            <div className="col-start-1 row-start-3 flex items-center [writing-mode:vertical-rl] rotate-180 justify-center font-medium text-xs text-zinc-400">
              Skills 3 &amp; 4
            </div>
            <div className="col-start-2 row-start-3 flex flex-col justify-between py-0.5 font-medium text-[0.625rem]/4 tabular-nums text-zinc-400">
              {axisTickIndexes.map((index) => (
                <span key={index}>{skillPairs[index]}</span>
              ))}
            </div>
            <div
              aria-label="Heatmap of four-skill level combinations from 1111 to 5555"
              className="col-start-3 row-start-3 grid aspect-square grid-cols-[repeat(25,minmax(0,1fr))] gap-px rounded-sm p-px shadow-inner bg-white/10"
              role="img"
            >
              {preview.heatmap.map((point) => (
                <HeatmapCell
                  accent={accent}
                  decimalFormatter={decimalFormatter}
                  integerFormatter={integerFormatter}
                  key={point.skills}
                  maxValue={preview.maxValue}
                  point={point}
                  tooltipLabels={tooltipLabels}
                  total={preview.heatmapTotal}
                />
              ))}
            </div>
          </div>
          <div className="mt-3 flex items-center justify-end gap-1.5 font-medium text-xs text-zinc-300">
            <span>Fewer</span>
            {[0.16, 0.32, 0.52, 0.72, 0.94].map((opacity) => (
              <span
                className="size-2.5 rounded-[2px]"
                key={opacity}
                style={{ backgroundColor: toRgba(accent, opacity) }}
              />
            ))}
            <span>More</span>
          </div>
          <SkillExpertiseChart
            accent={accent}
            points={preview.expertisePoints}
            decimalFormatter={decimalFormatter}
          />
        </>
      )}
    </article>
  );
}

function HeatmapCell({
  accent,
  decimalFormatter,
  integerFormatter,
  maxValue,
  point,
  tooltipLabels,
  total,
}: {
  accent: string;
  decimalFormatter: Intl.NumberFormat;
  integerFormatter: Intl.NumberFormat;
  maxValue: number;
  point: SkillPreview["heatmap"][number];
  tooltipLabels: { count: string; usage: string };
  total: number;
}) {
  const intensity =
    point.count === 0 ? 0.08 : 0.2 + 0.74 * (Math.log1p(point.count) / Math.log1p(maxValue));
  let horizontalPosition = "left-1/2 -translate-x-1/2";
  if (point.x < 5) horizontalPosition = "left-0";
  if (point.x > 19) horizontalPosition = "right-0";

  return (
    <div
      className="group/cell relative min-h-1 rounded-[1px] outline-none ring-inset hover:z-20 hover:ring-1 hover:ring-white/90"
      style={{ backgroundColor: toRgba(accent, intensity) }}
    >
      <div
        className={`pointer-events-none absolute bottom-full mb-1.5 hidden w-max group-hover/cell:block ${horizontalPosition}`}
      >
        <CombatLabUsageTooltip
          color={accent}
          count={point.count}
          decimalFormatter={decimalFormatter}
          integerFormatter={integerFormatter}
          labels={tooltipLabels}
          name={point.skills}
          total={total}
        />
      </div>
    </div>
  );
}

function toRgba(hex: string, opacity: number) {
  const red = Number.parseInt(hex.slice(1, 3), 16);
  const green = Number.parseInt(hex.slice(3, 5), 16);
  const blue = Number.parseInt(hex.slice(5, 7), 16);
  return `rgba(${red}, ${green}, ${blue}, ${opacity})`;
}
