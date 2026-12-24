import assert from "node:assert/strict";
import test from "node:test";
import { duelRounds } from "../src/lib/olympian-arena/rounds.ts";

function entry(sender, opponent) {
  return {
    battleResults: {
      sender: { win: sender, killPoints: 100 },
      opponent: { win: opponent, killPoints: 150 },
    },
  };
}

test("preserves card order and uses win flags independently of kill point margins", () => {
  assert.deepEqual(
    duelRounds([entry(true, false), entry(false, true), entry(false, false), entry(true, true)]),
    {
      senderWins: 1,
      opponentWins: 1,
      unresolved: 2,
      rounds: [
        { outcome: "Sender won", margin: -50 },
        { outcome: "Opponent won", margin: -50 },
        { outcome: "Unresolved", margin: -50 },
        { outcome: "Unresolved", margin: -50 },
      ],
    }
  );
});
