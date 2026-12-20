<script lang="ts">
  // Plugin-style rotary knob: 270° ring, accent arc, pointer, value well below.
  interface Props {
    value?: number;
    max?: number;
    size?: number;
    color?: string;
    label?: string;
    readout?: string;
    sub?: string;
  }

  let { value = 0, max = 100, size = 62, color = 'var(--cyan)', label = '', readout = '', sub = '' }: Props = $props();

  const uid = $props.id();
  const C = 2 * Math.PI * 44;
  const p = $derived(max > 0 && Number.isFinite(value) ? Math.max(0, Math.min(1, value / max)) : 0);
</script>

<div class="knob">
  {#if label}<div class="knob-label">{label}</div>{/if}
  <svg width={size} height={size} viewBox="0 0 100 100" aria-hidden="true">
    <defs>
      <radialGradient id="kb-{uid}" cx="50%" cy="32%" r="78%">
        <stop offset="0%" stop-color="#1d353a" />
        <stop offset="100%" stop-color="#071114" />
      </radialGradient>
    </defs>
    <circle
      cx="50" cy="50" r="44" fill="none" stroke="rgba(214,242,250,0.16)" stroke-width="3.2"
      stroke-linecap="round" stroke-dasharray="{0.75 * C} {C}" transform="rotate(135 50 50)"
    />
    <circle
      cx="50" cy="50" r="44" fill="none" stroke={color} stroke-width="3.2"
      stroke-linecap="round" stroke-dasharray="{0.75 * C * p} {C}" transform="rotate(135 50 50)"
      opacity={p > 0.004 ? 1 : 0}
      style="transition: stroke-dasharray 600ms cubic-bezier(0.4, 0, 0.2, 1);"
    />
    <circle cx="50" cy="50" r="35" fill="url(#kb-{uid})" stroke="rgba(214,242,250,0.12)" stroke-width="1" />
    <line
      x1="50" y1="21" x2="50" y2="36" stroke="#f2f5f2" stroke-width="3.4" stroke-linecap="round"
      style="transform: rotate({-135 + 270 * p}deg); transform-origin: 50px 50px; transition: transform 600ms cubic-bezier(0.4, 0, 0.2, 1);"
    />
  </svg>
  {#if readout}<div class="knob-well">{readout}</div>{/if}
  {#if sub}<div class="knob-sub" title={sub}>{sub}</div>{/if}
</div>

<style>
  .knob {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    min-width: 0;
    width: 100%;
  }
  .knob-label {
    font-family: var(--font-body);
    font-weight: 700;
    font-size: 12px;
    line-height: 1;
    color: var(--text-primary);
    white-space: nowrap;
  }
  .knob-well {
    min-width: 78px;
    max-width: 100%;
    padding: 6px 10px;
    text-align: center;
    background: var(--bg-inset);
    border: 1px solid rgba(214, 242, 250, 0.18);
    border-radius: 4px;
    font-family: var(--font-body);
    font-weight: 700;
    font-size: 12px;
    line-height: 1;
    font-variant-numeric: tabular-nums;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .knob-sub {
    max-width: 100%;
    font-size: 10px;
    line-height: 1.2;
    color: var(--text-tertiary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
