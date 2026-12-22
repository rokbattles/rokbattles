import { LootIcon } from "@/components/account-loot/loot-icon";
import { Badge } from "@/components/ui/badge";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import type { CarriageActivity } from "@/lib/types/carriage";
import {
  amountFor,
  counterpartyName,
  ResourceAmount,
  tradingResources,
} from "./carriage-resources";

const taxFormatter = new Intl.NumberFormat("en-US", {
  style: "percent",
  maximumFractionDigits: 1,
});

const dateFormatter = new Intl.DateTimeFormat("en-US", {
  month: "2-digit",
  day: "2-digit",
  timeZone: "UTC",
});
const timeFormatter = new Intl.DateTimeFormat("en-US", {
  hour: "2-digit",
  minute: "2-digit",
  hourCycle: "h23",
  timeZone: "UTC",
});

function TransferTime({ millis }: { millis: number }) {
  return (
    <time dateTime={new Date(millis).toISOString()}>
      {`${dateFormatter.format(millis)} at ${timeFormatter.format(millis)} UTC`}
    </time>
  );
}

function formatReportedTax(tax: CarriageActivity["tax"]) {
  if (!tax) {
    return;
  }

  const min = taxFormatter.format(tax.min);
  const max = taxFormatter.format(tax.max);

  return min === max ? min : `${min.replace("%", "")}-${max}`;
}

function CarriageActivityRow({ entry }: { entry: CarriageActivity }) {
  const inbound = entry.direction === "received";
  const spansMinutes = Math.floor(entry.oldestAt / 60_000) !== Math.floor(entry.newestAt / 60_000);
  const tax = formatReportedTax(entry.tax);

  return (
    <TableRow>
      <TableCell className="whitespace-normal">
        <div className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
          <span className="font-medium text-white wrap-anywhere">{counterpartyName(entry)}</span>
          <Badge color={inbound ? "emerald" : "sky"}>{inbound ? "Received" : "Sent"}</Badge>
        </div>
        <div className="mt-1 text-xs text-zinc-400">
          {spansMinutes ? (
            <>
              <TransferTime millis={entry.oldestAt} />
              {" – "}
            </>
          ) : null}
          <TransferTime millis={entry.newestAt} />
          {entry.reportCount > 1 ? ` · Consolidated ${entry.reportCount} reports` : null}
          {tax ? ` · ${tax} Tax` : null}
        </div>
      </TableCell>
      {tradingResources.map(({ type }) => (
        <TableCell key={type}>
          <ResourceAmount amount={amountFor(entry.resources, type)} />
        </TableCell>
      ))}
    </TableRow>
  );
}

export function CarriageActivityTable({ activity }: { activity: CarriageActivity[] }) {
  return (
    <Table
      role="region"
      aria-label="Transfer log table"
      tabIndex={0}
      className="[&_table]:w-full [&_table]:min-w-[48rem] [&_table]:table-fixed"
    >
      <caption className="sr-only">Transfer log</caption>
      <colgroup>
        <col />
        {tradingResources.map(({ type }) => (
          <col key={type} className="w-28" />
        ))}
      </colgroup>
      <TableHead>
        <TableRow>
          <TableHeader scope="col">Transfer</TableHeader>
          {tradingResources.map(({ type, name, spriteUrls }) => (
            <TableHeader key={type} scope="col">
              <span className="flex items-center gap-2">
                <LootIcon spriteUrls={spriteUrls} className="h-7 w-7" />
                {name}
              </span>
            </TableHeader>
          ))}
        </TableRow>
      </TableHead>
      <TableBody>
        {activity.map((entry) => (
          <CarriageActivityRow key={entry.id} entry={entry} />
        ))}
      </TableBody>
    </Table>
  );
}
