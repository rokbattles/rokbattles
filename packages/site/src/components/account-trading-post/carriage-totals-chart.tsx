import { LootIcon } from "@/components/account-loot/loot-icon";
import { Subheading } from "@/components/ui/heading";
import type { CarriageResource } from "@/lib/types/carriage";
import { amountFor, ResourceAmount, tradingResources } from "./carriage-resources";

const transferSeries = [
  { key: "received", label: "Received", color: "bg-emerald-400" },
  { key: "sent", label: "Sent", color: "bg-sky-400" },
] as const;

export function CarriageTotalsChart({
  received,
  sent,
}: {
  received: CarriageResource[];
  sent: CarriageResource[];
}) {
  const points = tradingResources.map((resource) => ({
    ...resource,
    received: amountFor(received, resource.type),
    sent: amountFor(sent, resource.type),
  }));

  const scale = Math.max(1, ...points.map((point) => Math.max(point.received, point.sent)));

  return (
    <section className="space-y-4" aria-labelledby="carriage-totals-title">
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
        <Subheading id="carriage-totals-title">Resources transferred</Subheading>
        <ul className="flex gap-4 text-xs text-zinc-300" aria-label="Transfer directions">
          {transferSeries.map(({ key, label, color }) => (
            <li key={key} className="flex items-center gap-1.5">
              <span aria-hidden="true" className={`size-2 rounded-sm ${color}`} />
              {label}
            </li>
          ))}
        </ul>
      </div>
      <dl className="divide-y divide-white/5 border-y border-white/10">
        {points.map((point) => (
          <div
            key={point.type}
            className="grid grid-cols-[5rem_minmax(0,1fr)] items-center gap-2 py-2.5 sm:grid-cols-[7rem_minmax(0,1fr)]"
          >
            <dt className="row-span-2 flex items-center gap-1.5 text-sm font-medium text-white">
              <LootIcon spriteUrls={point.spriteUrls} className="h-6 w-6" />
              {point.name}
            </dt>
            {transferSeries.map(({ key, label, color }, index) => (
              <dd
                key={key}
                className={`col-start-2 grid grid-cols-[minmax(0,1fr)_5rem] items-center gap-3 ${index === 0 ? "row-start-1" : "row-start-2"}`}
              >
                <span aria-hidden="true" className="h-2 rounded-sm bg-white/5">
                  <span
                    className={`block h-full rounded-sm ${color}`}
                    style={{ width: `${(point[key] / scale) * 100}%` }}
                  />
                </span>
                <span className="relative text-right text-xs font-medium text-zinc-200 sm:text-sm">
                  <span className="sr-only">{label}: </span>
                  <ResourceAmount amount={point[key]} />
                </span>
              </dd>
            ))}
          </div>
        ))}
      </dl>
    </section>
  );
}
