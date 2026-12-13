import type { Scene } from "three";
import { mountains, snowfield } from "./landscape";
import { miniatures, randomSequence } from "./miniatures";
import { cityWalls, fortWalls } from "./ramparts";
import { palette, scenery, sides } from "./scenery";

export function kingdom(scene: Scene) {
  const { snow, slate, wood, gold, blue, red } = palette;
  const builders = miniatures();
  const { part, finish, lamp, aura } = builders;
  const random = randomSequence(2026);
  const details = randomSequence(42);

  const ground = snowfield();
  const peaks = mountains();
  scene.add(ground.mesh, peaks);

  const { pine, garland, banner, tower, keep, cottage, lantern, chimneys } = scenery(
    builders,
    ground,
    random
  );

  function addForest() {
    for (let i = 0; i < 780; i++) {
      const x = random() * 106 - 53;
      const z = random() * 148 - 105;

      if (
        Math.abs(x) > 40 ||
        (x < -28 && z > -85) ||
        (x > 26 && z > 12) ||
        (x < -9 && z < -34 && z > -63)
      ) {
        pine(x, z, 1.2 + random() * 5);
      }
    }

    scene.add(finish());

    // Leave room for the track between the village and the outer wall.
    for (const side of sides) {
      for (let i = 0; i < 11; i++) {
        const x = side * (30 + details() * 8);
        const z = 14 - i * 3.6;

        pine(x, z, 2.4 + details() * 4);
        if (i % 3 === 1) cottage(x + side * 3, z, 0.86, blue);
      }
    }

    for (let i = 0; i < 32; i++) {
      const x = details() * 28 - 18;
      const z = -37 - details() * 12;

      if (i % 5 === 0) cottage(x, z, 0.85, red);
      else pine(x, z, 2.8 + details() * 4.5);
    }

    scene.add(finish());
  }

  function addCityGate() {
    cityWalls(builders, ground, tower);

    for (const side of sides) {
      for (let i = 0; i < 8; i++) {
        if (i === 1) continue;

        const z = 18 + i * 4;
        const x = side * (4.7 + random() * 1.3);
        const height = 4 + random() * 4;

        lantern(side * 3.18, z, 1.94);
        pine(x, z, height);
        garland(x, z, height);
        pine(side * (8 + random() * 2), z, 5 + random() * 5);
      }

      for (const x of [8.8, 12.7]) {
        banner(side * x, 3.75, 15.29, 1.14, red);
      }

      tower(side * 4.32, 14, 7.4, 1.75);
      lantern(side * 2.54, 16.2, 2.72);
      pine(side * 6.8, 16.7, 4.2);
      garland(side * 6.8, 16.7, 4.2);
      part("box", slate, side * 2.58, 2.36, 14, 0.8, 4.72, 2);
      part("box", gold, side * 2.18, 2.36, 15, 0.1, 4.72, 0.16);
    }

    part("box", slate, 0, 5.44, 14, 6.2, 1.74, 2);
    part("box", gold, 0, 4.62, 15, 5, 0.12, 0.2);
    part("box", gold, 0, 6.22, 14, 6.1, 0.16, 2.18);
    part("box", snow, 0, 6.37, 14, 6.1, 0.14, 2.18);

    for (let i = -2; i <= 2; i++) {
      lamp(i, 5.45, 15.18, 0.16);
    }

    scene.add(finish());

    return sides.map((side) => {
      for (let i = 0; i < 7; i++) {
        part("box", i % 2 ? wood : 0x8e5340, side * (i + 0.5) * 0.314, 2.3, 0, 0.3, 4.6, 0.29);
      }

      for (const y of [0.42, 2.3, 4.18]) {
        part("box", gold, side * 1.1, y, 0.18, 2.2, 0.16, 0.12);

        for (let i = 0; i < 5; i++) {
          part("gem", slate, side * (0.22 + i * 0.44), y, 0.27, 0.08, 0.08, 0.08);
        }
      }

      part("box", gold, side * 2.14, 2.3, 0.18, 0.1, 4.6, 0.12);

      const gate = finish(-side * 2.2, 0, 14.79);
      scene.add(gate);

      return gate;
    });
  }

  function addTownSquare() {
    keep(0, -23);

    for (const side of sides) {
      for (let i = 0; i < 4; i++) {
        cottage(side * (5.2 + random()), 6 - i * 5.7, 1.2 + random() * 0.4, i % 2 ? blue : red);
        lantern(side * 3.16, 7 - i * 5.7, 2);
        pine(side * 8.75, 7 - i * 5.7, 4.5);
      }

      for (let i = 0; i < 12; i++) {
        const x = side * (10.9 + (i % 3) * 4.46);
        const z = 6 - Math.floor(i / 3) * 5.68;

        cottage(x, z, 0.95 + random() * 0.55, i % 3 ? red : blue);
      }

      for (let i = 0; i < 35; i++) {
        const x = side * (9 + random() * 24);
        const z = -18 - random() * 30;

        if (x > 13 || (z > -35 && Math.abs(x) > 13 && Math.abs(x) < 27)) continue;
        pine(x, z, 2 + random() * 4);
      }
    }

    for (const z of [-4, -11]) {
      for (let i = -15; i <= 15; i++) {
        lamp(i * 0.32, 4.8 + i * i * 0.008, z, i % 3 ? 0.056 : 0.09);
      }
    }

    // The lid and treasure move independently of the pedestal.
    for (let i = 0; i < 3; i++) {
      part(
        "tower",
        i === 1 ? gold : slate,
        0,
        0.14 + i * 0.24,
        -4,
        2 - i * 0.28,
        0.28,
        2 - i * 0.28
      );
    }

    part("box", wood, 0, 1.18, -4, 2.16, 1.04, 1.26);

    for (const side of sides) {
      part("box", gold, side * 0.75, 1.16, -4, 0.17, 1, 1.37);
    }

    part("box", gold, 0, 1.66, -3.32, 2.2, 0.16, 0.13);
    ground.warm(0, -3, 3.1);

    scene.add(finish());

    part("box", red, 0, 0.2, 0.65, 2.2, 0.4, 1.3);

    for (const side of sides) {
      part("box", gold, side * 0.75, 0.2, 0.65, 0.17, 0.47, 1.37);
    }

    const lid = finish(0, 1.66, -4.65);
    scene.add(lid);

    for (let i = 0; i < 48; i++) {
      lamp(random() * 1.72 - 0.86, random() * 0.12, random() - 0.5, 0.08);
    }

    aura(0, 0.38, 0, 6);

    const treasure = finish(0, 1.65, -4);
    scene.add(treasure);

    return { lid, treasure };
  }

  function addFarm() {
    part("taper", 0xd9a36a, 25, 3, -34, 2.2, 6, 2.2);
    part("spire", red, 25, 7.45, -34, 2.32, 3.2, 2.32);
    part("spire", snow, 25, 7.91, -34, 1.95, 2.75, 1.95);
    part("box", wood, 25, 1, -31.88, 1.08, 2, 0.25);

    for (const y of [0.39, 2.8, 5.74]) {
      const radius = 2.32 - y * 0.114;

      part("tower", wood, 25, y, -34, radius, 0.17, radius);
      part("tower", gold, 25, y + 0.09, -34, radius, 0.038, radius);
    }

    for (const side of sides) {
      part("box", wood, 25 + side * 0.75, 3.85, -32.52, 0.64, 1.32, 0.23, 0, side * 0.38);
      part("box", 0xffc262, 25 + side * 0.82, 3.85, -32.39, 0.43, 1.09, 0.15, 0, side * 0.38, true);
      aura(25 + side * 0.82, 3.85, -32.29, 2.3);
    }

    lantern(26, -31.55, 1.94);
    cottage(32, -36, 1.4, red);
    cottage(20, -37, 1.15, blue);

    for (let i = 0; i < 42; i++) {
      const x = 6 + random() * 34;
      if (x < 11 || x > 26) pine(x, -40 - random() * 6, 2 + random() * 5);
    }

    for (const side of sides) {
      for (let i = 0; i < 9; i++) {
        const x = 28 + side * (3.6 + i * 0.88);

        part("box", wood, x, 0.52, -28, 0.16, 1.04, 0.16);
        part("box", snow, x, 1.08, -28, 0.18, 0.09, 0.18);

        for (let k = 0; k < 5; k++) {
          part("tower", 0xe2a233, x, 0.46, -29 - k * 0.64, 0.46, 0.88, 0.46);
        }
      }

      part("box", wood, 28 + side * 7, 0.69, -28, 7.3, 0.17, 0.12);
    }

    // Crystals beside the farm track.
    for (let i = 0; i < 18; i++) {
      const x = 28.68 + random() * 2.1;
      const z = -27 - random() * 2;
      const h = 0.56 + random() * 1.38;

      part("gem", i % 2 ? 0x4bf6fa : 0x377dff, x, h * 0.55, z, 0.44, h, 0.44, (29.9 - x) * 0.64, i);
      aura(x, h * 0.9, z + 0.38, 2.1, 0x22caff);
    }

    scene.add(finish());

    // Spin the blades around the hub.
    for (let i = 0; i < 4; i++) {
      const a = (i * Math.PI) / 2;

      part("box", wood, -1.85 * Math.sin(a), 1.85 * Math.cos(a), 0, 0.14, 3.7, 0.15, a);

      for (let j = 0; j < 10; j++) {
        const r = 1 + j * 0.27;

        part(
          "box",
          0xf1c47c,
          0.43 * Math.cos(a) - r * Math.sin(a),
          0.43 * Math.sin(a) + r * Math.cos(a),
          0,
          0.83,
          0.238,
          0.1,
          a
        );
      }
    }

    lamp(0, 0, 0.21, 0.27);

    const mill = finish(25, 5.44, -31.48);
    scene.add(mill);

    return mill;
  }

  function addFort() {
    fortWalls(builders, ground);

    for (const side of sides) {
      const x = 14 + side * 3.76;

      part("box", wood, x, 2.67, -60, 2.85, 5.34, 3.1);

      for (const y of [1.5, 4.25, 5.55]) {
        part("box", slate, x, y, -60, 3.18, 0.36, 3.37);
      }

      for (const dir of sides) {
        part("tower", 0x97523b, x + dir * 1.24, 3, -58.34, 0.29, 6, 0.29);
        part("spire", 0xf6cf8d, x + dir * 1.34, 6.7, -58.34, 0.32, 1.68, 0.32, -dir * 0.16);
        part("box", wood, x + dir * 0.57, 6.67, -60, 0.29, 2.63, 0.35);
        lamp(x + dir * 0.57, 6.48, -59.75, 0.22);
      }

      part("pine", red, x, 8.46, -60, 2.54, 2.18, 2.54);
      part("pine", snow, x, 8.88, -60, 1.75, 1.53, 1.75);
      banner(x, 5.3, -58.26, 1.4, red);
      lantern(14 + side * 1.84, -58.6, 2.4);

      for (const dir of sides) {
        part("box", wood, x + dir * 1.18, 6.48, -59, 0.22, 1.9, 0.25);
        part("box", gold, x + dir * 1.18, 6.19, -59, 0.28, 0.13, 0.3);
      }

      part("tower", slate, x, 7.35, -60, 2.07, 0.2, 2.07);
      part("tower", gold, x, 7.24, -60, 2.06, 0.05, 2.06);
    }

    for (const [x, z] of [
      [10, -67],
      [18, -66],
      [24, -67],
      [28, -72],
      [23, -78],
      [17, -78],
      [11, -79],
    ]) {
      ground.shadow(x, z, 4.3);
      part("taper", 0x99493c, x, 1.12, z, 2.39, 2.24, 2.39);
      part("spire", 0xcf673d, x, 3.27, z, 2, 2.18, 2);
      part("spire", snow, x, 3.64, z, 1.5, 1.6, 1.5);
      part("tower", wood, x, 4.54, z, 0.064, 1.42, 0.064);
      part("box", red, x + 0.46, 4.89, z, 0.94, 0.55, 0.07);
      part("box", wood, x, 0.97, z + 1.86, 1.08, 1.94, 0.55);
      part("box", 0xffb054, x, 0.93, z + 2.15, 0.77, 1.86, 0.08, 0, 0, true);
      ground.warm(x, z + 2.18, 2.24);
      aura(x, 1.2, z + 2.3, 3.5);
    }

    for (let i = 0; i < 14; i++) {
      part("box", i % 2 ? wood : 0x925240, 11.66 + i * 0.36, 2.4, -60, 0.35, 4.8, 0.45);
    }

    part("box", slate, 14, 4.94, -60, 5.2, 0.35, 0.94);
    part("box", snow, 14, 5.15, -60, 5.2, 0.13, 0.97);

    for (const y of [1, 3.8]) {
      part("box", slate, 14, y, -59.7, 5, 0.31, 0.2);
    }

    banner(14, 4.66, -59.53, 1.8, red);

    // Keep the woods behind the fort clear of the walkers in the plaza.
    for (let i = 0; i < 42; i++) {
      const x = random() * 31 - 5;

      pine(x, -86 - random() * 3, 2 + random() * 5);
    }

    scene.add(finish());
  }

  function addBeacons() {
    return [-1, 0, 1].map((i) => {
      const z = -76 + Math.abs(i) * 1.8;
      ground.shadow(4 + i * 3, z, 2.6);
      part("taper", slate, 0, 0.82, 0, 1.1, 1.64, 1.1);
      part("tower", gold, 0, 1.62, 0, 1.03, 0.21, 1.03);
      part("tower", wood, 0, 1.85, 0, 0.96, 0.28, 0.96);

      for (const y of [0.13, 1.19]) {
        part("tower", gold, 0, y, 0, 1.13 - y * 0.19, 0.08, 1.13 - y * 0.19);
      }

      const bowl = finish(4 + i * 3.5, 0, z);
      scene.add(bowl);

      for (let j = 0; j < 8; j++) {
        part(
          "gem",
          j % 2 ? 0xff8911 : 0xffd44a,
          random() - 0.5,
          0.6,
          random() - 0.5,
          0.32,
          0.65 + random() * 0.43,
          0.32,
          random() - 0.5,
          0,
          true
        );
      }

      aura(0, 0.98, 0.6, 7);

      const fire = finish(0, 2, 0);
      bowl.add(fire);

      return { bowl, fire };
    });
  }

  function addHolidayPlaza() {
    keep(-14, -105);

    for (const side of sides) {
      for (let i = 0; i < 4; i++) {
        cottage(-14 + side * (6 + i * 4.7), -96 + random() * 3, 1.25, i % 2 ? blue : red);
        pine(-14 + side * (8 + i * 4.6), -92, 5.9);
      }
    }

    const treeX = -14;
    const treeZ = -92;
    ground.warm(treeX, treeZ, 5);

    for (let j = 0; j < 6; j++) {
      const r = 3.4 - j * 0.48;

      part("spire", 0x105044, treeX, 2 + j * 1.06, treeZ, r, 3.1, r);
      part("spire", snow, treeX, 2.32 + j * 1.06, treeZ, r * 0.91, 2.83, r * 0.91);

      for (let i = 0; i < 30; i++) {
        const a = (i * Math.PI) / 15;

        lamp(
          treeX + Math.cos(a) * r,
          0.72 + j * 1.06 + 0.11 * Math.cos(5 * a),
          treeZ + Math.sin(a) * r,
          0.072,
          i % 3 ? 0xffdc69 : 0xff6744
        );
      }
    }

    for (const side of sides) {
      for (let i = 0; i < 6; i++) {
        const x = treeX + side * (3.7 + i * 1.35);
        lantern(x, treeZ + 1.5 + i * 0.46, 1.74);
      }

      for (let i = 0; i < 8; i++) {
        const x = treeX + side * (2.45 + details() * 3);
        const s = 0.45 + details() * 0.7;
        const z = treeZ + 1 + details() * 2;

        part("box", i % 2 ? red : blue, x, s * 0.5, z, s, s, s);
        part("box", gold, x, s * 0.5, z, s * 0.18, s * 1.05, s * 1.04);
        part("box", gold, x, s * 0.5, z, s * 1.03, s * 0.16, s * 1.03);
      }
    }

    lamp(treeX, 9.1, treeZ, 0.41);
    aura(treeX, 9.1, treeZ, 6);

    scene.add(finish());
  }

  // Keep this order stable so the seeded scenery lands in the same places.
  addForest();
  const gates = addCityGate();
  const { lid, treasure } = addTownSquare();
  const mill = addFarm();
  addFort();
  const fires = addBeacons();
  addHolidayPlaza();

  return { peaks, chimneys, mill, gates, fires, lid, treasure };
}
