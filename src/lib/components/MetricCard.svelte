<script lang="ts">
  import Knob from './Knob.svelte';

  interface Props {
    label?: string;
    value?: string | number;
    unit?: string;
    percent?: number;
    icon?: string;
    trend?: 'up' | 'down' | 'stable';
    status?: 'ok' | 'warning' | 'critical';
    subtitle?: string;
    delay?: number;
  }

  let {
    label = '', value = '', unit = '', percent = 0,
    icon = '', trend = 'stable', status = 'ok', subtitle = '',
    delay = 0
  }: Props = $props();

  const KEEP = new Set(['CPU', 'GPU', 'VRAM', 'RAM', 'IO', 'I/O', 'FPS', 'API', 'DNS', 'IP', 'SSD', 'HDD']);

  // "CPU USAGE" -> "CPU Usage": plugin labels are title case, acronyms kept.
  const prettyLabel = $derived(
    label
      .split(' ')
      .map(w => (KEEP.has(w) || w !== w.toUpperCase() ? w : w.charAt(0) + w.slice(1).toLowerCase()))
      .join(' ')
  );

  const color = $derived(
    status === 'critical' ? 'var(--red)' : status === 'warning' ? 'var(--amber)' : 'var(--cyan)'
  );

  const arrow = $derived(trend === 'up' ? ' ↑' : trend === 'down' ? ' ↓' : '');
  const readout = $derived(`${value}${unit ? ' ' + unit : ''}${arrow}`);
</script>

<div class="metric-card animate-in" style="animation-delay: {delay}ms;">
  <Knob label={prettyLabel} value={percent} {color} {readout} sub={subtitle} />
</div>
