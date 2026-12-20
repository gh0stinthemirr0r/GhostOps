<script lang="ts">
  // Chase Echoes-style hero scene: layered liquid ribbon swirls made of fine
  // striations, drifting wisps and a starfield, sitting behind the editor frame.
  import { onMount, onDestroy } from 'svelte';
  import * as THREE from 'three';
  import { cpuUsage, gpuUsage, alertSensors } from '$stores/telemetry';
  import { configureHDRenderer, createBloomComposer } from './cyberStudio';

  let container = $state<HTMLDivElement | null>(null);
  let rafId = 0;
  let renderer: THREE.WebGLRenderer | null = null;
  let observer: ResizeObserver | null = null;
  let onMouseMove: ((e: MouseEvent) => void) | null = null;
  const cleanupFns: (() => void)[] = [];

  let liveCpu = 12;
  let liveGpu = 10;
  let hasCritical = false;

  $effect(() => {
    liveCpu = $cpuUsage;
    liveGpu = $gpuUsage;
    hasCritical = $alertSensors.some(s => s.status === 'Critical');
  });

  // Compact 3D simplex noise (Ashima Arts)
  const noise = /* glsl */ `
    vec3 mod289(vec3 x) { return x - floor(x * (1.0 / 289.0)) * 289.0; }
    vec4 mod289(vec4 x) { return x - floor(x * (1.0 / 289.0)) * 289.0; }
    vec4 permute(vec4 x) { return mod289(((x * 34.0) + 1.0) * x); }
    vec4 taylorInvSqrt(vec4 r) { return 1.79284291400159 - 0.85373472095314 * r; }
    float snoise(vec3 v) {
      const vec2 C = vec2(1.0 / 6.0, 1.0 / 3.0);
      const vec4 D = vec4(0.0, 0.5, 1.0, 2.0);
      vec3 i = floor(v + dot(v, C.yyy));
      vec3 x0 = v - i + dot(i, C.xxx);
      vec3 g = step(x0.yzx, x0.xyz);
      vec3 l = 1.0 - g;
      vec3 i1 = min(g.xyz, l.zxy);
      vec3 i2 = max(g.xyz, l.zxy);
      vec3 x1 = x0 - i1 + C.xxx;
      vec3 x2 = x0 - i2 + C.yyy;
      vec3 x3 = x0 - D.yyy;
      i = mod289(i);
      vec4 p = permute(permute(permute(
                i.z + vec4(0.0, i1.z, i2.z, 1.0))
              + i.y + vec4(0.0, i1.y, i2.y, 1.0))
              + i.x + vec4(0.0, i1.x, i2.x, 1.0));
      vec3 ns = 0.142857142857 * D.wyz - D.xzx;
      vec4 j = p - 49.0 * floor(p * ns.z * ns.z);
      vec4 x_ = floor(j * ns.z);
      vec4 y_ = floor(j - 7.0 * x_);
      vec4 x = x_ * ns.x + ns.yyyy;
      vec4 y = y_ * ns.x + ns.yyyy;
      vec4 h = 1.0 - abs(x) - abs(y);
      vec4 b0 = vec4(x.xy, y.xy);
      vec4 b1 = vec4(x.zw, y.zw);
      vec4 s0 = floor(b0) * 2.0 + 1.0;
      vec4 s1 = floor(b1) * 2.0 + 1.0;
      vec4 sh = -step(h, vec4(0.0));
      vec4 a0 = b0.xzyw + s0.xzyw * sh.xxyy;
      vec4 a1 = b1.xzyw + s1.xzyw * sh.zzww;
      vec3 p0 = vec3(a0.xy, h.x);
      vec3 p1 = vec3(a0.zw, h.y);
      vec3 p2 = vec3(a1.xy, h.z);
      vec3 p3 = vec3(a1.zw, h.w);
      vec4 norm = taylorInvSqrt(vec4(dot(p0, p0), dot(p1, p1), dot(p2, p2), dot(p3, p3)));
      p0 *= norm.x; p1 *= norm.y; p2 *= norm.z; p3 *= norm.w;
      vec4 m = max(0.6 - vec4(dot(x0, x0), dot(x1, x1), dot(x2, x2), dot(x3, x3)), 0.0);
      m = m * m;
      return 42.0 * dot(m * m, vec4(dot(p0, x0), dot(p1, x1), dot(p2, x2), dot(p3, x3)));
    }
  `;

  const ribbonVert = /* glsl */ `
    uniform float uTime;
    uniform float uEnergy;
    uniform float uPhase;
    varying vec3 vWorldPos;
    varying vec2 vUv;
    varying float vDisp;
    ${noise}
    void main() {
      vUv = uv;
      vec3 q = position * 0.21 + vec3(uTime * 0.05 + uPhase, uTime * 0.03, uPhase * 2.0);
      float d = snoise(q) + 0.42 * snoise(q * 2.3 - vec3(0.0, uTime * 0.05, 0.0));
      vDisp = d;
      vec3 p = position + normal * d * (1.15 + uEnergy * 0.7);
      // Swirl: twist around the ring axis by a radius-dependent angle
      float a = 0.5 * sin(length(p.xy) * 0.55 - uTime * 0.12 + uPhase);
      float c = cos(a);
      float s = sin(a);
      p.xy = mat2(c, -s, s, c) * p.xy;
      vec4 wp = modelMatrix * vec4(p, 1.0);
      vWorldPos = wp.xyz;
      gl_Position = projectionMatrix * viewMatrix * wp;
    }
  `;

  const ribbonFrag = /* glsl */ `
    uniform float uTime;
    uniform float uAlert;
    uniform float uLines;
    uniform vec3 uColA;
    uniform vec3 uColB;
    uniform vec3 uColC;
    varying vec3 vWorldPos;
    varying vec2 vUv;
    varying float vDisp;
    void main() {
      vec3 N = normalize(cross(dFdx(vWorldPos), dFdy(vWorldPos)));
      vec3 V = normalize(cameraPosition - vWorldPos);
      if (dot(N, V) < 0.0) N = -N;
      float fres = pow(1.0 - dot(N, V), 2.2);

      // Fine striations running around the ring
      float stripe = smoothstep(0.25, 0.95, 0.5 + 0.5 * sin(vUv.y * 6.28318 * uLines + vDisp * 5.0));

      float hue = 0.5 + 0.5 * sin(vUv.x * 12.56636 + vDisp * 2.4 + uTime * 0.12);
      vec3 col = mix(uColA, uColB, hue);
      col = mix(col, uColC, smoothstep(0.55, 1.0, 0.5 + 0.5 * sin(vUv.y * 6.28318 + uTime * 0.2 + vDisp * 3.0)));
      col = mix(col, vec3(1.0, 0.42, 0.49), uAlert * 0.6);

      float spec = pow(max(dot(N, normalize(normalize(vec3(-0.4, 0.8, 0.6)) + V)), 0.0), 38.0);
      vec3 c = col * (0.015 + stripe * 0.2) * (0.3 + fres * 1.5) + col * fres * 0.09 + mix(col, vec3(1.0), 0.5) * spec * 0.28;
      float a = clamp((0.06 + stripe * 0.42) * (0.35 + fres) + spec * 0.6, 0.0, 1.0);
      gl_FragColor = vec4(c, a);
    }
  `;

  const wispVert = /* glsl */ `
    attribute float aT;
    attribute vec2 aSeed;
    uniform float uTime;
    uniform float uEnergy;
    varying float vAlpha;
    varying float vMix;
    void main() {
      float t = aT;
      float wave = sin(t * 4.0 + aSeed.x * 6.283 + uTime * 0.3) * 0.5
                 + sin(t * 9.0 - uTime * 0.45 + aSeed.y * 9.0) * 0.16;
      vec3 p = vec3(mix(-14.0, 14.0, t), (aSeed.x - 0.5) * 7.5 + wave, (aSeed.y - 0.5) * 5.0 - 3.0);
      float head = fract(t * 0.5 - uTime * (0.04 + aSeed.y * 0.06) * (1.0 + uEnergy) + aSeed.x * 7.0);
      vAlpha = smoothstep(0.0, 0.15, t) * (1.0 - smoothstep(0.85, 1.0, t)) * (0.06 + 0.94 * pow(head, 6.0));
      vMix = aSeed.y;
      gl_Position = projectionMatrix * modelViewMatrix * vec4(p, 1.0);
    }
  `;

  const wispFrag = /* glsl */ `
    varying float vAlpha;
    varying float vMix;
    void main() {
      vec3 c = mix(vec3(0.56, 0.83, 0.96), vec3(0.76, 0.65, 0.97), smoothstep(0.5, 1.0, vMix));
      gl_FragColor = vec4(c, vAlpha * 0.5);
    }
  `;

  onMount(() => {
    if (!container) return;

    try {
      const width = container.clientWidth || window.innerWidth;
      const height = container.clientHeight || window.innerHeight;

      const scene = new THREE.Scene();
      const camera = new THREE.PerspectiveCamera(42, width / height, 0.1, 100);
      camera.position.set(0, 0.2, 11.2);

      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false, powerPreference: 'high-performance' });
      configureHDRenderer(renderer, width, height);
      renderer.setClearColor(0x06090e, 1);
      container.appendChild(renderer.domElement);

      const shared = { uTime: { value: 0 }, uEnergy: { value: 0.2 }, uAlert: { value: 0 } };
      const rig = new THREE.Group();
      scene.add(rig);

      const makeRibbon = (
        radius: number, tube: number, flatten: number, phase: number, lines: number,
        a: number[], b: number[], c: number[]
      ) => {
        const geo = new THREE.TorusGeometry(radius, tube, 96, 320);
        const mat = new THREE.ShaderMaterial({
          vertexShader: ribbonVert,
          fragmentShader: ribbonFrag,
          uniforms: {
            ...shared,
            uPhase: { value: phase },
            uLines: { value: lines },
            uColA: { value: new THREE.Vector3(a[0], a[1], a[2]) },
            uColB: { value: new THREE.Vector3(b[0], b[1], b[2]) },
            uColC: { value: new THREE.Vector3(c[0], c[1], c[2]) },
          },
          transparent: true,
          depthWrite: false,
          depthTest: false,
          side: THREE.DoubleSide,
          blending: THREE.AdditiveBlending,
        });
        const mesh = new THREE.Mesh(geo, mat);
        mesh.scale.set(1, 1, flatten);
        mesh.frustumCulled = false;
        rig.add(mesh);
        cleanupFns.push(() => { geo.dispose(); mat.dispose(); });
        return mesh;
      };

      // Outer saucer: lavender -> ice, mint glints. Inner fold: ice -> mint, lavender glints.
      const outer = makeRibbon(4.7, 1.9, 0.42, 0.0, 56, [0.62, 0.38, 0.98], [0.25, 0.7, 0.98], [0.2, 0.95, 0.72]);
      outer.rotation.set(-1.18, 0, 0.1);
      const inner = makeRibbon(2.6, 1.25, 0.55, 2.4, 40, [0.25, 0.7, 0.98], [0.2, 0.95, 0.72], [0.62, 0.38, 0.98]);
      inner.rotation.set(-1.02, 0.25, -0.4);

      // Drifting wisps across the whole scene
      const LINES = 90;
      const SEG = 80;
      const vCount = LINES * SEG * 2;
      const fT = new Float32Array(vCount);
      const fSeed = new Float32Array(vCount * 2);
      let k = 0;
      for (let l = 0; l < LINES; l++) {
        const s1 = Math.random();
        const s2 = Math.random();
        for (let s = 0; s < SEG; s++) {
          for (let e = 0; e < 2; e++) {
            fT[k] = (s + e) / SEG;
            fSeed[k * 2] = s1;
            fSeed[k * 2 + 1] = s2;
            k++;
          }
        }
      }
      const wispGeo = new THREE.BufferGeometry();
      wispGeo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(vCount * 3), 3));
      wispGeo.setAttribute('aT', new THREE.BufferAttribute(fT, 1));
      wispGeo.setAttribute('aSeed', new THREE.BufferAttribute(fSeed, 2));
      const wispMat = new THREE.ShaderMaterial({
        vertexShader: wispVert,
        fragmentShader: wispFrag,
        uniforms: { uTime: shared.uTime, uEnergy: shared.uEnergy },
        transparent: true,
        depthWrite: false,
        depthTest: false,
        blending: THREE.AdditiveBlending,
      });
      const wisps = new THREE.LineSegments(wispGeo, wispMat);
      wisps.frustumCulled = false;
      scene.add(wisps);

      // Starfield
      const STARS = 700;
      const starPos = new Float32Array(STARS * 3);
      for (let i = 0; i < STARS; i++) {
        starPos[i * 3] = (Math.random() - 0.5) * 44;
        starPos[i * 3 + 1] = (Math.random() - 0.5) * 24;
        starPos[i * 3 + 2] = -6 - Math.random() * 10;
      }
      const starGeo = new THREE.BufferGeometry();
      starGeo.setAttribute('position', new THREE.BufferAttribute(starPos, 3));
      const starMat = new THREE.PointsMaterial({
        color: 0xcfe6ff, size: 0.045, transparent: true, opacity: 0.75, depthWrite: false,
      });
      const stars = new THREE.Points(starGeo, starMat);
      scene.add(stars);

      const post = createBloomComposer(renderer, scene, camera, width, height, 0.42, 0.72, 0.52);

      let targetMx = 0;
      let targetMy = 0;
      let mx = 0;
      let my = 0;
      onMouseMove = (e: MouseEvent) => {
        targetMx = ((e.clientX / Math.max(window.innerWidth, 1)) - 0.5) * 2;
        targetMy = -((e.clientY / Math.max(window.innerHeight, 1)) - 0.5) * 2;
      };
      window.addEventListener('mousemove', onMouseMove, { passive: true });

      let lastTime = performance.now();
      let t = 0;
      const animate = (now: number) => {
        rafId = requestAnimationFrame(animate);
        if (document.hidden || !renderer) return;

        const dt = Math.min((now - lastTime) / 1000, 0.05);
        lastTime = now;
        t += dt;

        const energyTarget = Math.min(1, (liveCpu * 0.65 + liveGpu * 0.35) / 100);
        shared.uEnergy.value += (energyTarget - shared.uEnergy.value) * dt * 2.5;
        shared.uAlert.value += ((hasCritical ? 1 : 0) - shared.uAlert.value) * dt * 2.5;
        shared.uTime.value = t;
        mx += (targetMx - mx) * dt * 2.5;
        my += (targetMy - my) * dt * 2.5;

        const spin = dt * (0.05 + shared.uEnergy.value * 0.12);
        outer.rotation.z += spin;
        inner.rotation.z -= spin * 1.6;
        stars.rotation.z += dt * 0.004;

        rig.rotation.y = mx * 0.16;
        rig.rotation.x = -my * 0.1;

        post.composer.render();
      };
      rafId = requestAnimationFrame(animate);

      observer = new ResizeObserver(() => {
        if (!container || !renderer) return;
        const w = container.clientWidth || window.innerWidth;
        const h = container.clientHeight || window.innerHeight;
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
        renderer.setSize(w, h);
        post.resize(w, h);
      });
      observer.observe(container);

      cleanupFns.push(() => {
        post.dispose();
        wispGeo.dispose();
        wispMat.dispose();
        starGeo.dispose();
        starMat.dispose();
      });
    } catch {
      // WebGL unavailable: the CSS gradient below is the fallback backdrop
    }
  });

  onDestroy(() => {
    if (rafId) cancelAnimationFrame(rafId);
    if (observer) observer.disconnect();
    if (onMouseMove) window.removeEventListener('mousemove', onMouseMove);
    for (const fn of cleanupFns) fn();
    if (renderer) {
      renderer.dispose();
      renderer.domElement.remove();
      renderer = null;
    }
  });
</script>

<div class="cyber-backdrop-3d" bind:this={container} aria-hidden="true"></div>

<style>
  .cyber-backdrop-3d {
    position: fixed;
    inset: 0;
    pointer-events: none;
    z-index: 0;
    background: radial-gradient(ellipse at 50% 45%, #0d1620 0%, #06090e 70%);
  }

  .cyber-backdrop-3d :global(canvas) {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
