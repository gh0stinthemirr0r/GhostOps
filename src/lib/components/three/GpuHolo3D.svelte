<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import * as THREE from 'three';
  import { configureHDRenderer, createCyberEnvMap, createBloomComposer } from './cyberStudio';

  interface Props {
    gpuUsage?: number;
    vramPercent?: number;
    temperature?: number;
    height?: number;
  }

  let {
    gpuUsage = 0,
    vramPercent = 0,
    temperature = 0,
    height = 240,
  }: Props = $props();

  let container = $state<HTMLDivElement | null>(null);
  let webglError = $state(false);
  let rafId = 0;
  let renderer: THREE.WebGLRenderer | null = null;
  let observer: ResizeObserver | null = null;
  let cleanupFns: (() => void)[] = [];

  let dragging = false;
  let lastX = 0;
  let orbitY = 0;
  let rotVel = 0;

  function onPointerDown(e: PointerEvent) {
    dragging = true;
    lastX = e.clientX;
    (e.currentTarget as HTMLElement)?.setPointerCapture?.(e.pointerId);
  }

  function onPointerMove(e: PointerEvent) {
    if (!dragging) return;
    const dx = e.clientX - lastX;
    lastX = e.clientX;
    rotVel = dx * 0.008;
    orbitY += rotVel;
  }

  function onPointerUp() {
    dragging = false;
  }

  onMount(() => {
    if (!container) return;

    try {
      const width = container.clientWidth || 480;
      const scene = new THREE.Scene();
      const camera = new THREE.PerspectiveCamera(42, width / height, 0.1, 100);
      camera.position.set(0, 1.3, 6.8);
      camera.lookAt(0, 0, 0);

      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
      configureHDRenderer(renderer, width, height);
      renderer.setClearColor(0x05070e, 0.0);
      container.appendChild(renderer.domElement);

      const env = createCyberEnvMap(renderer);
      scene.environment = env.texture;

      const rig = new THREE.Group();
      scene.add(rig);

      scene.add(new THREE.AmbientLight(0x445577, 0.45));
      const p1 = new THREE.PointLight(0xb79cf7, 4.2, 20);
      p1.position.set(4, 3, 4);
      const p2 = new THREE.PointLight(0x83eed5, 3.8, 20);
      p2.position.set(-4, -2, 3);
      scene.add(p1, p2);

      // Ultra-smooth liquid-chrome iridescent TorusKnot compute core
      const knotGeo = new THREE.TorusKnotGeometry(1.12, 0.34, 240, 48);
      const knotMat = new THREE.MeshPhysicalMaterial({
        color: 0x101424,
        emissive: 0x00a8c0,
        emissiveIntensity: 0.28,
        metalness: 0.96,
        roughness: 0.08,
        clearcoat: 1.0,
        clearcoatRoughness: 0.04,
        iridescence: 1.0,
        iridescenceIOR: 1.6,
        envMapIntensity: 1.85,
      });
      const knot = new THREE.Mesh(knotGeo, knotMat);
      rig.add(knot);

      // Smooth thermal wave field beneath core
      const waveGeo = new THREE.PlaneGeometry(9.0, 9.0, 36, 36);
      waveGeo.rotateX(-Math.PI / 2);
      const waveMat = new THREE.MeshBasicMaterial({
        color: 0x83eed5,
        wireframe: true,
        transparent: true,
        opacity: 0.22,
      });
      const wave = new THREE.Mesh(waveGeo, waveMat);
      wave.position.y = -2.1;
      rig.add(wave);

      // Precision metallic VRAM energy ring
      const vramGeo = new THREE.TorusGeometry(2.5, 0.036, 20, 180);
      const vramMat = new THREE.MeshStandardMaterial({
        color: 0xb8c4ff,
        emissive: 0xb8c4ff,
        emissiveIntensity: 1.1,
        metalness: 0.9,
        roughness: 0.14,
      });
      const vramRing = new THREE.Mesh(vramGeo, vramMat);
      vramRing.rotation.x = Math.PI / 2.2;
      rig.add(vramRing);

      const post = createBloomComposer(renderer, scene, camera, width, height, 0.38, 0.58, 0.58);

      const cyan = new THREE.Color(0x83eed5);
      const mag = new THREE.Color(0xb79cf7);
      const red = new THREE.Color(0xff6b7d);
      const yellow = new THREE.Color(0xb8c4ff);

      let last = performance.now();
      let t = 0;

      const animate = (now: number) => {
        rafId = requestAnimationFrame(animate);
        if (document.hidden || !renderer) return;
        const dt = Math.min((now - last) / 1000, 0.05);
        last = now;
        t += dt;

        const speed = 0.28 + (gpuUsage / 100) * 1.9;
        knot.rotation.x += dt * speed * 0.5;
        knot.rotation.y += dt * speed * 0.72;

        const thermalCol = temperature >= 85 ? red : temperature >= 70 ? yellow : mag;
        knotMat.emissive.lerp(temperature >= 85 ? red : cyan, dt * 3);
        knotMat.emissiveIntensity = 0.22 + (gpuUsage / 100) * 0.6;
        waveMat.color.lerp(thermalCol, dt * 2.5);

        const pos = waveGeo.getAttribute('position') as THREE.BufferAttribute;
        const amp = 0.08 + (gpuUsage / 100) * 0.44;
        for (let i = 0; i < pos.count; i++) {
          const x = pos.getX(i);
          const z = pos.getZ(i);
          pos.setY(i, Math.sin(x * 1.05 + t * 2.4) * Math.cos(z * 1.05 + t * 1.9) * amp);
        }
        pos.needsUpdate = true;

        vramRing.scale.setScalar(0.88 + Math.min(1, vramPercent / 100) * 0.26);
        vramRing.rotation.z += dt * (0.2 + (vramPercent / 100) * 1.0);

        if (!dragging) {
          orbitY += 0.002 + rotVel * 0.9;
          rotVel *= 0.92;
        }
        rig.rotation.y = orbitY;

        post.composer.render();
      };
      rafId = requestAnimationFrame(animate);

      observer = new ResizeObserver(() => {
        if (!container || !renderer) return;
        const w = container.clientWidth || 480;
        camera.aspect = w / height;
        camera.updateProjectionMatrix();
        renderer.setSize(w, height);
        post.resize(w, height);
      });
      observer.observe(container);

      cleanupFns.push(() => {
        post.dispose();
        env.dispose();
        knotGeo.dispose();
        knotMat.dispose();
        waveGeo.dispose();
        waveMat.dispose();
        vramGeo.dispose();
        vramMat.dispose();
      });
    } catch {
      webglError = true;
    }
  });

  onDestroy(() => {
    if (rafId) cancelAnimationFrame(rafId);
    if (observer) observer.disconnect();
    for (const fn of cleanupFns) fn();
    if (renderer) {
      renderer.dispose();
      renderer.domElement.remove();
      renderer = null;
    }
  });
</script>

<div class="gpu-holo-wrap" style="height: {height}px;">
  {#if webglError}
    <div class="gpu-holo-fallback">WebGL GPU shader core unavailable</div>
  {:else}
    <div
      class="gpu-holo-canvas"
      bind:this={container}
      role="img"
      aria-label="Interactive 3D GPU Compute Core"
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointercancel={onPointerUp}
    ></div>
  {/if}

  <div class="gpu-hud">
    <span class="chip chip-m">LOAD {gpuUsage.toFixed(0)}%</span>
    <span class="chip chip-y">VRAM {vramPercent.toFixed(0)}%</span>
    <span class="chip {temperature >= 85 ? 'chip-r' : 'chip-c'}">{temperature.toFixed(0)}°C</span>
  </div>
  <div class="gpu-hint">DRAG TO ORBIT // LIQUID CHROME CORE</div>
</div>

<style>
  .gpu-holo-wrap {
    position: relative; width: 100%; overflow: hidden;
    background: radial-gradient(circle at center, rgba(255, 42, 133, 0.12) 0%, rgba(5, 6, 11, 0.58) 76%);
  }
  .gpu-holo-canvas { width: 100%; height: 100%; cursor: grab; touch-action: none; }
  .gpu-holo-canvas:active { cursor: grabbing; }
  .gpu-holo-fallback { display: flex; align-items: center; justify-content: center; height: 100%; font-family: var(--font-mono); font-size: var(--text-xs); color: var(--text-tertiary); }
  .gpu-hud { position: absolute; top: 10px; left: 12px; display: flex; gap: 6px; pointer-events: none; }
  .chip { font-family: var(--font-mono); font-size: 10px; font-weight: 700; padding: 2px 7px; background: rgba(5, 6, 11, 0.82); border: 1px solid currentColor; }
  .chip-m { color: var(--magenta); }
  .chip-y { color: var(--cp-yellow); }
  .chip-c { color: var(--cyan); }
  .chip-r { color: var(--cp-red); }
  .gpu-hint { position: absolute; right: 12px; bottom: 8px; font-family: var(--font-mono); font-size: 9px; letter-spacing: 0.14em; color: var(--cp-yellow); opacity: 0.78; pointer-events: none; }
</style>
