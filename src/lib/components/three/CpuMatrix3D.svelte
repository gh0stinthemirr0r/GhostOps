<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import * as THREE from 'three';
  import { configureHDRenderer, createCyberEnvMap, createBloomComposer } from './cyberStudio';

  interface Props {
    coreUsages?: number[];
    packageTemp?: number | null;
    height?: number;
  }

  let {
    coreUsages = [],
    packageTemp = null,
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
  let orbitY = 0.55;
  let rotVel = 0;

  const peakCore = $derived(coreUsages.length > 0 ? Math.max(...coreUsages) : 0);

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
      const width = container.clientWidth || 500;
      const scene = new THREE.Scene();
      const camera = new THREE.PerspectiveCamera(40, width / height, 0.1, 100);
      camera.position.set(0, 5.2, 8.6);
      camera.lookAt(0, 0.6, 0);

      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
      configureHDRenderer(renderer, width, height);
      renderer.setClearColor(0x05070e, 0.0);
      container.appendChild(renderer.domElement);

      const env = createCyberEnvMap(renderer);
      scene.environment = env.texture;

      const group = new THREE.Group();
      scene.add(group);

      scene.add(new THREE.AmbientLight(0x446688, 0.5));
      const key = new THREE.DirectionalLight(0x83eed5, 2.8);
      key.position.set(5, 10, 6);
      const fill = new THREE.DirectionalLight(0xb8c4ff, 2.0);
      fill.position.set(-6, 5, -5);
      scene.add(key, fill);

      // Glossy dark silicon substrate base
      const baseGeo = new THREE.BoxGeometry(9.2, 0.14, 9.2);
      const baseMat = new THREE.MeshPhysicalMaterial({
        color: 0x070a14,
        metalness: 0.88,
        roughness: 0.18,
        clearcoat: 1.0,
        clearcoatRoughness: 0.1,
        envMapIntensity: 1.1,
      });
      const base = new THREE.Mesh(baseGeo, baseMat);
      base.position.y = -0.09;
      group.add(base);

      const grid = new THREE.GridHelper(9, 12, 0x83eed5, 0x122238);
      grid.position.y = -0.01;
      group.add(grid);

      const maxSlots = Math.max(coreUsages.length, 8);
      const cols = Math.ceil(Math.sqrt(maxSlots));
      const rows = Math.ceil(maxSlots / cols);
      const spacing = 0.85;

      const barGeo = new THREE.BoxGeometry(0.56, 1.0, 0.56);
      barGeo.translate(0, 0.5, 0);
      const capGeo = new THREE.BoxGeometry(0.58, 0.08, 0.58);

      const bars: {
        mesh: THREE.Mesh;
        mat: THREE.MeshPhysicalMaterial;
        cap: THREE.Mesh;
        capMat: THREE.MeshBasicMaterial;
      }[] = [];

      for (let i = 0; i < maxSlots; i++) {
        const r = Math.floor(i / cols);
        const c = i % cols;
        const x = (c - (cols - 1) / 2) * spacing;
        const z = (r - (rows - 1) / 2) * spacing;

        const mat = new THREE.MeshPhysicalMaterial({
          color: 0x0b1628,
          emissive: 0x0088aa,
          emissiveIntensity: 0.35,
          metalness: 0.92,
          roughness: 0.14,
          clearcoat: 0.9,
          iridescence: 0.65,
          envMapIntensity: 1.4,
        });
        const mesh = new THREE.Mesh(barGeo, mat);
        mesh.position.set(x, 0, z);
        mesh.scale.y = 0.15;
        group.add(mesh);

        const capMat = new THREE.MeshBasicMaterial({ color: 0x83eed5 });
        const cap = new THREE.Mesh(capGeo, capMat);
        cap.position.set(x, 0.19, z);
        group.add(cap);

        bars.push({ mesh, mat, cap, capMat });
      }

      const post = createBloomComposer(renderer, scene, camera, width, height, 0.34, 0.55, 0.62);

      const cyan = new THREE.Color(0x83eed5);
      const yellow = new THREE.Color(0xb8c4ff);
      const red = new THREE.Color(0xff6b7d);

      let last = performance.now();
      const animate = (now: number) => {
        rafId = requestAnimationFrame(animate);
        if (document.hidden || !renderer) return;
        const dt = Math.min((now - last) / 1000, 0.05);
        last = now;

        for (let i = 0; i < bars.length; i++) {
          const val = coreUsages[i] ?? 0;
          const targetH = 0.14 + (val / 100) * 3.1;
          bars[i].mesh.scale.y += (targetH - bars[i].mesh.scale.y) * Math.min(1, dt * 8);
          bars[i].cap.position.y = bars[i].mesh.scale.y + 0.04;

          const col = val >= 85 ? red : val >= 55 ? yellow : cyan;
          bars[i].mat.emissive.lerp(col, dt * 5);
          bars[i].mat.emissiveIntensity = 0.22 + (val / 100) * 0.72;
          bars[i].capMat.color.lerp(col, dt * 5);
        }

        if (!dragging) {
          orbitY += 0.0024 + rotVel * 0.9;
          rotVel *= 0.92;
        }
        group.rotation.y = orbitY;

        post.composer.render();
      };
      rafId = requestAnimationFrame(animate);

      observer = new ResizeObserver(() => {
        if (!container || !renderer) return;
        const w = container.clientWidth || 500;
        camera.aspect = w / height;
        camera.updateProjectionMatrix();
        renderer.setSize(w, height);
        post.resize(w, height);
      });
      observer.observe(container);

      cleanupFns.push(() => {
        post.dispose();
        env.dispose();
        baseGeo.dispose();
        baseMat.dispose();
        barGeo.dispose();
        capGeo.dispose();
        for (const b of bars) {
          b.mat.dispose();
          b.capMat.dispose();
        }
        grid.geometry.dispose();
        (grid.material as THREE.Material).dispose();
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

<div class="matrix-wrap" style="height: {height}px;">
  {#if webglError}
    <div class="matrix-fallback">WebGL CPU matrix unavailable</div>
  {:else}
    <div
      class="matrix-canvas"
      bind:this={container}
      role="img"
      aria-label="Interactive 3D CPU Core Matrix"
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointercancel={onPointerUp}
    ></div>
  {/if}

  <div class="matrix-hud">
    <span class="chip chip-c">{coreUsages.length} CORES</span>
    <span class="chip chip-y">PEAK {peakCore.toFixed(0)}%</span>
    {#if packageTemp !== null}
      <span class="chip {packageTemp > 82 ? 'chip-r' : 'chip-c'}">{packageTemp.toFixed(0)}°C</span>
    {/if}
  </div>
  <div class="matrix-hint">DRAG TO ORBIT // HD SILICON DIE</div>
</div>

<style>
  .matrix-wrap {
    position: relative;
    width: 100%;
    overflow: hidden;
    background: radial-gradient(circle at 50% 60%, rgba(131, 238, 213, 0.1) 0%, rgba(5, 6, 11, 0.56) 75%);
  }

  .matrix-canvas { width: 100%; height: 100%; cursor: grab; touch-action: none; }
  .matrix-canvas:active { cursor: grabbing; }

  .matrix-fallback {
    display: flex; align-items: center; justify-content: center; height: 100%;
    font-family: var(--font-mono); font-size: var(--text-xs); color: var(--text-tertiary);
  }

  .matrix-hud { position: absolute; top: 10px; left: 12px; display: flex; gap: 6px; pointer-events: none; }
  .chip { font-family: var(--font-mono); font-size: 10px; font-weight: 700; padding: 2px 7px; background: rgba(5, 6, 11, 0.82); border: 1px solid currentColor; }
  .chip-c { color: var(--cyan); }
  .chip-y { color: var(--cp-yellow); }
  .chip-r { color: var(--cp-red); }
  .matrix-hint { position: absolute; right: 12px; bottom: 8px; font-family: var(--font-mono); font-size: 9px; letter-spacing: 0.14em; color: var(--cp-yellow); opacity: 0.78; pointer-events: none; }
</style>
