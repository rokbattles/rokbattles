import type { snowfield } from "./landscape";
import type { miniatures } from "./miniatures";

export const palette = {
  snow: 0xdfefff,
  slate: 0x26395c,
  wood: 0x673938,
  gold: 0xffb336,
  blue: 0x21509e,
  red: 0xc72539,
};

export const sides = [-1, 1];

export function scenery(
  { part, lamp, aura }: ReturnType<typeof miniatures>,
  ground: ReturnType<typeof snowfield>,
  random: () => number
) {
  const { snow, slate, wood, gold, blue, red } = palette;
  const chimneys: number[][] = [];

  function pine(x: number, z: number, h: number) {
    ground.shadow(x, z, h * 0.68);
    part("box", wood, x, h * 0.15, z, h * 0.09, h * 0.3, h * 0.09);

    for (let i = 0; i < 3; i++) {
      const r = h * (0.27 - i * 0.055);
      const y = h * (0.36 + i * 0.2);
      const yaw = random();

      part("pine", 0x123c48, x, y, z, r, h * 0.46, r, 0, yaw);
      part("pine", snow, x, y + h * 0.052, z, r * 0.94, h * 0.42, r * 0.94, 0, yaw);
    }
  }

  function garland(x: number, z: number, h: number) {
    for (let i = 0; i < 17; i++) {
      const t = i / 17;
      const a = t * Math.PI * 3;
      const r = h * (0.29 - t * 0.17);

      lamp(
        x + Math.sin(a) * r,
        h * (0.23 + t * 0.52),
        z + Math.cos(a) * r,
        0.048,
        i % 4 ? 0xffcb72 : 0xff654a
      );
    }
  }

  function banner(x: number, y: number, z: number, w: number, color: number) {
    part("box", gold, x, y, z, w * 1.32, 0.065, 0.09);
    part("box", color, x, y - w * 0.83, z, w, 1.66 * w, 0.055);
    part("box", color, x, y - w * 1.66, z - 0.005, w * 0.705, w * 0.705, 0.055, Math.PI / 4);

    for (const side of sides) {
      part("box", gold, x + side * w * 0.42, y - w * 0.84, z + 0.035, 0.032, w * 1.6, 0.02);
      part(
        "box",
        gold,
        x + side * w * 0.21,
        y - w * 1.84,
        z + 0.035,
        0.032,
        w * 0.61,
        0.02,
        (-side * Math.PI) / 4
      );
    }

    part("box", gold, x, y - w * 0.84, z + 0.04, w * 0.46, w * 0.46, 0.02, Math.PI / 4);
    part("box", color, x, y - w * 0.84, z + 0.06, w * 0.26, w * 0.26, 0.02, Math.PI / 4);
  }

  function tower(x: number, z: number, h: number, r: number, color = blue) {
    ground.shadow(x, z, r * 2.6);
    part("turret", 0xabb1c9, x, h / 2, z, r, h, r);

    for (const y of [0.2, h * 0.47, h - 0.36, h]) {
      part("tower", slate, x, y, z, r * 1.09, 0.24, r * 1.09);
      part("tower", gold, x, y + 0.115, z, r * 1.1, 0.05, r * 1.1);
    }

    for (let i = -3; i <= 2; i++) {
      const a = ((i + 0.5) * Math.PI) / 6;
      const wx = x + Math.sin(a) * r * 0.97;
      const wz = z + Math.cos(a) * r * 0.97;

      part("box", slate, wx, h - 1.22, wz, 0.43, 1.08, 0.12, 0, a);
      part("box", 0xffc460, wx, h - 1.22, wz, 0.23, 0.89, 0.14, 0, a, true);
      aura(wx, h - 1.2, wz + 0.13, 1.7);
    }

    part("tower", slate, x, h + 0.24, z, r * 1.29, 0.4, r * 1.29);
    part("tower", gold, x, h + 0.48, z, r * 1.33, 0.1, r * 1.33);

    for (let i = 0; i < 3; i++) {
      const radius = r * (1.36 - i * 0.37);
      const base = h + 0.51 + i * r * 0.58;

      part("spire", color, x, base + radius * 0.87, z, radius, radius * 1.74, radius);
      part("spire", snow, x, base + radius * 1.08, z, radius * 0.86, radius * 1.55, radius * 0.86);
    }

    const top = h + 0.51 + r * 2.19;

    part("spire", gold, x, top + r * 0.29, z, r * 0.21, r * 0.98, r * 0.21);
    lamp(x, top + r * 0.7, z, 0.13);
    banner(x, h - 2.12, z + r, r * 0.72, color);
  }

  function keep(x: number, z: number) {
    part("wall", 0x999eb7, x, 3.9, z, 10, 7.8, 6);
    part("box", gold, x, 7.9, z, 11, 0.32, 6.8);
    part("box", snow, x, 8.09, z, 10.9, 0.16, 6.7);

    for (let i = -4; i <= 4; i++) {
      part("box", slate, x + i, 8.42, z + 3, 0.63, 0.58, 0.65);
      part("box", snow, x + i, 8.75, z + 3, 0.72, 0.12, 0.72);
    }

    for (let i = -4; i <= 4; i++) {
      part("box", 0xffc35b, x + i, 6.38, z + 3.03, 0.48, 1.55, 0.12, 0, 0, true);
      aura(x + i, 6.38, z + 3.23, 2);
    }

    part("box", wood, x, 2.56, z + 3.08, 3.6, 5.12, 0.2);

    for (const side of sides) {
      banner(x + side * 3, 5.21, z + 3.24, 1.18, red);
      lantern(x + side * 2.04, z + 3.58, 2.56);
    }

    for (let j = 0; j < 8; j++) {
      part("box", gold, x + j * 0.45 - 1.57, 2.56, z + 3.26, 0.045, 5, 0.11);
    }

    for (const side of sides) {
      tower(x + side * 5, z + 3, 8, 1.6);
      tower(x + side * 3, z - 3, 11, 1.48, red);
      tower(x + side * 8, z - 0.6, 5, 1.24);
    }

    tower(x, z, 13, 2.25);
  }

  function cottage(x: number, z: number, s: number, roof: number) {
    chimneys.push([x + s * 0.91, 3.92 * s, z - 0.68 * s]);
    ground.shadow(x, z, s * 3.2);
    ground.warm(x, z + s * 1.5, s * 2.25);

    part("box", 0xe3a575, x, 1.05 * s, z, 2.86 * s, 2.1 * s, 2.5 * s);
    part("box", wood, x, 1.76 * s, z, 3 * s, 0.14 * s, 2.65 * s);
    part("box", wood, x, 0.29 * s, z, 3 * s, 0.45 * s, 2.65 * s);
    part("box", roof, x, 2 * s, z, 2 * s, 2 * s, 2.44 * s, Math.PI / 4);
    part("box", wood, x + s * 0.91, 3.03 * s, z - 0.68 * s, 0.48 * s, 1.6 * s, 0.48 * s);
    part("box", snow, x + s * 0.91, 3.85 * s, z - 0.68 * s, 0.61 * s, 0.15 * s, 0.61 * s);

    for (const side of sides) {
      part("box", roof, x + side * 0.86 * s, 2.58 * s, z, 2.5 * s, 0.25 * s, 3 * s, -side * 0.77);
      part(
        "box",
        snow,
        x + side * 0.84 * s,
        2.74 * s,
        z,
        2.49 * s,
        0.18 * s,
        3.04 * s,
        -side * 0.77
      );
      part("box", wood, x + side * 1.35 * s, s, z + 1.25 * s, 0.18 * s, 2 * s, 0.16 * s);

      const wx = x + side * 0.84 * s;

      part("box", wood, wx, 1.14 * s, z + 1.26 * s, 0.71 * s, 0.92 * s, 0.13 * s);
      part("box", 0xffbd56, wx, 1.14 * s, z + 1.34 * s, 0.52 * s, 0.72 * s, 0.08 * s, 0, 0, true);
      part("box", wood, wx, 1.14 * s, z + 1.4 * s, 0.06 * s, 0.74 * s, 0.05 * s);
      part("box", wood, wx, 1.26 * s, z + 1.4 * s, 0.54 * s, 0.06 * s, 0.05 * s);
      aura(wx, s, z + s * 1.48, s * 2.5);
    }

    part("box", wood, x, s * 0.83, z + s * 1.32, 0.72 * s, 1.66 * s, 0.19 * s);
    part("box", 0xffdc75, x, 2.39 * s, z + 1.27 * s, 0.48 * s, 0.48 * s, 0.12 * s, 0.785, 0, true);
    aura(x, 2.4 * s, z + 1.4 * s, s * 1.8);
  }

  function lantern(x: number, z: number, h: number) {
    ground.warm(x, z, 2);
    part("tower", slate, x, h * 0.5, z, 0.085, h, 0.085);
    part("tower", gold, x, h - 0.21, z, 0.2, 0.14, 0.2);
    part("spire", slate, x, h + 0.44, z, 0.31, 0.31, 0.31);
    lamp(x, h, z, 0.22);
  }

  return { pine, garland, banner, tower, keep, cottage, lantern, chimneys };
}
