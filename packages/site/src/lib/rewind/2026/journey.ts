import {
  DirectionalLight,
  FogExp2,
  HemisphereLight,
  PCFShadowMap,
  PerspectiveCamera,
  Scene,
  Vector2,
  Vector3,
  WebGLRenderer,
} from "three";
import { beacons, chapters, finale } from "./chapters";
import { kingdom } from "./kingdom";
import { dispose } from "./miniatures";
import { celebration, chimneySmoke, nightSky, snowfall, sparks, winterMoon } from "./sky";
import { villagers } from "./villagers";

function addLighting(scene: Scene) {
  const moon = new DirectionalLight(0xc9dcff, 2.18);
  moon.position.set(-72, 126, -4);
  moon.target.position.set(0, 0, -40);
  moon.castShadow = true;
  moon.shadow.mapSize.set(2048, 2048);
  moon.shadow.normalBias = 0.075;
  moon.shadow.bias = -0.00025;
  Object.assign(moon.shadow.camera, {
    left: -98,
    right: 98,
    top: 82,
    bottom: -82,
    near: 25,
    far: 255,
  });
  moon.shadow.camera.updateProjectionMatrix();
  scene.add(moon, moon.target);

  const rim = new DirectionalLight(0xffd49d, 2.5);
  rim.position.set(5, 6, -9);
  scene.add(rim);

  return moon;
}

export function startJourney(
  canvas: HTMLCanvasElement,
  context: WebGL2RenderingContext,
  markers: HTMLElement
) {
  const renderer = new WebGLRenderer({ canvas, context });

  // Bake the valley's shadows on the first frame. Moving props don't cast,
  // so camera motion never requires another pass over the whole kingdom.
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = PCFShadowMap;
  renderer.shadowMap.autoUpdate = false;
  renderer.shadowMap.needsUpdate = true;

  const scene = new Scene();
  const camera = new PerspectiveCamera(48, 1, 0.15, 195);
  const sky = nightSky();
  scene.background = sky;
  scene.fog = new FogExp2(0x4c6296, 0.012);
  scene.add(camera, new HemisphereLight(0xb7d4ff, 0xffac9e, 1.62));
  const moon = addLighting(scene);

  const world = kingdom(scene);
  const snow = snowfall();
  const softDot = snow.flakes.material.map;
  const walk = villagers(scene, softDot);
  const disc = winterMoon();
  const smoke = chimneySmoke(world.chimneys, softDot);
  scene.add(disc, smoke.particles);
  camera.add(snow.flakes);

  const fireworks = celebration(softDot);
  const burst = sparks(softDot);
  scene.add(fireworks.particles, burst.particles);

  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const pointer = new Vector2();
  const follow = new Vector2();
  const look = new Vector2();
  const target = new Vector3();
  const origin = new Vector3();
  const point = new Vector3();

  let from = 0;
  let to = 0;
  let progress = 1;
  let onArrival: () => void;

  let time = 0;
  let previous = 0;
  let sparkAge = 1;
  let beaconMask = 0;
  let dirty = true;

  function resize() {
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    if (!width || !height) return;

    dirty = true;
    camera.aspect = width / height;

    // Crop the star field to preserve round stars on portrait and ultrawide screens.
    const ratio = camera.aspect / 1.6;
    sky.repeat.set(Math.min(1, ratio), Math.min(1, 1 / ratio));
    sky.offset.set((1 - sky.repeat.x) * 0.5, (1 - sky.repeat.y) * 0.5);
    camera.fov = camera.aspect < 1 ? 57 : 48;
    camera.updateProjectionMatrix();

    const spacing = Math.min(3.5, 3.8 * camera.aspect);
    world.fires.forEach(({ bowl }, i) => {
      bowl.position.x = 4 + (i - 1) * spacing;
      bowl.scale.setScalar(Math.min(1, spacing * 0.4));
    });

    renderer.setPixelRatio(
      Math.min(1.75, devicePixelRatio, Math.sqrt(2_100_000 / (width * height)))
    );
    renderer.setSize(width, height, false);
  }

  function updateLook(dt: number) {
    // Two damped steps keep velocity continuous when the pointer leaves.
    // Cap the time step so a slow frame or tab switch cannot snap it home.
    const ease = 1 - Math.exp(-Math.min(dt, 0.055) * (pointer.lengthSq() ? 15 : 7));

    if (reduced.matches) {
      follow.set(0, 0);
      look.set(0, 0);
    } else {
      follow.lerp(pointer, ease);
      look.lerp(follow, ease);
    }
  }

  function updateCamera(t: number) {
    const start = chapters[from];
    const end = chapters[to];
    const arc = from === finale && to === 0 ? 32 : chapters[Math.max(from, to)].arc;
    const drift = reduced.matches ? 0 : Math.sin(time * 0.48) * 0.09;

    camera.position.lerpVectors(origin.fromArray(start.at), target.fromArray(end.at), t);
    const altitude = Math.sin(t * Math.PI) * arc;
    camera.position.y += altitude + drift;

    // Cross the eastern wall before descending past its corner tower.
    if (Math.max(from, to) === 4) camera.position.x += altitude * 0.55;

    const pitch = start.pitch + (end.pitch - start.pitch) * t - 0.032 * altitude;
    const yaw = (start.yaw ?? 0) * (1 - t) + (end.yaw ?? 0) * t;
    camera.rotation.set(
      pitch - look.y * 0.033,
      yaw - look.x * 0.045 * Math.min(1, camera.aspect) + drift * 0.035,
      0,
      "YXZ"
    );
    camera.updateMatrixWorld();

    disc.position.set(64, 20, -135).add(camera.position);
    disc.quaternion.copy(camera.quaternion);
  }

  function updateWorld(step: number, openingChest: boolean, dt: number) {
    smoke.update(time);
    walk(time);
    world.peaks.position.copy(camera.position);
    world.peaks.position.y = 0;

    const open = Math.min(1, Math.max(0, (step - 1) * 3));
    world.gates[0].rotation.y = open * 1.56;
    world.gates[1].rotation.y = -open * 1.56;
    world.mill.rotation.z = -time * 0.44;

    const reveal = openingChest
      ? Math.min(1, progress * 6)
      : Math.min(1, Math.max(0, (step - 2) * 8));
    world.lid.rotation.x = -reveal * 1.88;
    world.treasure.visible = reveal > 0;
    world.treasure.scale.y = 1 + reveal;

    sparkAge = reduced.matches ? 1 : sparkAge + dt;
    burst.update(sparkAge);

    fireworks.particles.visible = step > finale - 0.1 && !reduced.matches;
    if (fireworks.particles.visible) fireworks.update(time, camera.aspect);

    for (const [i, { fire }] of world.fires.entries()) {
      fire.visible = Boolean(beaconMask & (1 << i));
      fire.scale.y = 1 + 0.12 * Math.sin(time * 9 + i);
    }
  }

  function positionMarkers() {
    const { focus } = chapters[to];
    if (!focus) return;

    for (let i = 0; i < markers.children.length; i++) {
      const element = markers.children[i] as HTMLElement;
      point.fromArray(focus);

      if (to === beacons && markers.children.length === world.fires.length) {
        const bowl = world.fires[i].bowl;
        point.copy(bowl.position);
        point.y = 2.8 * bowl.scale.y;
      }

      point.project(camera);
      element.style.left = `${50 + point.x * 50}%`;
      element.style.top = `${50 - point.y * 50}%`;
    }
  }

  function frame(now: number) {
    const dt = Math.min((now - previous) / 1000, 0.45);
    previous = now;

    if (reduced.matches && !dirty && progress === 1) return;

    dirty = false;
    if (!reduced.matches) time += dt;

    // Let the chest open before the camera rises above the town.
    const moving = progress < 1;
    const openingChest = from === 2 && to === 3;
    const duration = openingChest ? 2.85 : to === 1 ? 2.6 : 2.15;
    if (moving) progress = reduced.matches ? 1 : Math.min(1, progress + dt / duration);

    const flight = openingChest ? Math.max(0, (progress - 0.23) / 0.77) : progress;
    const t = flight * flight * (3 - 2 * flight);

    updateLook(dt);
    updateCamera(t);
    updateWorld(from + (to - from) * t, openingChest, dt);

    if (!moving) positionMarkers();
    if (!reduced.matches) snow.update(time, dt);

    renderer.render(scene, camera);

    if (moving && progress === 1) {
      dirty = true;
      onArrival();
    }
  }

  // A reduced-motion scene only redraws after an interaction or resize.
  function invalidate() {
    dirty = true;
  }

  resize();

  const observer = new ResizeObserver(resize);
  observer.observe(canvas);

  const changes = new MutationObserver(invalidate);
  changes.observe(markers, { childList: true });
  reduced.addEventListener("change", invalidate);
  renderer.setAnimationLoop(frame);

  return {
    travel(index: number, arrive: () => void) {
      from = to;
      to = index;

      const { focus } = chapters[from];
      if (to > from && focus) {
        sparkAge = 0;
        burst.particles.position.fromArray(focus);
        burst.particles.material.color.setHex(from === 4 ? 0x46eaff : 0xffb538);
      }

      progress = 0;
      onArrival = arrive;
    },

    light(value: number) {
      beaconMask = value;
      dirty = true;
    },

    look(x: number, y: number) {
      pointer.set(x, y);
    },

    destroy() {
      observer.disconnect();
      changes.disconnect();
      reduced.removeEventListener("change", invalidate);
      renderer.setAnimationLoop(null);

      moon.shadow.dispose();
      sky.dispose();
      dispose(scene);
      renderer.dispose();
    },
  };
}
