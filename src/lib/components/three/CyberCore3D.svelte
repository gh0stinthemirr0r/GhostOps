<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import * as THREE from 'three';
  import { configureHDRenderer, createCyberEnvMap, createBloomComposer } from './cyberStudio';

  interface Props {
    cpuUsage?: number;
    gpuUsage?: number;
    memUsage?: number;
    cpuTemp?: number | null;
    netBytesPerSec?: number;
    height?: number;
  }

  let {
    cpuUsage = 0,
    gpuUsage = 0,
    memUsage = 0,
    cpuTemp = null,
    netBytesPerSec = 0,
    height = 250,
  }: Props = $props();

  let container = $state<HTMLDivElement | null>(null);
  let webglError = $state(false);
  let rafId = 0;
  let renderer: THREE.WebGLRenderer | null = null;
  let observer: ResizeObserver | null = null;
  let cleanupFns: (() => void)[] = [];

  let dragging = false;
  let lastX = 0;
  let lastY = 0;
  let rotVelX = 0;
  let rotVelY = 0.004;
  let orbitX = 0.28;
  let orbitY = 0.4;

  function onPointerDown(e: PointerEvent) {
    dragging = true;
    lastX = e.clientX;
    lastY = e.clientY;
    (e.currentTarget as HTMLElement)?.setPointerCapture?.(e.pointerId);
  }

  function onPointerMove(e: PointerEvent) {
    if (!dragging) return;
    const dx = e.clientX - lastX;
    const dy = e.clientY - lastY;
    lastX = e.clientX;
    lastY = e.clientY;
    rotVelY = dx * 0.006;
    rotVelX = dy * 0.006;
    orbitY += rotVelY;
    orbitX = Math.max(-1.0, Math.min(1.0, orbitX + rotVelX));
  }

  function onPointerUp() {
    dragging = false;
  }

  onMount(() => {
    if (!container) return;

    try {
      const width = container.clientWidth || 400;
      const scene = new THREE.Scene();

      const camera = new THREE.PerspectiveCamera(42, width / height, 0.1, 100);
      camera.position.set(0, 0.4, 7.1);

      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
      configureHDRenderer(renderer, width, height);
      renderer.setClearColor(0x05070e, 0.0);
      container.appendChild(renderer.domElement);

      const env = createCyberEnvMap(renderer);
      scene.environment = env.texture;

      const rig = new THREE.Group();
      scene.add(rig);

      const key = new THREE.PointLight(0x83eed5, 4.0, 22);
      key.position.set(4, 4, 5);
      const rim = new THREE.PointLight(0xb8c4ff, 3.2, 22);
      rim.position.set(-4, -3, 4);
      scene.add(new THREE.AmbientLight(0x334466, 0.5), key, rim);

      // High-definition iridescent liquid-chrome core
      const coreGeo = new THREE.IcosahedronGeometry(1.12, 18);
      const basePos = Float32Array.from(coreGeo.attributes.position.array);
      const coreMat = new THREE.MeshPhysicalMaterial({
        color: 0x0b1628,
        emissive: 0x00a8c0,
        emissiveIntensity: 0.4,
        metalness: 0.94,
        roughness: 0.09,
        clearcoat: 1.0,
        clearcoatRoughness: 0.05,
        iridescence: 1.0,
        iridescenceIOR: 1.48,
        envMapIntensity: 1.7,
      });
      const core = new THREE.Mesh(coreGeo, coreMat);
      rig.add(core);

      // Razor-thin precision rings for CPU, GPU, MEM
      const cpuRingGeo = new THREE.TorusGeometry(1.92, 0.032, 20, 180);
      const cpuRingMat = new THREE.MeshStandardMaterial({
        color: 0x83eed5,
        emissive: 0x83eed5,
        emissiveIntensity: 1.15,
        metalness: 0.9,
        roughness: 0.15,
      });
      const cpuRing = new THREE.Mesh(cpuRingGeo, cpuRingMat);
      rig.add(cpuRing);

      const gpuRingGeo = new THREE.TorusGeometry(2.34, 0.026, 20, 180);
      const gpuRingMat = new THREE.MeshStandardMaterial({
        color: 0xb79cf7,
        emissive: 0xb79cf7,
        emissiveIntensity: 1.0,
        metalness: 0.9,
        roughness: 0.15,
      });
      const gpuRing = new THREE.Mesh(gpuRingGeo, gpuRingMat);
      gpuRing.rotation.x = Math.PI / 3;
      rig.add(gpuRing);

      const memRingGeo = new THREE.TorusGeometry(2.74, 0.022, 20, 180);
      const memRingMat = new THREE.MeshStandardMaterial({
        color: 0xb8c4ff,
        emissive: 0xb8c4ff,
        emissiveIntensity: 0.95,
        metalness: 0.9,
        roughness: 0.15,
      });
      const memRing = new THREE.Mesh(memRingGeo, memRingMat);
      memRing.rotation.y = Math.PI / 2.5;
      rig.add(memRing);

      // Orbiting chrome packet spheres
      const nodeCount = 16;
      const nodeGeo = new THREE.SphereGeometry(0.075, 16, 16);
      const nodeMat = new THREE.MeshBasicMaterial({ color: 0x83eed5 });
      const nodes: THREE.Mesh[] = [];
      for (let i = 0; i < nodeCount; i++) {
        const m = new THREE.Mesh(nodeGeo, nodeMat);
        rig.add(m);
        nodes.push(m);
      }

      const post = createBloomComposer(renderer, scene, camera, width, height, 0.38, 0.55, 0.6);

      const cyan = new THREE.Color(0x83eed5);
      const yellow = new THREE.Color(0xb8c4ff);
      const red = new THREE.Color(0xff6b7d);

      let last = performance.now();
      let t = 0;

      const animate = (now: number) => {
        rafId = requestAnimationFrame(animate);
        if (document.hidden || !renderer) return;

        const dt = Math.min((now - last) / 1000, 0.05);
        last = now;
        t += dt;

        // Smooth organic vertex ripple reacting to CPU load
        const pos = coreGeo.attributes.position as THREE.BufferAttribute;
        const amp = 0.05 + (cpuUsage / 100) * 0.14;
        const freq = 2.1 + (cpuUsage / 100) * 2.0;
        for (let i = 0; i < pos.count; i++) {
          const bx = basePos[i * 3];
          const by = basePos[i * 3 + 1];
          const bz = basePos[i * 3 + 2];
          const wave = Math.sin(bx * freq + t * 2.2) * Math.cos(by * freq - t * 1.8) * Math.sin(bz * freq + t * 1.4);
          const s = 1 + wave * amp;
          pos.setXYZ(i, bx * s, by * s, bz * s);
        }
        pos.needsUpdate = true;
        coreGeo.computeVertexNormals();

        const temp = cpuTemp ?? (45 + cpuUsage * 0.45);
        const targetColor = temp > 82 ? red : temp > 65 ? yellow : cyan;
        coreMat.emissive.lerp(targetColor, dt * 3);
        coreMat.emissiveIntensity = 0.25 + (cpuUsage / 100) * 0.7;

        cpuRing.rotation.z += dt * (0.28 + (cpuUsage / 100) * 2.2);
        cpuRing.rotation.x = Math.sin(t * 0.6) * 0.42;
        gpuRing.rotation.y += dt * (0.22 + (gpuUsage / 100) * 2.4);
        memRing.rotation.x -= dt * (0.18 + (memUsage / 100) * 1.9);

        const netBoost = Math.min(3.5, Math.log10(netBytesPerSec + 10) * 0.4);
        for (let i = 0; i < nodeCount; i++) {
          const angle = (i / nodeCount) * Math.PI * 2 + t * (0.45 + netBoost * 0.5);
          const radius = 3.05 + Math.sin(t * 2 + i) * 0.16;
          nodes[i].position.set(
            Math.cos(angle) * radius,
            Math.sin(angle * 2 + i) * 0.5,
            Math.sin(angle) * radius
          );
        }

        if (!dragging) {
          orbitY += 0.0028 + rotVelY * 0.92;
          rotVelY *= 0.94;
          rotVelX *= 0.94;
        }
        rig.rotation.x = orbitX;
        rig.rotation.y = orbitY;

        post.composer.render();
      };
      rafId = requestAnimationFrame(animate);

      observer = new ResizeObserver(() => {
        if (!container || !renderer) return;
        const w = container.clientWidth || 400;
        camera.aspect = w / height;
        camera.updateProjectionMatrix();
        renderer.setSize(w, height);
        post.resize(w, height);
      });
      observer.observe(container);

      cleanupFns.push(() => {
        post.dispose();
        env.dispose();
        coreGeo.dispose();
        coreMat.dispose();
        cpuRingGeo.dispose();
        cpuRingMat.dispose();
        gpuRingGeo.dispose();
        gpuRingMat.dispose();
        memRingGeo.dispose();
        memRingMat.dispose();
        nodeGeo.dispose();
        nodeMat.dispose();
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

<div class="holo-wrap" style="height: {height}px;">
  {#if webglError}
    <div class="holo-fallback">WebGL reactor unavailable on this renderer</div>
  {:else}
    <div
      class="holo-canvas"
      bind:this={container}
      role="img"
      aria-label="Interactive 3D System Reactor"
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointercancel={onPointerUp}
    ></div>
  {/if}

  <div class="holo-hud-tl">
    <span class="hud-chip chip-cyan">CPU {cpuUsage.toFixed(0)}%</span>
    <span class="hud-chip chip-mag">GPU {gpuUsage.toFixed(0)}%</span>
    <span class="hud-chip chip-yel">MEM {memUsage.toFixed(0)}%</span>
    {#if cpuTemp !== null}
      <span class="hud-chip {cpuTemp > 82 ? 'chip-red' : 'chip-cyan'}">{cpuTemp.toFixed(0)}°C</span>
    {/if}
  </div>

  <div class="holo-hud-br">DRAG TO ORBIT // HD PBR CORE</div>
</div>

<style>
  .holo-wrap {
    position: relative;
    width: 100%;
    overflow: hidden;
    background: radial-gradient(circle at center, rgba(131, 238, 213, 0.1) 0%, rgba(5, 6, 11, 0.58) 76%);
  }

  .holo-canvas {
    width: 100%;
    height: 100%;
    cursor: grab;
    touch-action: none;
  }

  .holo-canvas:active { cursor: grabbing; }

  .holo-fallback {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  .holo-hud-tl {
    position: absolute;
    top: 10px;
    left: 12px;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    pointer-events: none;
  }

  .hud-chip {
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 700;
    padding: 2px 7px;
    background: rgba(5, 6, 11, 0.82);
    border: 1px solid currentColor;
    letter-spacing: 0.06em;
  }

  .chip-cyan { color: var(--cyan); }
  .chip-mag { color: var(--magenta); }
  .chip-yel { color: var(--cp-yellow); }
  .chip-red { color: var(--cp-red); }

  .holo-hud-br {
    position: absolute;
    right: 12px;
    bottom: 8px;
    font-family: var(--font-mono);
    font-size: 9px;
    letter-spacing: 0.14em;
    color: var(--cp-yellow);
    opacity: 0.78;
    pointer-events: none;
  }
</style>
