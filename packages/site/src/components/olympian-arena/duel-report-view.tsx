"use client";

import { use, useEffect, useRef, useState } from "react";
import { DuelEmptyState } from "@/components/olympian-arena/duel-empty-state";
import { DuelErrorState } from "@/components/olympian-arena/duel-error-state";
import { DuelLoadingState } from "@/components/olympian-arena/duel-loading-state";
import DuelReportEntryCard from "@/components/olympian-arena/duel-report-entry-card";
import { Button } from "@/components/ui/button";
import { Divider } from "@/components/ui/divider";
import { Heading } from "@/components/ui/heading";
import { useCopyToClipboard } from "@/hooks/use-copy-to-clipboard";
import { useOlympianArenaDuel } from "@/hooks/use-olympian-arena-duel";
import { GovernorContext } from "@/providers/governor-context";

export type DuelReportViewProps = {
  duelId: string;
  governorId?: number;
};

export function AccountDuelReportView({ duelId }: { duelId: string }) {
  const governorId = use(GovernorContext)?.activeGovernor?.governorId;
  return governorId == null ? null : (
    <DuelReportView key={governorId} duelId={duelId} governorId={governorId} />
  );
}

export default function DuelReportView({ duelId, governorId }: DuelReportViewProps) {
  const normalizedId = duelId?.trim() ?? "";
  const parsedId = Number(normalizedId);
  const duelIdValue = Number.isFinite(parsedId) ? parsedId : null;
  const hasValidId = duelIdValue != null;

  const { data, loading, error } = useOlympianArenaDuel(duelIdValue, governorId);
  const [copiedText, copy] = useCopyToClipboard();
  const [isCopied, setIsCopied] = useState(false);
  const resetTimerRef = useRef<number>(null);

  useEffect(() => {
    return () => {
      if (resetTimerRef.current) {
        clearTimeout(resetTimerRef.current);
      }
    };
  }, []);

  const entries = data?.items ?? [];

  function handleShare() {
    if (!duelIdValue) {
      return;
    }

    copy(`https://rokbattles.com/olympian-arena/${duelIdValue}`)
      .then(() => console.log("Duel report copied to clipboard", copiedText))
      .then(() => {
        setIsCopied(true);
        if (resetTimerRef.current) {
          clearTimeout(resetTimerRef.current);
        }
        resetTimerRef.current = window.setTimeout(() => setIsCopied(false), 2000);
      })
      .catch((err) => console.error("Failed to copy duel report to clipboard", err));
  }

  return (
    <section className="space-y-8">
      <div className="flex items-end justify-between gap-4">
        <Heading>Duel Report</Heading>
        <Button
          className="-my-0.5"
          disabled={isCopied || !hasValidId || (governorId != null && entries.length === 0)}
          onClick={handleShare}
        >
          {isCopied ? "Copied" : "Share"}
        </Button>
      </div>
      <Divider />
      {!hasValidId || error ? (
        <DuelErrorState message={error ?? "We could not load this duel."} />
      ) : loading ? (
        <DuelLoadingState />
      ) : entries.length === 0 ? (
        <DuelEmptyState />
      ) : (
        <div className="space-y-12">
          {entries.map((entry, index) => (
            <div key={entry.metadata.mailId || `${duelIdValue ?? "duel"}-${index}`}>
              <DuelReportEntryCard entry={entry} />
              {index < entries.length - 1 ? <Divider className="my-8" /> : null}
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
