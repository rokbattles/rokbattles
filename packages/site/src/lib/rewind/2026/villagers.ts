import {
  AdditiveBlending,
  BoxGeometry,
  BufferAttribute,
  BufferGeometry,
  CatmullRomCurve3,
  Color,
  CylinderGeometry,
  DynamicDrawUsage,
  InstancedMesh,
  MeshBasicMaterial,
  MeshLambertMaterial,
  Object3D,
  PlaneGeometry,
  Points,
  PointsMaterial,
  type Scene,
  SphereGeometry,
  type Texture,
  Vector3,
} from "three";
import { type VillagerRoute, villagerRoutes } from "./villager-routes";

const cream = 0xffedca;
const leather = 0x623631;
const boots = 0x352137;

// A tight turn takes time even when it covers very little ground. Sample
// distance and heading once so boots can follow the path at a steady stride.
function followRoute({ points, speed, start }: VillagerRoute) {
  const path = new CatmullRomCurve3(
    points.map(([x, z]) => new Vector3(x, 0, z)),
    true
  );

  const length = path.getLength();
  const divisions = Math.ceil(length / 0.14);
  const positions = path.getSpacedPoints(divisions);
  const forward = new Vector3();

  let duration = 0;
  let heading = 0;

  const samples = positions.map((position, i) => {
    forward.subVectors(positions[(i + 1) % divisions], positions[(i + divisions - 1) % divisions]);
    const angle = Math.atan2(forward.x, forward.z);
    const turn = Math.atan2(Math.sin(angle - heading), Math.cos(angle - heading));

    heading += turn;
    if (i > 0) duration += Math.hypot(length / (speed * divisions), turn / 3);

    return { position, heading, at: duration };
  });

  let index = 0;

  return (time: number, root: Object3D) => {
    const elapsed = time + duration * start;
    const local = elapsed % duration;

    if (local < samples[index].at) index = 0;
    while (samples[index + 1].at <= local) index++;

    const current = samples[index];
    const next = samples[index + 1];
    const t = (local - current.at) / (next.at - current.at);

    root.position.lerpVectors(current.position, next.position, t);
    root.rotation.y = current.heading + (next.heading - current.heading) * t;

    return (Math.floor(elapsed / duration) + (index + t) / divisions) * length;
  };
}

function joint(parent: Object3D, x: number, y: number, z: number) {
  const node = new Object3D();
  node.position.set(x, y, z);
  parent.add(node);

  return node;
}

// Bones drive the motion, while all villagers share one draw per shape.
export function villagers(scene: Scene, softDot: Texture) {
  const cloth = new MeshLambertMaterial({ flatShading: true });
  const light = new MeshBasicMaterial({ color: 0xffed95 });
  const lamps: Object3D[] = [];
  const shade = new MeshBasicMaterial({
    map: softDot,
    transparent: true,
    depthWrite: false,
    opacity: 0.72,
  });

  const round = new SphereGeometry(0.5, 10, 7);
  const plane = new PlaneGeometry();
  const shapes = {
    box: [new BoxGeometry(), cloth],
    oval: [round, cloth],
    band: [new CylinderGeometry(0.5, 0.5, 1, 10), cloth],
    coat: [new CylinderGeometry(0.35, 0.5, 1, 10), cloth],
    glass: [new CylinderGeometry(0.5, 0.45, 1, 6), light],
    shadow: [plane, shade],
  } as const;

  type Shape = keyof typeof shapes;
  const parts = new Map<Shape, { node: Object3D; color: number }[]>();

  function part(
    parent: Object3D,
    shape: Shape,
    color: number,
    x: number,
    y: number,
    z: number,
    width: number,
    height: number,
    depth: number
  ) {
    const node = joint(parent, x, y, z);
    node.scale.set(width, height, depth);

    if (!parts.has(shape)) parts.set(shape, []);
    parts.get(shape).push({ node, color });

    return node;
  }

  function walker(route: VillagerRoute) {
    const move = followRoute(route);
    const { outfit, cargo, scale, start } = route;
    const { coat, scarf, skin, hair } = outfit;

    const root = new Object3D();
    root.scale.setScalar(scale);
    part(root, "shadow", 0x130f2b, 0, 0.014, 0, 1.04, 0.76, 1).rotation.x = -Math.PI / 2;

    const body = joint(root, 0, 0.4, 0);
    part(body, "coat", coat, 0, 0.15, 0, 0.49, 0.45, 0.39);
    part(body, "band", cream, 0, -0.049, 0, 0.498, 0.055, 0.39);
    part(body, "band", leather, 0, 0.095, 0, 0.45, 0.068, 0.36);
    part(body, "box", 0xffca65, 0, 0.095, 0.18, 0.096, 0.074, 0.027);
    part(body, "band", scarf, 0, 0.355, 0, 0.47, 0.131, 0.43);
    part(body, "box", scarf, -0.106, 0.252, 0.196, 0.103, 0.22, 0.047).rotation.z = -0.22;

    const head = joint(body, 0, 0.56, 0.012);
    part(head, "oval", hair, 0, 0.026, -0.038, 0.53, 0.52, 0.495);
    part(head, "oval", skin, 0, -0.01, 0.042, 0.488, 0.443, 0.445);
    part(head, "oval", skin, 0, -0.063, 0.259, 0.088, 0.084, 0.082);
    part(head, "oval", coat, 0, 0.18, -0.023, 0.56, 0.355, 0.55);
    part(head, "band", cream, 0, 0.124, 0, 0.592, 0.096, 0.586);
    part(head, "oval", cream, 0, 0.376, -0.098, 0.143, 0.14, 0.143);

    if (cargo === "pack") {
      part(body, "box", leather, 0, 0.17, -0.238, 0.34, 0.364, 0.186);
      part(body, "oval", 0xc78e53, 0, 0.325, -0.27, 0.45, 0.162, 0.19);
      part(body, "box", 0xedb752, 0, 0.17, -0.338, 0.058, 0.313, 0.03);
    }

    if (cargo === "gift") {
      part(body, "box", scarf, 0, 0.135, 0.336, 0.395, 0.312, 0.31);
      part(body, "box", coat, 0, 0.135, 0.336, 0.069, 0.326, 0.328);
      part(body, "box", coat, 0, 0.135, 0.336, 0.41, 0.065, 0.326);
    }

    const limbs = [-1, 1].map((side) => {
      part(head, "oval", hair, side * 0.218, 0.014, 0.095, 0.091, 0.22, 0.146);
      const eye = part(head, "oval", 0x251830, side * 0.098, -0.021, 0.241, 0.043, 0.063, 0.035);

      const arm = joint(body, side * 0.199, 0.26, 0);
      arm.rotation.z = side * 0.146;
      part(arm, "oval", coat, 0, -0.111, 0, 0.16, 0.353, 0.164);
      part(arm, "band", cream, 0, -0.228, 0, 0.147, 0.058, 0.151);
      part(arm, "oval", leather, 0, -0.302, 0.012, 0.154, 0.155, 0.158);

      const lamp = cargo === "lantern" && side === 1 ? joint(arm, 0, -0.301, 0.05) : null;
      if (lamp) {
        part(lamp, "band", leather, 0, -0.069, 0, 0.02, 0.14, 0.02);
        lamps.push(part(lamp, "glass", 0xffffff, 0, -0.214, 0, 0.157, 0.174, 0.157));

        for (const y of [-0.12, -0.314]) {
          part(lamp, "band", leather, 0, y, 0, 0.186, 0.044, 0.186);
        }
      }

      const leg = part(root, "band", 0x353353, side * 0.104, 0.24, 0, 0.155, 0.32, 0.15);
      const foot = part(root, "box", boots, side * 0.104, 0.077, 0.025, 0.177, 0.154, 0.256);

      return { side, eye, arm, lamp, leg, foot };
    });

    return (time: number) => {
      const distance = move(time, root);
      const step = distance / (0.78 * scale);
      const phase = step * Math.PI * 2;
      const swing = Math.cos(phase);

      body.position.y = 0.4 + 0.034 * (1 - swing * swing);
      body.rotation.set(0.038, 0.09 * swing, 0.049 * Math.sin(phase));
      head.rotation.y = 0.25 * Math.sin(time * 1.8 + start * 9) - body.rotation.y;

      for (const { side, eye, arm, lamp, leg, foot } of limbs) {
        eye.scale.y = (time + 6 * start) % 4.3 < 0.098 ? 0.01 : 0.063;
        arm.rotation.x =
          cargo === "gift" ? -1.23 : lamp ? -0.84 + 0.08 * swing : side * 0.58 * swing;

        if (lamp) {
          lamp.rotation.x = -arm.rotation.x + 0.14 * Math.sin(phase);
          lamp.rotation.z = -arm.rotation.z;
        }

        // Keep one boot planted through its half-stride, then lift for the return.
        const t = (step + (side === 1 ? 0 : 0.5)) % 1;
        const lift = t < 0.5 ? 0 : Math.sin((t - 0.5) * Math.PI * 2);
        const reach = t < 0.5 ? 0.195 - t * 0.78 : -Math.cos((t - 0.5) * Math.PI * 2) * 0.195;
        foot.position.set(side * 0.104, 0.077 + lift * 0.104, reach + 0.025);
        foot.rotation.x = -lift * 0.21;

        const height = body.position.y - foot.position.y;
        leg.position.set(side * 0.104, body.position.y - height / 2, reach / 2);
        leg.scale.y = Math.hypot(height, reach) + 0.055;
        leg.rotation.x = -Math.atan2(reach, height);
      }

      root.updateMatrixWorld();
    };
  }

  const walks = villagerRoutes.map(walker);

  // Each halo follows just the glass centre. A point sprite always faces the
  // camera, including when the holder turns or swings the lantern sideways.
  const centers = new BufferAttribute(new Float32Array(lamps.length * 3), 3);
  const glow = new Points(
    new BufferGeometry().setAttribute("position", centers),
    new PointsMaterial({
      map: softDot,
      color: 0xffa342,
      size: 1.48,
      transparent: true,
      opacity: 0.55,
      depthWrite: false,
      blending: AdditiveBlending,
    })
  );
  glow.frustumCulled = false;
  scene.add(glow);

  const color = new Color();
  const batches = Array.from(parts, ([key, entries]) => {
    const [geometry, material] = shapes[key];
    const mesh = new InstancedMesh(geometry, material, entries.length);
    mesh.instanceMatrix.setUsage(DynamicDrawUsage);
    mesh.frustumCulled = false;

    entries.forEach((entry, i) => {
      mesh.setColorAt(i, color.setHex(entry.color));
    });

    scene.add(mesh);

    return { mesh, entries };
  });

  return (time: number) => {
    for (const walk of walks) walk(time);

    lamps.forEach((lamp, i) => {
      const position = lamp.matrixWorld.elements;
      centers.setXYZ(i, position[12], position[13], position[14]);
    });
    centers.needsUpdate = true;

    for (const { mesh, entries } of batches) {
      entries.forEach(({ node }, i) => {
        mesh.setMatrixAt(i, node.matrixWorld);
      });
      mesh.instanceMatrix.needsUpdate = true;
    }
  };
}
