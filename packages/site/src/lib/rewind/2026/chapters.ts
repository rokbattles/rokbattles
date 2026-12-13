type Metric = [label: string, value: number];

type Chapter = {
  action: string;
  at: [number, number, number];
  pitch: number;
  yaw?: number;
  /** Extra height needed to clear the scenery on the way into this shot. */
  arc: number;
  focus?: [number, number, number];
  headline?: Metric;
  details?: Metric[];
  record?: { governor: string; count?: number };
};

// All available history through 2026-12-13 00:19 UTC. Users are claimed accounts,
// and battle reports count each attack in a mail.
export const chapters: Chapter[] = [
  { action: "Open dispatch", at: [0, 26.4, 71], pitch: -0.135, arc: 0 },
  {
    action: "Open the gates",
    at: [0, 2.48, 28.8],
    pitch: 0.134,
    arc: 0,
    focus: [0, 2.4, 15.2],
    headline: ["ROK Battles users", 3_786],
  },
  {
    action: "Open the chest",
    at: [0, 1.86, 8.6],
    pitch: 0.223,
    arc: 0,
    focus: [0, 1.62, -3.2],
    headline: ["Battle reports", 108_298_344],
    record: { governor: "Sttuu (2295184)", count: 1_109_733 },
  },
  {
    action: "Fly to the farms",
    at: [-25, 32, 27],
    pitch: -0.249,
    yaw: -0.464,
    arc: 3,
    focus: [0, 19.9, -23],
    headline: ["Governors", 525_304],
    details: [["Kingdoms", 3_240]],
  },
  {
    action: "Collect crystals",
    at: [28, 2.95, -13.2],
    pitch: 0.147,
    arc: 9.5,
    focus: [29.9, 1.76, -27.8],
    headline: ["Resources gathered", 8_703_470_484_359],
    details: [
      ["Bonus included", 804_229_703_240],
      ["Crystals", 169_023_028],
    ],
  },
  {
    action: "Visit the pass",
    at: [22.5, 12, -34.6],
    pitch: -0.156,
    yaw: 0.322,
    arc: 13,
    focus: [14, 3.2, -59],
    headline: ["Barbarians defeated", 11_273_209],
    details: [["Forts destroyed", 478_190]],
  },
  {
    action: "Celebrate",
    at: [4, 5, -63],
    pitch: 0.015,
    arc: 10,
    focus: [4, 2.8, -76],
    headline: ["Longest barbarian chain", 356],
    record: { governor: "帝KarimDaTank (213783398)" },
  },
  { action: "Replay", at: [-14, 5.35, -64.4], pitch: 0.158, arc: 8 },
];

export const finale = chapters.length - 1;
export const beacons = finale - 1;
