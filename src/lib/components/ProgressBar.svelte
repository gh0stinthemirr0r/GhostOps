<script lang="ts">
  interface Props {
    value?: number;
    max?: number;
    height?: number;
    color?: 'neon' | 'warning' | 'critical' | 'info' | 'auto';
    showLabel?: boolean;
    animated?: boolean;
  }

  let { value = 0, max = 100, height = 4, color = 'neon', showLabel = false, animated = true }: Props = $props();

  const percent = $derived(Math.min(100, (value / max) * 100));

  const fillColor = $derived.by(() => {
    if (color === 'auto') {
      if (percent >= 90) return 'critical';
      if (percent >= 75) return 'warning';
      return 'neon';
    }
    return color;
  });

  const gradientMap: Record<string, string> = {
    neon: 'linear-gradient(90deg, var(--cyan), var(--violet))',
    warning: 'linear-gradient(90deg, var(--amber), var(--red))',
    critical: 'var(--red)',
    info: 'linear-gradient(90deg, var(--blue), var(--cyan))'
  };
</script>

<div class="progress-bar" style="height: {height}px;">
  <div
    class="progress-bar-fill"
    class:shimmer={animated}
    style="width: {percent}%; background: {gradientMap[fillColor] || gradientMap.neon};"
  ></div>
  {#if showLabel}
    <span class="progress-label">{percent.toFixed(0)}%</span>
  {/if}
</div>

<style>
  .progress-label {
    position: absolute;
    right: 4px;
    top: 50%;
    transform: translateY(-50%);
    font-family: var(--font-mono);
    font-size: 9px;
    color: var(--text-tertiary);
  }
</style>
