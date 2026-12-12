"use client";

import { Button } from "@/components/ui/button";
import { TableCell, TableRow } from "@/components/ui/table";

export default function ReportsErrorRow({
  colSpan,
  error,
  retry,
}: {
  colSpan: number;
  error: string;
  retry?: () => void;
}) {
  return (
    <TableRow>
      <TableCell colSpan={colSpan} className="whitespace-normal" role="status" aria-live="polite">
        {error}
        {retry && (
          <Button plain type="button" className="ml-2" onClick={retry}>
            Retry
          </Button>
        )}
      </TableCell>
    </TableRow>
  );
}
