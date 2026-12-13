import {
  AdditiveBlending,
  BufferAttribute,
  BufferGeometry,
  CanvasTexture,
  Mesh,
  MeshBasicMaterial,
  PlaneGeometry,
  Points,
  PointsMaterial,
  SRGBColorSpace,
} from "three";
import { randomSequence } from "./miniatures";

// A distant disc behind the ridgeline. The soft halo is in the same draw call.
export function winterMoon() {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 512;
  const ctx = canvas.getContext("2d");

  const light = ctx.createRadialGradient(256, 256, 0, 256, 256, 256);
  light.addColorStop(0, "#fffffd");
  light.addColorStop(0.197, "#fff5d6");
  light.addColorStop(0.202, "#fff0ce8f");
  light.addColorStop(0.26, "#ffedd84d");
  light.addColorStop(0.49, "#98ccff26");
  light.addColorStop(1, "#70aaff00");
  ctx.fillStyle = light;
  ctx.fillRect(0, 0, 512, 512);

  const map = new CanvasTexture(canvas);
  map.colorSpace = SRGBColorSpace;

  return new Mesh(
    new PlaneGeometry(46, 46),
    new MeshBasicMaterial({ map, transparent: true, depthWrite: false, fog: false })
  );
}

export function chimneySmoke(stacks: number[][], map: PointsMaterial["map"]) {
  const puffsPerStack = 8;
  const count = stacks.length * puffsPerStack;
  const positions = new Float32Array(count * 3);
  const colors = new Float32Array(count * 4).fill(1);

  const geometry = new BufferGeometry();
  geometry.setAttribute("position", new BufferAttribute(positions, 3));
  geometry.setAttribute("color", new BufferAttribute(colors, 4));

  const particles = new Points(
    geometry,
    new PointsMaterial({
      map,
      color: 0xbcc6e2,
      size: 1.32,
      vertexColors: true,
      transparent: true,
      depthWrite: false,
    })
  );
  particles.frustumCulled = false;

  return {
    particles,

    update(time: number) {
      stacks.forEach(([x, y, z], i) => {
        for (let j = 0; j < puffsPerStack; j++) {
          const n = i * puffsPerStack + j;
          const age = (time * 0.21 + i * 0.37 + j / puffsPerStack) % 1;
          const wind = 1.7 + 0.56 * Math.sin(time * 1.3 + i - age * 6);

          positions[n * 3] = x + age * age * wind;
          positions[n * 3 + 1] = y + age * 2.86;
          positions[n * 3 + 2] = z - age * 0.47;
          colors[n * 4 + 3] = 0.164 * Math.sin(Math.PI * Math.sqrt(age)) * (1 - age);
        }
      });

      geometry.attributes.position.needsUpdate = true;
      geometry.attributes.color.needsUpdate = true;
    },
  };
}

export function nightSky() {
  const canvas = document.createElement("canvas");
  canvas.width = 2048;
  canvas.height = 1280;
  const ctx = canvas.getContext("2d");
  const random = randomSequence(17);

  const sky = ctx.createLinearGradient(0, 0, 0, 900);
  sky.addColorStop(0, "#050d28");
  sky.addColorStop(0.38, "#112c5d");
  sky.addColorStop(0.66, "#576fb3");
  sky.addColorStop(0.88, "#ef9b91");
  sky.addColorStop(1, "#1e3256");
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, 2048, 1280);

  ctx.globalCompositeOperation = "lighter";
  for (let i = 0; i < 2048; i++) {
    const y = 245 + Math.sin(i * 0.004) * 98 + Math.sin(i * 0.0072) * 41;
    const curtain = ctx.createLinearGradient(0, y - 360, 0, y + 40);
    curtain.addColorStop(0, "#376bff00");
    curtain.addColorStop(0.52, "#425eff50");
    curtain.addColorStop(0.87, "#20e5ce99");
    curtain.addColorStop(1, "#20e5ce00");
    ctx.fillStyle = curtain;
    ctx.globalAlpha =
      (0.15 + random() * 0.07) * (1 + Math.cos(i * 0.0051)) * (1 + Math.sin(i * 0.13) * 0.09);
    ctx.fillRect(i, 0, 1, 800);
  }

  for (let i = 0; i < 2800; i++) {
    const x = random() * 2048;
    const y = random() * 700;
    const r = random() ** 6 * 2 + 0.38;

    ctx.globalAlpha = random() * (1 - y / 800);
    ctx.fillStyle = "#fff2cc";
    ctx.beginPath();
    ctx.arc(x, y, r, 0, Math.PI * 2);
    ctx.fill();

    if (r > 2) {
      ctx.fillRect(x - 0.6, y - 8, 1.2, 16);
      ctx.fillRect(x - 6, y - 0.6, 12, 1.2);

      const halo = ctx.createRadialGradient(x, y, 0, x, y, 18);
      halo.addColorStop(0, "#69baff9a");
      halo.addColorStop(1, "#69baff00");
      ctx.fillStyle = halo;
      ctx.fillRect(x - 18, y - 18, 36, 36);
    }
  }

  const texture = new CanvasTexture(canvas);
  texture.colorSpace = SRGBColorSpace;

  return texture;
}

export function snowfall() {
  const random = randomSequence(131);
  const positions = new Float32Array(1100 * 3);

  for (let i = 0; i < positions.length; i += 3) {
    positions[i] = random() * 40 - 20;
    positions[i + 1] = random() * 22 - 11;
    positions[i + 2] = -random() * 24 - 1;
  }

  const geometry = new BufferGeometry();
  geometry.setAttribute("position", new BufferAttribute(positions, 3));

  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 32;
  const ctx = canvas.getContext("2d");

  const grad = ctx.createRadialGradient(16, 16, 0, 16, 16, 16);
  grad.addColorStop(0, "#fff");
  grad.addColorStop(0.36, "#ffffffd9");
  grad.addColorStop(1, "#ffffff00");
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, 32, 32);

  const map = new CanvasTexture(canvas);
  const flakes = new Points(
    geometry,
    new PointsMaterial({
      map,
      size: 0.065,
      transparent: true,
      opacity: 0.82,
      depthWrite: false,
      blending: AdditiveBlending,
    })
  );

  return {
    flakes,

    update(time: number, dt: number) {
      for (let i = 0; i < positions.length; i += 3) {
        positions[i] += dt * (0.15 + 0.34 * Math.sin(time + i));
        positions[i + 1] -= dt * (0.64 + (i % 7) * 0.12);

        if (positions[i + 1] < -11) {
          positions[i + 1] += 22;
          positions[i] = random() * 40 - 20;
        }
      }

      geometry.attributes.position.needsUpdate = true;
    },
  };
}

// Burst particles follow ballistic arcs. Each successive point samples the
// same path slightly earlier, forming a short fading trail.
export function celebration(map: PointsMaterial["map"]) {
  const random = randomSequence(311);
  const trail = 14;
  const starsPerBurst = 54;
  const bursts = [
    { x: -1, y: 15.4, color: [1, 0.52, 0.07] },
    { x: 0.83, y: 16.7, color: [0.03, 0.63, 1] },
    { x: -0.79, y: 14.3, color: [1, 0.08, 0.17] },
    { x: 1, y: 15, color: [1, 0.51, 0.06] },
  ];

  const stars = Array.from({ length: bursts.length * starsPerBurst }, (_, index) => {
    const angle = random() * Math.PI * 2;
    const speed = 3.8 + random() * 4.3;

    return {
      dx: Math.cos(angle) * speed,
      dy: Math.sin(angle) * speed,
      dz: random() * 4 - 2,
      burst: Math.floor(index / starsPerBurst),
    };
  });

  const positions = new Float32Array(stars.length * trail * 3);
  const colors = new Float32Array(stars.length * trail * 4);

  const geometry = new BufferGeometry();
  geometry.setAttribute("position", new BufferAttribute(positions, 3));
  geometry.setAttribute("color", new BufferAttribute(colors, 4));

  const particles = new Points(
    geometry,
    new PointsMaterial({
      map,
      vertexColors: true,
      blending: AdditiveBlending,
      transparent: true,
      size: 0.36,
      fog: false,
      depthWrite: false,
    })
  );
  particles.frustumCulled = false;

  return {
    particles,

    update(time: number, aspect: number) {
      const width = Math.min(14.5, aspect * 8.75);

      stars.forEach(({ dx, dy, dz, burst }, i) => {
        const age = (time + burst * 0.96) % 3.84;
        const { x, y, color } = bursts[burst];

        for (let j = 0; j < trail; j++) {
          const n = i * trail + j;
          const t = Math.max(0, age - j * 0.016);

          positions[n * 3] = -14 + x * width + dx * t;
          positions[n * 3 + 1] = y + dy * t - 3.2 * t * t;
          positions[n * 3 + 2] = -96 + dz * t;

          colors[n * 4] = color[0];
          colors[n * 4 + 1] = color[1];
          colors[n * 4 + 2] = color[2];
          colors[n * 4 + 3] = Math.max(0, 1 - age / 1.85) * (1 - j / trail);
        }
      });

      geometry.attributes.position.needsUpdate = true;
      geometry.attributes.color.needsUpdate = true;
    },
  };
}

// A short shower of sparks at the activated landmark, in world coordinates.
export function sparks(map: PointsMaterial["map"]) {
  const random = randomSequence(946);
  const velocities = Array.from({ length: 96 }, () => {
    const angle = random() * Math.PI * 2;
    const speed = 1 + random() * 3;

    return [Math.cos(angle) * speed, 2 + random() * 6, Math.sin(angle) * speed];
  });

  const positions = new Float32Array(velocities.length * 3);

  const geometry = new BufferGeometry();
  geometry.setAttribute("position", new BufferAttribute(positions, 3));

  const particles = new Points(
    geometry,
    new PointsMaterial({
      map,
      transparent: true,
      depthWrite: false,
      blending: AdditiveBlending,
      size: 0.19,
    })
  );
  particles.frustumCulled = false;
  particles.visible = false;

  return {
    particles,

    update(age: number) {
      particles.visible = age < 1;
      if (!particles.visible) return;

      velocities.forEach(([x, y, z], i) => {
        positions[i * 3] = x * age;
        positions[i * 3 + 1] = y * age - 4.9 * age * age;
        positions[i * 3 + 2] = z * age;
      });

      geometry.attributes.position.needsUpdate = true;
      particles.material.opacity = 1 - age * age;
    },
  };
}
