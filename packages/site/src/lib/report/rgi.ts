import type { BattleRgi } from "@/lib/types/battle";

export const integer = new Intl.NumberFormat("en-US", { maximumFractionDigits: 0 });
export const percent = new Intl.NumberFormat("en-US", {
  style: "percent",
  maximumFractionDigits: 1,
});
export const compact = new Intl.NumberFormat("en-US", {
  notation: "compact",
  maximumSignificantDigits: 3,
});

export function elapsedTime(seconds: number) {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

export function pointTime(point: { elapsed: number; duration?: number }) {
  const start = elapsedTime(point.elapsed);
  return point.duration ? `${start} – ${elapsedTime(point.elapsed + point.duration)}` : start;
}

export function endTime(replay: BattleRgi) {
  const last = replay.changes.at(-1) ?? replay.replacement.at(-1);
  return last ? last.elapsed + last.duration : (replay.risk.at(-1)?.elapsed ?? 0);
}

function describeChange(
  subject: string,
  model: BattleRgi["model"],
  actual: number,
  expected: number
) {
  const measured = actual
    ? `${subject} ${actual > 0 ? "gained" : "lost"} ${compact.format(Math.abs(actual))} troops`
    : "Troop strength held steady";
  if (actual * expected > 0) {
    const difference = Math.abs(actual) - Math.abs(expected);
    return `${measured}, ${compact.format(Math.abs(difference))} ${difference > 0 ? "more" : "fewer"} than expected.`;
  }
  const estimate = expected
    ? `a ${expected > 0 ? "gain" : "loss"} of ${compact.format(Math.abs(expected))} troops`
    : "no change";
  return `${measured}. ${model} estimated ${estimate}.`;
}

type Observation = { elapsed: number; duration: number; text: string };

export function observations(replay: BattleRgi): Observation[] {
  if (!replay.analysis) return [];
  const { lowestCoverage, notableChange, lowestStrength, closingTroops, peakRisk } =
    replay.analysis;
  const subject = replay.role === "rally" ? "The rally" : "The garrison";
  const items: Observation[] = [];
  if (lowestCoverage?.notableShortfall) {
    const { elapsed, duration, netChange, ratio } = lowestCoverage;
    items.push({
      elapsed,
      duration,
      text: `Reinforcements covered ${percent.format(ratio)} of the estimated need. ${subject} lost ${compact.format(-netChange)} troops in ${duration} ${duration === 1 ? "second" : "seconds"}.`,
    });
  }
  if (notableChange) {
    const { elapsed, duration, actual, expected } = notableChange;
    items.push({
      elapsed,
      duration,
      text: describeChange(subject, replay.model, actual, expected),
    });
  }

  const end = endTime(replay);
  const threshold = Math.floor(replay.openingTroops / 4);
  if (lowestStrength.troops <= threshold) {
    items.push({
      elapsed: lowestStrength.elapsed,
      duration: 0,
      text: `Strength reached the critical range of ${compact.format(threshold)} troops or fewer.`,
    });
  } else if (peakRisk && peakRisk.probability >= 0.5) {
    const remaining = end - peakRisk.elapsed;
    const horizon =
      remaining < 60
        ? `the remaining ${remaining} ${remaining === 1 ? "second" : "seconds"} on record`
        : "the next 60 seconds";
    items.push({
      elapsed: peakRisk.elapsed,
      duration: 0,
      text: `Risk peaked at ${percent.format(peakRisk.probability)}. Recorded strength stayed above ${compact.format(threshold)} troops for ${horizon}.`,
    });
  }
  const recovered =
    lowestStrength.troops < replay.openingTroops && closingTroops > lowestStrength.troops;
  const final = `${compact.format(closingTroops)} troops (${percent.format(closingTroops / replay.openingTroops)} of opening strength)`;
  items.push({
    elapsed: recovered ? lowestStrength.elapsed : end,
    duration: recovered ? end - lowestStrength.elapsed : 0,
    text: recovered
      ? `Strength recovered from ${compact.format(lowestStrength.troops)} to ${final}.`
      : `${subject} ended the report with ${final}.`,
  });
  return items.sort((a, b) => a.elapsed - b.elapsed);
}
