<script lang="ts">
  import { onMount } from 'svelte';
  import { createField } from './field';
  import { cyberFxEnabled, toggleCyberFx } from '$stores/ui';
  import Pause from '@lucide/svelte/icons/pause';
  import Play from '@lucide/svelte/icons/play';
  import Maximize from '@lucide/svelte/icons/maximize-2';
  import Minimize from '@lucide/svelte/icons/minimize-2';

  let { expanded = false, onexpand }: { expanded?: boolean; onexpand: () => void } = $props();
  let canvas: HTMLCanvasElement;
  let ready = $state(false);
  let supported = $state(true);
  let visible = $state(false);
  let hidden = $state(true);
  let reduced = $state(true);
  let optedIn = $state(false);
  let running = $derived($cyberFxEnabled && (!reduced || optedIn));
  let field = $state.raw<ReturnType<typeof createField>>();
  let time = 1.03, impulse = 0;
  let x = 0, y = 0, targetX = 0, targetY = 0;
  let origin: [number, number] | undefined;
  let dragged = false;

  onMount(() => {
    const motion = matchMedia('(prefers-reduced-motion: reduce)');
    const sync = () => { hidden = document.hidden; };
    const preference = () => { reduced = motion.matches; optedIn = false; };
    const view = new IntersectionObserver(([entry]) => visible = entry.isIntersecting);
    const size = new ResizeObserver(() => {
      if (field && ready) {
        field.resize();
        field.draw(time, x, y, impulse);
      }
    });
    function lost(e: Event) {
      e.preventDefault();
      field = undefined;
      ready = false;
      supported = false;
    }
    function restore() { supported = true; }
    preference();
    sync();
    view.observe(canvas);
    size.observe(canvas);
    motion.addEventListener('change', preference);
    document.addEventListener('visibilitychange', sync);
    canvas.addEventListener('webglcontextlost', lost);
    canvas.addEventListener('webglcontextrestored', restore);
    return () => {
      view.disconnect();
      size.disconnect();
      motion.removeEventListener('change', preference);
      document.removeEventListener('visibilitychange', sync);
      canvas.removeEventListener('webglcontextlost', lost);
      canvas.removeEventListener('webglcontextrestored', restore);
      field?.destroy();
    };
  });

  $effect(() => {
    if (!running || !visible || hidden || !supported) return;
    if (!field) {
      field = createField(canvas);
      if (!field) supported = false;
      return;
    }
    const render = field;
    let id = 0, last = 0, slowFrames = 0;
    function tick(now: number) {
      id = requestAnimationFrame(tick);
      const delta = now - last;
      if (delta < 32) return;
      const dt = last ? Math.min(.08, delta / 1000) : 0;
      if (last && delta > 59 && ++slowFrames >= 8) {
        render.easeLoad();
        slowFrames = 0;
      } else if (delta < 51) slowFrames = Math.max(0, slowFrames - 1);
      last = now;
      time += dt * .72;
      x += (targetX - x) * (1 - Math.exp(-dt * 5));
      y += (targetY - y) * (1 - Math.exp(-dt * 5));
      impulse = Math.max(0, impulse - dt * 1.05);
      render.draw(time, x, y, impulse);
      ready = true;
    }
    id = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(id);
  });

  const clamp = (n: number) => Math.max(-1, Math.min(1, n));
  function aim(e: PointerEvent) {
    if (!e.isPrimary || (!origin && e.pointerType === 'touch')) return;
    const rect = canvas.getBoundingClientRect();
    if (origin && Math.hypot(e.clientX-origin[0], e.clientY-origin[1]) > 5) dragged = true;
    targetX = clamp((e.clientX - rect.left) * 2 / rect.width - 1) * (origin ? 1 : .45);
    targetY = clamp(1 - (e.clientY - rect.top) * 2 / rect.height) * (origin ? 1 : .35);
  }
  function release() {
    origin = undefined;
    targetX = targetY = 0;
  }
  function turn(e: KeyboardEvent) {
    if (e.key === 'ArrowLeft') targetX = clamp(targetX - .25);
    else if (e.key === 'ArrowRight') targetX = clamp(targetX + .25);
    else if (e.key === 'ArrowUp') targetY = clamp(targetY + .25);
    else if (e.key === 'ArrowDown') targetY = clamp(targetY - .25);
    else return;
    e.preventDefault();
  }
  function toggle() {
    if (running) toggleCyberFx();
    else {
      if (!$cyberFxEnabled) toggleCyberFx();
      optedIn = true;
    }
  }
</script>

<div class="stage" class:expanded>
  <div class="art">
    <img src="/core.webp" alt="" fetchpriority="high" />
    <canvas bind:this={canvas} aria-hidden="true" class:ready></canvas>
  </div>
  {#if supported && running}
    <button class="surface" aria-label="Rotate sculpture with arrow keys or drag. Press to ripple."
      onpointerdown={e => {
        if (e.button !== 0 || !e.isPrimary) return;
        origin = [e.clientX, e.clientY];
        dragged = false;
        e.currentTarget.setPointerCapture(e.pointerId);
        aim(e);
      }}
      onpointermove={aim} onpointerup={release} onpointerleave={release}
      onpointercancel={release} onblur={release} onkeydown={turn}
      onclick={e => { if (!dragged || !e.detail) impulse = 1; }}
    ></button>
  {/if}
  <div class="tools">
    {#if supported}
      <button title={running ? 'Pause animation' : 'Play animation'} aria-label={running ? 'Pause animation' : 'Play animation'} onclick={toggle}>
        {#if running}<Pause size={13} fill="currentColor" />{:else}<Play size={13} fill="currentColor" />{/if}
      </button>
    {/if}
    <button title={expanded ? 'Exit full view' : 'Expand sculpture'} aria-label={expanded ? 'Exit full view' : 'Expand sculpture'} onclick={onexpand}>
      {#if expanded}<Minimize size={14} />{:else}<Maximize size={14} />{/if}
    </button>
  </div>
</div>

<style>
  .stage, .art, img, canvas { position:absolute; }
  .stage { inset:0; display:grid; place-items:center; pointer-events:none; }
  .art {
    height:102%; aspect-ratio:2.4; max-width:76%; display:grid; place-items:center;
    mask-image:linear-gradient(90deg,transparent,#000 22%,#000 78%,transparent);
  }
  img, canvas { width:100%; height:100%; mask-image:linear-gradient(transparent,#000 12%,#000 88%,transparent); }
  canvas { opacity:0; }
  canvas.ready { opacity:1; }
  button { pointer-events:auto; }
  .surface { position:absolute; inset:0 27% 13%; cursor:grab; touch-action:pan-y; background:none; border:0; }
  .surface:active { cursor:grabbing; }
  .tools { position:absolute; bottom:17px; right:28%; display:flex; gap:5px; }
  .tools button {
    display:grid; place-items:center; width:27px;height:25px; border:1px solid #8392c444;
    background:#080e1db0; color:#aabbd4; border-radius:5px;
  }
  .tools button:hover { color:var(--cyan); border-color:var(--cyan); }
  .expanded .art { height:min(82vh,49vw); max-width:none; }
  .expanded .surface { inset:0 0 10%; }
  .expanded .tools { bottom:4%; right:50%; transform:translateX(50%); gap:10px; }
  .expanded .tools button { width:40px;height:40px; }
  @media(max-width:700px){
    .stage:not(.expanded) .art { max-width:130%; }
    .stage:not(.expanded) .tools { bottom:6px; right:0; }
    .surface { inset:0 5% 14%; }
  }
</style>


