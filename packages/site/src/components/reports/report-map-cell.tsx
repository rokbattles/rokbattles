"use client";

import { cn } from "cn";

import type { CSSProperties } from "react";
import { Link } from "@/components/ui/link";
import { TableCell } from "@/components/ui/table";
import { formatUtcDateTime } from "@/lib/datetime";

type ReportMapCellProps = {
  mapcode: string | null | undefined;
  banner: string | null | undefined;
  href: string;
  time: number;
};

export default function ReportMapCell({
  mapcode: code,
  banner: image,
  href,
  time,
}: ReportMapCellProps) {
  const mapcode = code || "Unknown";
  const banner = mapcode === "Unknown" ? null : image;

  return (
    <TableCell
      className={cn(
        "w-1/8 tabular-nums",
        banner &&
          "before:content-[''] before:absolute before:inset-y-0 before:left-0 before:-z-10 before:w-96 before:pointer-events-none before:bg-[image:var(--kvk-banner)] before:bg-left before:bg-cover before:bg-no-repeat before:opacity-45 before:mask-[linear-gradient(to_right,black,transparent)]"
      )}
      style={banner ? ({ "--kvk-banner": `url("${banner}")` } as CSSProperties) : undefined}
    >
      {mapcode}
      {/* One link spans the row. Avoid prefetching detail pages on every filter change. */}
      <Link
        href={href}
        prefetch={false}
        aria-label={`View battle report on ${code || "unknown map"}, ${formatUtcDateTime(time)}`}
        className="absolute inset-0 z-10 focus:outline-hidden focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-blue-500"
      />
    </TableCell>
  );
}
