import type { DuelBattle2DetailItem } from "../types/duelbattle2";

// Keep the API's chronological order, including ties, so each link matches the card below.
export function duelRounds(entries: Pick<DuelBattle2DetailItem, "battleResults">[]) {
  let senderWins = 0;
  let opponentWins = 0;
  let unresolved = 0;

  const rounds = entries.map(({ battleResults: { sender, opponent } }) => {
    let outcome: string;
    if (sender.win === opponent.win) {
      unresolved++;
      outcome = "Unresolved";
    } else if (sender.win) {
      senderWins++;
      outcome = "Sender won";
    } else {
      opponentWins++;
      outcome = "Opponent won";
    }

    return { outcome, margin: sender.killPoints - opponent.killPoints };
  });

  return { rounds, senderWins, opponentWins, unresolved };
}
