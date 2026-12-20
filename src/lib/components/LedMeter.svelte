<script lang="ts">
  // Plugin-style segmented vertical meter (PEAK / dBFS look).
  interface Props {
    value?: number;
    max?: number;
    label?: string;
    readout?: string;
    segments?: number;
  }

  let { value = 0, max = 100, label = '', readout = '', segments = 30 }: Props = $props();

  const lit = $derived(
    Math.round(Math.max(0, Math.min(1, max > 0 && Number.isFinite(value) ? value / max : 0)) * segments)
  );
</script>

<div class="led">
  <div class="led-bar">
    {#each Array(segments) as _, i}
      {@const idx = segments - 1 - i}
      <span class="seg" class:on={idx < lit} class:mid={idx >= segments * 0.55} class:hot={idx >= segments * 0.88}></span>
    {/each}
  </div>
  <div class="led-val">{readout}</div>
  <div class="led-label">{label}</div>
</div>

<style>
  .led {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    flex: 1;
    min-height: 0;
  }
  .led-bar {
    flex: 1;
    min-height: 90px;
    width: 18px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 2px;
    background: var(--bg-inset);
    border: 1px solid rgba(214, 242, 250, 0.12);
    border-radius: 3px;
  }
  .seg {
    flex: 1;
    border-radius: 1px;
    background: rgba(214, 242, 250, 0.07);
    transition: background 200ms linear;
  }
  .seg.on { background: var(--cyan); }
  .seg.on.mid { background: var(--cp-yellow); }
  .seg.on.hot { background: var(--red); }
  .led-val {
    font-family: var(--font-body);
    font-weight: 700;
    font-size: 10px;
    font-variant-numeric: tabular-nums;
    color: var(--cyan);
  }
  .led-label {
    font-family: var(--font-body);
    font-weight: 700;
    font-size: 9px;
    letter-spacing: 0.06em;
    color: var(--text-tertiary);
  }
</style>
