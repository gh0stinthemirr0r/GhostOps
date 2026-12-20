<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import * as THREE from 'three';
  import type { ListeningPort } from '$lib/types/ghost';
  import { configureHDRenderer, createCyberEnvMap, createBloomComposer } from './cyberStudio';

  interface Props {
    score?: number;
    firewallHealthy?: boolean;
    listeningPorts?: ListeningPort[];
    height?: number;
  }

  let {
    score = 0,
    firewallHealthy = true,
    listeningPorts = [],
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
  let orbitY = 0;
  let rotVel = 0;

  const flaggedCount = $derived(listeningPorts.filter(p => p.flagged).length);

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

  const domeVert = /* glsl */ `
    varying vec3 vNormal;
    varying vec3 vViewDir;
    varying vec3 vLocalPos;
    void main() {
      vLocalPos = position;
      vec4 wp = modelMatrix * vec4(position, 1.0);
      vNormal = normalize(mat3(modelMatrix) * normal);
      vViewDir = normalize(cameraPosition - wp.xyz);
      gl_Position = projectionMatrix * viewMatrix * wp;
    }
  `;

  const domeFrag = /* glsl */ `
    uniform float uTime;
    uniform vec3 uColor;
    varying vec3 vNormal;
    varying vec3 vViewDir;
    varying vec3 vLocalPos;
    void main() {
      float ndv = clamp(dot(normalize(vNormal), normalize(vViewDir)), 0.0, 1.0);
      float fresnel = pow(1.0 - ndv, 2.8);
      float scan = smoothstep(0.92, 1.0, sin(vLocalPos.y * 20.0 - uTime * 3.0)) * 0.45;
      float lat = smoothstep(0.96, 1.0, abs(sin(atan(vLocalPos.z, vLocalPos.x) * 8.0))) * 0.25;
      float alpha = clamp(fresnel * 0.78 + scan + lat, 0.0, 0.9);
      gl_FragColor = vec4(uColor * (1.2 + fresnel * 0.8), alpha);
    }
  `;

  onMount(() => {
    if (!container) return;

    try {
      const width = container.clientWidth || 340;
      const scene = new THREE.Scene();
      const camera = new THREE.PerspectiveCamera(42, width / height, 0.1, 100);
      camera.position.set(0, 0.35, 6.8);

      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
      configureHDRenderer(renderer, width, height);
      renderer.setClearColor(0x05070e, 0.0);
      container.appendChild(renderer.domElement);

      const env = createCyberEnvMap(renderer);
      scene.environment = env.texture;

      const rig = new THREE.Group();
      scene.add(rig);

      scene.add(new THREE.AmbientLight(0x446688, 0.45));
      const p1 = new THREE.PointLight(0x83eed5, 3.6, 18);
      p1.position.set(4, 3, 4);
      const p2 = new THREE.PointLight(0xb8c4ff, 2.6, 18);
      p2.position.set(-4, -3, 3);
      scene.add(p1, p2);

      // Glossy metallic inner defense core
      const coreGeo = new THREE.IcosahedronGeometry(0.92, 8);
      const coreMat = new THREE.MeshPhysicalMaterial({
        color: 0x0b1628,
        emissive: 0x83eed5,
        emissiveIntensity: 0.45,
        metalness: 0.94,
        roughness: 0.1,
        clearcoat: 1.0,
        iridescence: 1.0,
        envMapIntensity: 1.6,
      });
      const core = new THREE.Mesh(coreGeo, coreMat);
      rig.add(core);

      // Custom GLSL Fresnel Energy Dome
      const domeUniforms = {
        uTime: { value: 0 },
        uColor: { value: new THREE.Color(0x6fe3a5) },
      };
      const domeGeo = new THREE.SphereGeometry(1.78, 64, 48);
      const domeMat = new THREE.ShaderMaterial({
        vertexShader: domeVert,
        fragmentShader: domeFrag,
        uniforms: domeUniforms,
        transparent: true,
        depthWrite: false,
        blending: THREE.AdditiveBlending,
        side: THREE.FrontSide,
      });
      const dome = new THREE.Mesh(domeGeo, domeMat);
      rig.add(dome);

      // Dual metallic firewall perimeter rings
      const fwGeo1 = new THREE.TorusGeometry(2.26, 0.028, 20, 180);
      const fwMat1 = new THREE.MeshStandardMaterial({
        color: 0x83eed5,
        emissive: 0x83eed5,
        emissiveIntensity: 1.0,
        metalness: 0.9,
        roughness: 0.15,
      });
      const fwRing1 = new THREE.Mesh(fwGeo1, fwMat1);
      fwRing1.rotation.x = Math.PI / 2.6;
      rig.add(fwRing1);

      const fwGeo2 = new THREE.TorusGeometry(2.58, 0.02, 20, 180);
      const fwMat2 = new THREE.MeshStandardMaterial({
        color: 0xb8c4ff,
        emissive: 0xb8c4ff,
        emissiveIntensity: 0.9,
        metalness: 0.9,
        roughness: 0.15,
      });
      const fwRing2 = new THREE.Mesh(fwGeo2, fwMat2);
      fwRing2.rotation.y = Math.PI / 3;
      rig.add(fwRing2);

      // Orbiting port nodes (max 24)
      const maxNodes = 24;
      const nodeGeo = new THREE.SphereGeometry(0.085, 16, 16);
      const nodes: { mesh: THREE.Mesh; mat: THREE.MeshBasicMaterial }[] = [];
      for (let i = 0; i < maxNodes; i++) {
        const mat = new THREE.MeshBasicMaterial({ color: 0x83eed5 });
        const mesh = new THREE.Mesh(nodeGeo, mat);
        mesh.visible = false;
        rig.add(mesh);
        nodes.push({ mesh, mat });
      }

      const post = createBloomComposer(renderer, scene, camera, width, height, 0.4, 0.62, 0.54);

      const green = new THREE.Color(0x6fe3a5);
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

        domeUniforms.uTime.value = t;
        const shieldCol = score >= 85 ? green : score >= 65 ? cyan : score >= 45 ? yellow : red;
        domeUniforms.uColor.value.lerp(shieldCol, dt * 3);
        coreMat.emissive.lerp(shieldCol, dt * 3);
        fwMat1.color.lerp(firewallHealthy ? cyan : red, dt * 3);
        fwMat1.emissive.lerp(firewallHealthy ? cyan : red, dt * 3);
        fwMat2.color.lerp(firewallHealthy ? yellow : red, dt * 3);
        fwMat2.emissive.lerp(firewallHealthy ? yellow : red, dt * 3);

        core.rotation.y += dt * 0.7;
        core.scale.setScalar(1 + Math.sin(t * 3.0) * 0.05);
        fwRing1.rotation.z += dt * 0.4;
        fwRing2.rotation.x -= dt * 0.3;

        const visiblePorts = listeningPorts.slice(0, maxNodes);
        for (let i = 0; i < maxNodes; i++) {
          const lp = visiblePorts[i];
          if (!lp) {
            nodes[i].mesh.visible = false;
            continue;
          }
          nodes[i].mesh.visible = true;
          nodes[i].mat.color.copy(lp.flagged ? red : cyan);
          const angle = (i / Math.max(1, visiblePorts.length)) * Math.PI * 2 + t * (lp.flagged ? 1.15 : 0.42);
          const radius = lp.flagged ? 2.95 : 2.08;
          nodes[i].mesh.position.set(
            Math.cos(angle) * radius,
            Math.sin(angle * 2 + i) * (lp.flagged ? 0.8 : 0.34),
            Math.sin(angle) * radius
          );
          nodes[i].mesh.scale.setScalar(lp.flagged ? 1.2 + Math.sin(t * 7 + i) * 0.32 : 0.75);
        }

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
        const w = container.clientWidth || 340;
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
        domeGeo.dispose();
        domeMat.dispose();
        fwGeo1.dispose();
        fwMat1.dispose();
        fwGeo2.dispose();
        fwMat2.dispose();
        nodeGeo.dispose();
        for (const n of nodes) n.mat.dispose();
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

<div class="shield-wrap" style="height: {height}px;">
  {#if webglError}
    <div class="shield-fallback">WebGL defense shield unavailable</div>
  {:else}
    <div
      class="shield-canvas"
      bind:this={container}
      role="img"
      aria-label="Interactive 3D Security Shield"
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointercancel={onPointerUp}
    ></div>
  {/if}

  <div class="shield-hud">
    <span class="chip {flaggedCount > 0 ? 'chip-r' : 'chip-c'}">{flaggedCount} FLAGGED</span>
    <span class="chip chip-y">{listeningPorts.length} PORTS</span>
  </div>
  <div class="shield-hint">DEFENSE SHIELD // FRESNEL DOME</div>
</div>

<style>
  .shield-wrap {
    position: relative; width: 100%; overflow: hidden;
    background: radial-gradient(circle at center, rgba(131, 238, 213, 0.1) 0%, rgba(5, 6, 11, 0.56) 75%);
  }
  .shield-canvas { width: 100%; height: 100%; cursor: grab; touch-action: none; }
  .shield-canvas:active { cursor: grabbing; }
  .shield-fallback { display: flex; align-items: center; justify-content: center; height: 100%; font-family: var(--font-mono); font-size: var(--text-xs); color: var(--text-tertiary); }
  .shield-hud { position: absolute; top: 10px; left: 10px; display: flex; gap: 6px; pointer-events: none; }
  .chip { font-family: var(--font-mono); font-size: 9px; font-weight: 700; padding: 2px 6px; background: rgba(5, 6, 11, 0.82); border: 1px solid currentColor; }
  .chip-c { color: var(--cyan); }
  .chip-y { color: var(--cp-yellow); }
  .chip-r { color: var(--cp-red); }
  .shield-hint { position: absolute; right: 10px; bottom: 8px; font-family: var(--font-mono); font-size: 9px; letter-spacing: 0.14em; color: var(--cp-yellow); opacity: 0.78; pointer-events: none; }
</style>
