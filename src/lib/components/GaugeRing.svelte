<script lang="ts">
  import Knob from './Knob.svelte';

  interface Props {
    value?: number;
    max?: number;
    size?: number;
    strokeWidth?: number;
    label?: string;
    unit?: string;
    color?: string;
  }

  let { value = 0, max = 100, size = 120, strokeWidth = 8, label = '', unit = '', color = 'var(--cyan)' }: Props = $props();
</script>

<div class="gauge-knob" style="min-width: {size}px;">
  <Knob {value} {max} {size} {color} {label} readout={`${value.toFixed(0)}${unit ? ' ' + unit : ''}`} />
</div>

<style>
  .gauge-knob {
    display: inline-flex;
    justify-content: center;
  }
</style>
