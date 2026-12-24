import { Subheading } from "@/components/ui/heading";
import { formatUtcDateTime } from "@/lib/datetime";
import { duelRounds } from "@/lib/olympian-arena/rounds";
import type { DuelBattle2DetailItem } from "@/lib/types/duelbattle2";

const points = new Intl.NumberFormat("en-US", { signDisplay: "exceptZero" });

export function DuelRoundIndex({ entries }: { entries: DuelBattle2DetailItem[] }) {
  const { rounds, senderWins, opponentWins, unresolved } = duelRounds(entries);

  return (
    <nav aria-labelledby="rounds-heading" className="space-y-2 text-sm">
      <Subheading id="rounds-heading">Reported rounds</Subheading>
      <p className="font-medium tabular-nums">
        Sender wins {senderWins} · Opponent wins {opponentWins}
        {unresolved > 0 ? ` · Unresolved ${unresolved}` : null}
      </p>
      <p className="text-zinc-400">
        Select a round to see its report. The margin shows sender kill points minus opponent kill
        points. Win flags determine the outcome.
      </p>
      <ol className="divide-y divide-white/5">
        {rounds.map(({ outcome, margin }, index) => (
          <li key={entries[index].metadata.mailId}>
            <a
              href={`#duel-round-${index + 1}`}
              className="grid grid-cols-[1fr_auto] items-center gap-x-2 rounded-md px-2 py-2 tabular-nums hover:bg-white/5 focus-visible:outline-2 focus-visible:outline-blue-400 sm:grid-cols-[6rem_1fr_1fr_auto]"
            >
              <span className="font-medium text-blue-300 underline underline-offset-4">
                Round {index + 1}
              </span>
              <span className="text-xs text-zinc-400 max-sm:col-start-1 max-sm:row-start-2">
                {formatUtcDateTime(entries[index].metadata.mailTime)}
              </span>
              <span className="max-sm:text-right">{outcome}</span>
              <span className="text-right font-medium">{points.format(margin)} KP</span>
            </a>
          </li>
        ))}
      </ol>
    </nav>
  );
}
