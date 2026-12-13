export type VillagerRoute = {
  outfit: { coat: number; scarf: number; skin: number; hair: number };
  cargo: "lantern" | "pack" | "gift";
  scale: number;
  speed: number;
  /** Starting position as a fraction of one lap. */
  start: number;
  points: [x: number, z: number][];
};

const outfits = {
  red: { coat: 0xc5313e, scarf: 0xffbc42, skin: 0xf0ae79, hair: 0x5c322b },
  teal: { coat: 0x207d83, scarf: 0xff6351, skin: 0xc87a4c, hair: 0x372033 },
  blue: { coat: 0x315cbb, scarf: 0xffc348, skin: 0xffca91, hair: 0x80422a },
  orange: { coat: 0xca6629, scarf: 0x46cdda, skin: 0x995436, hair: 0x291c25 },
  purple: { coat: 0x784393, scarf: 0xf295ac, skin: 0xffc399, hair: 0x492936 },
};

export const villagerRoutes: VillagerRoute[] = [
  // Gatehouse and the footpath into town.
  {
    outfit: outfits.red,
    cargo: "lantern",
    scale: 1,
    speed: 0.79,
    start: 0.17,
    points: [
      [-1.98, 17.36],
      [-1.34, 16.87],
      [1.28, 16.86],
      [1.96, 17.27],
      [1.22, 17.83],
      [-1.27, 17.83],
    ],
  },
  {
    outfit: outfits.blue,
    cargo: "pack",
    scale: 0.92,
    speed: 0.88,
    start: 0.08,
    points: [
      [2.34, 19.57],
      [1.14, 19.08],
      [-1.84, 19.18],
      [-2.4, 19.96],
      [-1.66, 20.49],
      [1.26, 20.33],
    ],
  },

  // Town square and the lanes around the chest.
  {
    outfit: outfits.blue,
    cargo: "pack",
    scale: 1.04,
    speed: 0.81,
    start: 0.21,
    points: [
      [-1.64, -9.6],
      [-2.43, -5],
      [-2.34, -1.7],
      [-1.42, -1.26],
      [-2.51, -4],
      [-1, -9.5],
    ],
  },
  {
    outfit: outfits.teal,
    cargo: "gift",
    scale: 0.94,
    speed: 0.73,
    start: 0.81,
    points: [
      [1.64, -1],
      [2.57, -3.6],
      [2.2, -9.2],
      [1.37, -9.22],
      [2.49, -4.2],
    ],
  },
  {
    outfit: outfits.red,
    cargo: "lantern",
    scale: 0.98,
    speed: 0.96,
    start: 0.04,
    points: [
      [-13, -17.2],
      [-5, -14.6],
      [1, -15],
      [11, -16.1],
      [9, -17],
      [-2, -15.6],
    ],
  },
  {
    outfit: outfits.purple,
    cargo: "pack",
    scale: 0.9,
    speed: 0.9,
    start: 0.58,
    points: [
      [12, 9.4],
      [3, 10.1],
      [-13, 9.3],
      [-3, 8.95],
    ],
  },

  // Windmill and farm track.
  {
    outfit: outfits.orange,
    cargo: "pack",
    scale: 1.04,
    speed: 0.76,
    start: 0.12,
    points: [
      [23.75, -26.1],
      [26.7, -25.7],
      [27.34, -29.4],
      [27.55, -32],
      [26.78, -27.12],
      [23.9, -26.88],
    ],
  },
  {
    outfit: outfits.red,
    cargo: "gift",
    scale: 0.96,
    speed: 0.68,
    start: 0.42,
    points: [
      [31, -32.8],
      [29, -33.7],
      [28.92, -30.5],
      [30.27, -31.24],
    ],
  },

  // The pass and the inside of the fort.
  {
    outfit: outfits.teal,
    cargo: "lantern",
    scale: 1.08,
    speed: 0.87,
    start: 0.14,
    points: [
      [14, -57.4],
      [13.64, -54],
      [9, -53.05],
      [3, -53.5],
      [12, -54.63],
    ],
  },
  {
    outfit: outfits.orange,
    cargo: "pack",
    scale: 1,
    speed: 0.96,
    start: 0.37,
    points: [
      [20.4, -72],
      [13.65, -73],
      [13.63, -65],
      [14.76, -63.2],
      [15.08, -71],
    ],
  },
  {
    outfit: outfits.blue,
    cargo: "lantern",
    scale: 0.95,
    speed: 0.84,
    start: 0.16,
    points: [
      [0.4, -77.7],
      [3.6, -79],
      [8.3, -77.8],
      [5, -80.3],
    ],
  },

  // Holiday plaza.
  {
    outfit: outfits.purple,
    cargo: "gift",
    scale: 1,
    speed: 0.72,
    start: 0.21,
    points: [
      [-20.5, -86],
      [-18, -87],
      [-15.7, -86.9],
      [-17, -85.56],
    ],
  },
  {
    outfit: outfits.teal,
    cargo: "lantern",
    scale: 1.07,
    speed: 0.88,
    start: 0.78,
    points: [
      [-12.32, -86],
      [-10, -87.3],
      [-7.8, -86],
      [-9, -85.6],
    ],
  },
];
