import * as THREE from 'three';
import { EffectComposer } from 'three/examples/jsm/postprocessing/EffectComposer.js';
import { RenderPass } from 'three/examples/jsm/postprocessing/RenderPass.js';
import { UnrealBloomPass } from 'three/examples/jsm/postprocessing/UnrealBloomPass.js';

/**
 * Configure a Three.js WebGLRenderer for crisp ACES-filmic high-definition PBR output.
 */
export function configureHDRenderer(
  renderer: THREE.WebGLRenderer,
  width: number,
  height: number
): void {
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
  renderer.setSize(width, height);
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.18;
  renderer.outputColorSpace = THREE.SRGBColorSpace;
}

/**
 * Procedurally generate a Cyberpunk neon studio PMREM environment map so
 * MeshPhysicalMaterial chrome / iridescent surfaces reflect crisp highlights
 * with zero external HDR asset downloads.
 */
export function createCyberEnvMap(renderer: THREE.WebGLRenderer): {
  texture: THREE.Texture;
  dispose: () => void;
} {
  const pmrem = new THREE.PMREMGenerator(renderer);
  pmrem.compileEquirectangularShader();

  const envScene = new THREE.Scene();
  envScene.background = new THREE.Color(0x060b10);

  const panels: {
    pos: [number, number, number];
    rot: [number, number, number];
    size: [number, number];
    color: number;
    intensity: number;
  }[] = [
    // Overhead cool white key softbox
    { pos: [0, 8, 2], rot: [Math.PI / 2, 0, 0], size: [12, 4], color: 0xdff8ff, intensity: 2.2 },
    // Left neon cyan strip
    { pos: [-9, 1, 3], rot: [0, Math.PI / 2, 0], size: [10, 4], color: 0x83eed5, intensity: 4.0 },
    // Right Cyber yellow strip
    { pos: [9, 2, 2], rot: [0, -Math.PI / 2, 0], size: [10, 3.5], color: 0xb8c4ff, intensity: 3.4 },
    // Rear crimson rim light
    { pos: [0, -2, -9], rot: [0, 0, 0], size: [14, 5], color: 0xff6b7d, intensity: 3.2 },
    // Bottom violet bounce strip
    { pos: [0, -8, 1], rot: [-Math.PI / 2, 0, 0], size: [12, 6], color: 0x8f8cf5, intensity: 2.1 },
    // Front subtle specular highlight
    { pos: [-3, 4, 9], rot: [0, Math.PI, 0], size: [5, 2], color: 0xffffff, intensity: 1.8 },
  ];

  const geos: THREE.PlaneGeometry[] = [];
  const mats: THREE.MeshBasicMaterial[] = [];

  for (const p of panels) {
    const geo = new THREE.PlaneGeometry(p.size[0], p.size[1]);
    const col = new THREE.Color(p.color).multiplyScalar(p.intensity);
    const mat = new THREE.MeshBasicMaterial({ color: col, side: THREE.DoubleSide });
    const mesh = new THREE.Mesh(geo, mat);
    mesh.position.set(...p.pos);
    mesh.rotation.set(...p.rot);
    envScene.add(mesh);
    geos.push(geo);
    mats.push(mat);
  }

  const rt = pmrem.fromScene(envScene, 0.04);

  for (const g of geos) g.dispose();
  for (const m of mats) m.dispose();
  pmrem.dispose();

  return {
    texture: rt.texture,
    dispose: () => rt.dispose(),
  };
}

/**
 * Create an EffectComposer configured with RenderPass + UnrealBloomPass.
 */
export function createBloomComposer(
  renderer: THREE.WebGLRenderer,
  scene: THREE.Scene,
  camera: THREE.Camera,
  width: number,
  height: number,
  strength = 0.42,
  radius = 0.65,
  threshold = 0.55
): {
  composer: EffectComposer;
  bloomPass: UnrealBloomPass;
  resize: (w: number, h: number) => void;
  dispose: () => void;
} {
  const safeW = Math.max(1, width);
  const safeH = Math.max(1, height);
  const composer = new EffectComposer(renderer);
  composer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
  composer.setSize(safeW, safeH);

  const renderPass = new RenderPass(scene, camera);
  composer.addPass(renderPass);

  const bloomPass = new UnrealBloomPass(
    new THREE.Vector2(safeW, safeH),
    strength,
    radius,
    threshold
  );
  composer.addPass(bloomPass);

  return {
    composer,
    bloomPass,
    resize: (w: number, h: number) => {
      const rw = Math.max(1, w);
      const rh = Math.max(1, h);
      composer.setSize(rw, rh);
      bloomPass.resolution.set(rw, rh);
    },
    dispose: () => {
      bloomPass.dispose();
      composer.dispose();
    },
  };
}
