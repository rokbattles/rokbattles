import {
  BufferGeometry,
  CanvasTexture,
  Color,
  DoubleSide,
  Float32BufferAttribute,
  Mesh,
  MeshBasicMaterial,
  MeshLambertMaterial,
  PlaneGeometry,
  SRGBColorSpace,
} from "three";
import { randomSequence } from "./miniatures";

// A painted light map keeps contact shadows and hundreds of warm pools of
// light on the snow inexpensive, including on mobile GPUs.
export function snowfield() {
  const random = randomSequence(777);
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 2048;
  const ctx = canvas.getContext("2d");

  ctx.fillStyle = "#8199c7";
  ctx.fillRect(0, 0, 2048, 2048);
  ctx.translate(1024, 1360);
  ctx.scale(12, 12);

  function patch(x: number, z: number, r: number, color: string, aspect = 1) {
    ctx.save();
    ctx.translate(x, z);
    ctx.scale(r, r * aspect);

    const grad = ctx.createRadialGradient(0, 0, 0, 0, 0, 1);
    grad.addColorStop(0, color);
    grad.addColorStop(1, `${color.slice(0, 7)}00`);
    ctx.fillStyle = grad;
    ctx.fillRect(-1, -1, 2, 2);
    ctx.restore();
  }

  for (let i = 0; i < 3500; i++) {
    patch(
      random() * 148 - 74,
      random() * 170 - 114,
      random() * 7 + 1,
      random() > 0.5 ? "#303f722a" : "#e3efff3d",
      0.45
    );
  }

  ctx.save();
  ctx.lineCap = ctx.lineJoin = "round";

  function stroke(path: Path2D, width: number, color: string) {
    ctx.strokeStyle = color;
    ctx.lineWidth = width;
    ctx.stroke(path);
  }

  // Trampled earth runs from each gate to the next landmark. Interrupt
  // the edges with drifts, leaving narrow wheel ruts in the packed snow.
  function trail(curve: string, width: number) {
    const path = new Path2D(curve);
    stroke(path, width * 1.24, "#76697e38");
    stroke(path, width * 1.08, "#65566854");
    stroke(path, width * 0.95, "#836054c8");
    stroke(path, width * 0.78, "#a7754ae8");

    for (let i = 0; i < 26; i++) {
      ctx.setLineDash([0.06 + random() * 0.7, 0.76 + random() * 1.84, 0.1, 1.63 + random()]);
      ctx.lineDashOffset = random() * 12;
      stroke(path, width * (0.4 + random() * 0.76), i % 2 ? "#50353510" : "#e8e5e82a");
    }

    ctx.setLineDash([]);
  }

  trail("M-40 7 C-33 7 -35 26 -19 21 S-5 22 0 23 C11 22 24 24 28 7", 2.86);
  trail("M0 -15 Q13 -15 14 -22 M0 -15 Q-13 -15 -14 -22 M-18 9 Q0 10 18 9", 2.56);
  trail(
    "M28 7 Q26 -2 28 -18 T28 -34 C28 -44 15 -40 14 -54 L14 -65 Q14 -75 4 -75 " +
      "M14 -70 Q18 -74 27 -73 M14 -54 C-4 -50 -12 -53 -14 -90",
    3.24
  );
  trail("M0 -20 C-0.68 -10 0.71 7 0 16 C-0.48 24 0 36 -1 57", 4.25);

  for (const side of [-1, 1]) {
    for (let z = -17; z < 55; z += 0.17) {
      const x = side * (0.92 + 0.065 * Math.sin(z)) + 0.23 * Math.sin(z * 0.44);
      patch(x, z, 0.16 + random() * 0.16, "#4f393c62");

      const edge = side * (1.36 + random() * 1.75);
      patch(edge, z, 0.14 + random() * 0.66, "#bbd2f570", 1.3);
    }
  }

  ctx.restore();

  const map = new CanvasTexture(canvas);
  map.colorSpace = SRGBColorSpace;
  const mesh = new Mesh(new PlaneGeometry(2048 / 12, 2048 / 12), new MeshLambertMaterial({ map }));
  mesh.receiveShadow = true;
  mesh.rotation.x = -Math.PI / 2;
  mesh.position.z = -28;

  // Extend beneath the distant mountain ring when flying over the pass.
  const horizon = new Mesh(new PlaneGeometry(400, 400), new MeshBasicMaterial({ color: 0x657aa8 }));
  horizon.position.z = -0.15;
  mesh.add(horizon);

  return {
    mesh,
    shadow: (x: number, z: number, r: number) => patch(x, z, r, "#0f163cea"),
    warm: (x: number, z: number, r: number) => patch(x, z, r, "#ffab50f7"),
  };
}

// Broken ridgelines in three overlapping bands. The high peaks frame the
// valley, leaving a saddle above the keep.
export function mountains() {
  const random = randomSequence(8273);
  const positions: number[] = [];
  const colors: number[] = [];
  const indices: number[] = [];
  const color = new Color();

  for (let layer = 0; layer < 3; layer++) {
    const count = 180;

    for (let j = 0; j <= 16; j++) {
      for (let i = 0; i <= count; i++) {
        const a = (i / count) * Math.PI * 2;
        const x = Math.sin(a);
        const z = -Math.cos(a);

        const ridge =
          Math.abs(Math.sin(7 * a + layer * 4)) +
          0.45 * Math.sin(19 * a + layer) +
          0.15 * Math.cos(41 * a);
        const height = (16 + 10 * ridge + layer * 4) * (1 - 0.57 * Math.exp(-10 * x * x));
        const t = j / 16;
        const radius = 67 + layer * 12 + t * 18 + Math.sin(33 * a) * 2 + random() * 2;
        positions.push(x * radius, (height + 3) * t + random() * 1.6 - 3, z * radius * 1.48);

        const shade =
          t > 0.76 + random() * 0.2 ? 0xb3caf0 : t > 0.53 + random() * 0.2 ? 0x41558a : 0x142044;
        color.setHex(shade).multiplyScalar(0.55 + random() * 0.7);
        colors.push(color.r, color.g, color.b);

        if (i && j) {
          const v = positions.length / 3 - 1;
          indices.push(v - count - 2, v - 1, v, v - count - 2, v, v - count - 1);
        }
      }
    }
  }

  const geometry = new BufferGeometry();
  geometry.setAttribute("position", new Float32BufferAttribute(positions, 3));
  geometry.setAttribute("color", new Float32BufferAttribute(colors, 3));
  geometry.setIndex(indices);
  geometry.computeVertexNormals();

  return new Mesh(
    geometry,
    new MeshLambertMaterial({ side: DoubleSide, flatShading: true, vertexColors: true })
  );
}
