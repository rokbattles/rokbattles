import {
  AdditiveBlending,
  BoxGeometry,
  type BufferGeometry,
  CanvasTexture,
  Color,
  ConeGeometry,
  CylinderGeometry,
  Group,
  InstancedMesh,
  type Matrix4,
  Mesh,
  MeshBasicMaterial,
  MeshLambertMaterial,
  Object3D,
  OctahedronGeometry,
  PlaneGeometry,
  Points,
  SRGBColorSpace,
} from "three";

// The same hand-built relief wraps every wall and tower. Alternating joints
// and a narrow highlight at the top of each course catch the moonlight.
function masonry() {
  const canvas = document.createElement("canvas");
  canvas.width = 768;
  canvas.height = 384;
  const ctx = canvas.getContext("2d");
  const random = randomSequence(307);

  ctx.fillStyle = "#9198ae";
  ctx.fillRect(0, 0, 768, 384);

  for (let row = 0; row < 12; row++) {
    for (let i = 0; i < 12; i++) {
      const x = i * 64 - (row % 2) * 32;
      const y = row * 32;
      const tone = 223 + Math.floor(random() * 27);

      for (const start of [x, x + 768]) {
        ctx.fillStyle = `rgb(${tone},${tone + 2},${tone + 5})`;
        ctx.fillRect(start + 1, y + 1, 62, 30);
        ctx.fillStyle = "#ffffffa8";
        ctx.fillRect(start + 1, y + 1, 62, 2);
        ctx.fillStyle = "#37355333";
        ctx.fillRect(start + 1, y + 28, 62, 3);
      }
    }
  }

  const gradient = ctx.createLinearGradient(0, 0, 0, 384);
  gradient.addColorStop(0, "#151a4659");
  gradient.addColorStop(0.18, "#24255100");
  gradient.addColorStop(0.65, "#24255100");
  gradient.addColorStop(1, "#1016326b");

  ctx.fillStyle = gradient;
  ctx.fillRect(0, 0, 768, 384);

  const texture = new CanvasTexture(canvas);
  texture.colorSpace = SRGBColorSpace;

  return new MeshLambertMaterial({ map: texture, flatShading: true });
}

function glowMaterial() {
  const halo = document.createElement("canvas");
  halo.width = halo.height = 128;
  const ctx = halo.getContext("2d");

  const gradient = ctx.createRadialGradient(64, 64, 0, 64, 64, 64);
  for (const [stop, alpha] of [
    [0, 1],
    [0.08, 0.84],
    [0.22, 0.42],
    [0.45, 0.14],
    [0.75, 0.035],
    [1, 0],
  ]) {
    gradient.addColorStop(stop, `rgba(255,255,255,${alpha})`);
  }

  ctx.fillStyle = gradient;
  ctx.fillRect(0, 0, 128, 128);

  return new MeshBasicMaterial({
    map: new CanvasTexture(halo),
    transparent: true,
    depthWrite: false,
    blending: AdditiveBlending,
  });
}

type Batch = {
  shape: BufferGeometry;
  material: MeshBasicMaterial | MeshLambertMaterial;
  matrices: Matrix4[];
  colors: number[];
};

// Batch each shape into a single draw call per moving part or landscape section.
export function miniatures() {
  const stone = new MeshLambertMaterial({ flatShading: true });
  const brick = masonry();
  const light = new MeshBasicMaterial();
  const glow = glowMaterial();

  const box = new BoxGeometry();
  const tower = new CylinderGeometry(1, 1, 1, 12);
  const shapes = {
    box,
    tower,
    wall: box,
    turret: tower,
    taper: new CylinderGeometry(0.68, 1, 1, 10),
    spire: new ConeGeometry(1, 1, 10),
    pine: new ConeGeometry(1, 1, 6),
    gem: new OctahedronGeometry(),
    glow: new PlaneGeometry(),
  };

  const transform = new Object3D();
  const color = new Color();
  const batches = new Map<string, Batch>();

  function materialFor(shape: keyof typeof shapes, lit: boolean) {
    if (shape === "glow") return glow;
    if (shape === "wall" || shape === "turret") return brick;

    return lit ? light : stone;
  }

  function part(
    shape: keyof typeof shapes,
    tint: number,
    x: number,
    y: number,
    z: number,
    width: number,
    height: number,
    depth: number,
    roll = 0,
    yaw = 0,
    lit = false
  ) {
    const key = shape + lit;
    let batch = batches.get(key);

    if (!batch) {
      batch = { shape: shapes[shape], material: materialFor(shape, lit), matrices: [], colors: [] };
      batches.set(key, batch);
    }

    transform.position.set(x, y, z);
    transform.scale.set(width, height, depth);
    transform.rotation.set(0, yaw, roll, "YXZ");
    transform.updateMatrix();

    batch.matrices.push(transform.matrix.clone());
    color.setHex(tint);
    batch.colors.push(color.r, color.g, color.b);
  }

  function finish(x = 0, y = 0, z = 0) {
    const group = new Group();
    group.position.set(x, y, z);

    for (const { shape, material, matrices, colors } of batches.values()) {
      const mesh = new InstancedMesh(shape, material, matrices.length);

      if (material === brick || material === stone) {
        mesh.receiveShadow = true;
        // Moving parts are positioned in their own local coordinate systems.
        mesh.castShadow = x === 0 && y === 0 && z === 0;
      }

      for (let i = 0; i < matrices.length; i++) {
        mesh.setMatrixAt(i, matrices[i]);
        mesh.setColorAt(i, color.fromArray(colors, i * 3));
      }

      group.add(mesh);
    }

    batches.clear();

    return group;
  }

  function aura(x: number, y: number, z: number, size: number, tint = 0xff882e) {
    part("glow", tint, x, y, z, size, size, 1);
  }

  function lamp(x: number, y: number, z: number, size = 0.12, tint = 0xffdc88) {
    part("gem", tint, x, y, z, size, size * 1.45, size, 0, 0, true);
    aura(x, y, z + size, size * 11);
  }

  return { part, finish, lamp, aura };
}

export function randomSequence(seed: number) {
  let state = seed;

  return () => {
    state = (Math.imul(1664525, state) + 1013904223) >>> 0;
    return state / 4294967296;
  };
}

// Geometries, materials and the particle texture are shared across batches.
export function dispose(root: Object3D) {
  const resources = new Set<{ dispose(): void }>();

  root.traverse((object) => {
    if (object instanceof InstancedMesh) resources.add(object);

    if (object instanceof Mesh || object instanceof Points) {
      resources.add(object.geometry);
      resources.add(object.material);
      if (object.material.map) resources.add(object.material.map);
    }
  });

  for (const resource of resources) resource.dispose();
}
