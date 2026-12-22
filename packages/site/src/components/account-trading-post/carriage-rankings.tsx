import { ArrowDownLeft, ArrowUpRight } from "lucide-react";
import { LootIcon } from "@/components/account-loot/loot-icon";
import { Subheading } from "@/components/ui/heading";
import { Text } from "@/components/ui/text";
import type {
  CarriageActivity,
  CarriageCounterparty,
  CarriageResource,
} from "@/lib/types/carriage";
import {
  amountFor,
  counterpartyName,
  ResourceAmount,
  tradingResources,
} from "./carriage-resources";

function ResourceAmounts({ resources }: { resources: CarriageResource[] }) {
  return (
    <dl className="@container grid grid-cols-4 gap-x-2" aria-label="Resources">
      {tradingResources.map(({ type, name, spriteUrls }) => {
        const amount = amountFor(resources, type);

        return (
          <div key={type} className="min-w-0" title={name}>
            <dt className="sr-only">{name}</dt>
            <dd className="flex flex-col items-start gap-0.5 @md:flex-row @md:items-center @md:gap-2">
              <LootIcon spriteUrls={spriteUrls} className="h-5 w-5" />
              <span
                className={`min-w-0 font-medium text-xs wrap-anywhere @md:text-sm ${amount === 0 ? "text-zinc-400" : "text-zinc-100"}`}
              >
                <ResourceAmount amount={amount} />
              </span>
            </dd>
          </div>
        );
      })}
    </dl>
  );
}

function CounterpartyRanking({
  direction,
  entries,
}: {
  direction: CarriageActivity["direction"];
  entries: CarriageCounterparty[];
}) {
  const inbound = direction === "received";
  const Icon = inbound ? ArrowDownLeft : ArrowUpRight;

  return (
    <section className="min-w-0 rounded-md border border-zinc-800">
      <div className="flex items-center gap-2 border-b border-zinc-800 px-4 py-3">
        <Icon
          aria-hidden="true"
          className={inbound ? "size-4 text-emerald-400" : "size-4 text-sky-400"}
        />
        <Subheading>{inbound ? "Top senders" : "Top recipients"}</Subheading>
      </div>
      {entries.length === 0 ? (
        <Text className="px-4 py-3">
          {inbound ? "No incoming transfers yet." : "No outgoing transfers yet."}
        </Text>
      ) : (
        <ul className="divide-y divide-white/5 text-sm">
          {entries.map((entry) => (
            <li key={entry.governorId} className="space-y-1 px-4 py-2.5">
              <span className="block font-medium text-white break-words">
                {counterpartyName(entry)}
              </span>
              <ResourceAmounts resources={entry.resources} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

export function CarriageRankings({
  received,
  sent,
}: {
  received: CarriageCounterparty[];
  sent: CarriageCounterparty[];
}) {
  return (
    <div className="grid gap-4 md:grid-cols-2">
      <CounterpartyRanking direction="received" entries={received} />
      <CounterpartyRanking direction="sent" entries={sent} />
    </div>
  );
}
