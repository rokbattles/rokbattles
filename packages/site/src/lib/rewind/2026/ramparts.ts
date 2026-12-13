import type { snowfield } from "./landscape";
import type { miniatures } from "./miniatures";

type Point = [x: number, z: number];
type Builders = ReturnType<typeof miniatures>;
type Ground = ReturnType<typeof snowfield>;

const snow = 0xe3f0ff;
const iron = 0x2b3657;
const brass = 0xd2984b;

// Walk the perimeter from the right gatehouse to the left. Local +Z faces
// outwards, so the trim follows the diagonal sections as well as the straight ones.
function perimeter(vertices: Point[], section: (run: ReturnType<typeof span>) => void) {
  for (let i = 1; i < vertices.length; i++) {
    section(span(vertices[i - 1], vertices[i]));
  }
}

function span([x, z]: Point, [endX, endZ]: Point) {
  const dx = endX - x;
  const dz = endZ - z;
  const length = Math.hypot(dx, dz);

  function at(t: number, offset = 0) {
    return { x: x + t * dx - (offset * dz) / length, z: z + t * dz + (offset * dx) / length };
  }

  return { length, at, yaw: -Math.atan2(dz, dx) };
}

export function cityWalls(
  { part, lamp }: Builders,
  ground: Ground,
  tower: (x: number, z: number, height: number, radius: number, color?: number) => void
) {
  const vertices: Point[] = [
    [4.32, 14],
    [17.5, 14],
    [24, 7.5],
    [24, -3],
    [24, -14],
    [19, -24],
    [12, -32],
    [0, -32],
    [-12, -32],
    [-19, -24],
    [-24, -14],
    [-24, -3],
    [-24, 7.5],
    [-17.5, 14],
    [-4.32, 14],
  ];

  for (const [x, z] of vertices.slice(1, -1)) {
    const corner = z === 14 || z === -14 || Math.abs(x) === 12;
    tower(x, z, corner ? 6.35 : 5.55, corner ? 1.47 : 1.16, corner ? 0xbe344f : 0x21509e);
  }

  perimeter(vertices, ({ at, length, yaw }) => {
    const { x, z } = at(0.5);

    part("wall", 0x9caac6, x, 2, z, length, 4, 2.35, 0, yaw);
    part("box", iron, x, 0.31, z, length, 0.62, 2.64, 0, yaw);
    part("box", iron, x, 3.85, z, length, 0.48, 2.73, 0, yaw);
    part("box", brass, x, 3.7, z, length, 0.075, 2.78, 0, yaw);
    part("box", snow, x, 4.14, z, length, 0.15, 2.76, 0, yaw);

    const blocks = Math.round(length / 1.24);
    for (let i = 1; i < blocks; i++) {
      const t = i / blocks;
      const edge = at(t, 0.97);

      part("box", iron, edge.x, 4.53, edge.z, 0.74, 0.68, 0.66, 0, yaw);
      part("box", snow, edge.x, 4.91, edge.z, 0.82, 0.14, 0.75, 0, yaw);
      ground.shadow(edge.x, edge.z, 2.8);

      if (i % 3 !== 2 || i > blocks - 2) continue;

      const pier = at(t, 1.22);
      part("box", 0x526087, pier.x, 1.85, pier.z, 0.68, 3.7, 0.52, 0, yaw);
      part("box", iron, pier.x, 0.62, pier.z, 0.96, 1.24, 0.86, 0, yaw);

      const light = at(t, 1.64);
      lamp(light.x, 2.7, light.z, 0.16);
      ground.warm(light.x, light.z, 2.1);
    }

    const torch = at(0.5, -1);
    part("tower", iron, torch.x, 4.6, torch.z, 0.11, 0.92, 0.11);
    lamp(torch.x, 5.12, torch.z, 0.17);
  });
}

export function fortWalls({ part, lamp }: Builders, ground: Ground) {
  const vertices: Point[] = [
    [3.76, 0],
    [12, 0],
    [18, -6],
    [18, -17],
    [11, -24],
    [-11, -24],
    [-18, -17],
    [-18, -6],
    [-12, 0],
    [-3.76, 0],
  ].map(([x, z]) => [14 + x, -60 + z]);

  perimeter(vertices, ({ at, length, yaw }) => {
    const count = Math.ceil(length / 0.54);
    const mid = at(0.5);
    part("box", 0x483040, mid.x, 1.48, mid.z, length, 2.96, 0.45, 0, yaw);

    for (let i = 0; i < count; i++) {
      const { x, z } = at((i + 0.5) / count);
      const h = i % 4 ? 3.12 : 3.45;

      part("tower", i % 2 ? 0x7b3b34 : 0x91503b, x, h / 2, z, 0.285, h, 0.285);
      part("spire", 0xd79157, x, h + 0.41, z, 0.29, 0.86, 0.29);
      part("spire", snow, x, h + 0.71, z, 0.145, 0.44, 0.145);
      if (i % 3 === 0) ground.shadow(x, z, 2.3);
    }

    for (const offset of [-0.28, 0.28]) {
      const { x, z } = at(0.5, offset);

      for (const y of [0.8, 2.56]) {
        part("box", iron, x, y, z, length, 0.22, 0.16, 0, yaw);
        part("box", brass, x, y + 0.07, z, length, 0.05, 0.17, 0, yaw);
      }
    }
  });

  for (const [x, z] of vertices.slice(1, -1)) {
    ground.shadow(x, z, 4);
    part("taper", 0x783c39, x, 2.18, z, 1.65, 4.36, 1.65);

    for (const y of [0.36, 4.15, 5.68]) {
      part("tower", iron, x, y, z, 1.72, 0.38, 1.72);
      part("tower", brass, x, y + 0.21, z, 1.74, 0.08, 1.74);
    }

    for (const side of [-1, 1]) {
      part("box", 0x672634, x + side * 0.89, 5, z, 0.32, 1.5, 1.14);
      lamp(x + side * 0.44, 4.96, z + 0.51, 0.24);
    }

    part("spire", 0xb62738, x, 6.89, z, 2.18, 2.28, 2.18);
    part("spire", snow, x, 7.24, z, 1.68, 1.85, 1.68);
    part("spire", brass, x, 8.13, z, 0.22, 1.05, 0.22);
  }
}
