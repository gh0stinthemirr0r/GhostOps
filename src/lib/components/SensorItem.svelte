<script lang="ts">
  import StatusDot from './StatusDot.svelte';
  import type { SensorReading } from '$types/ghost';

  interface Props {
    sensor: SensorReading;
    compact?: boolean;
  }

  let { sensor, compact = false }: Props = $props();

  const dotStatus = $derived(
    sensor.status === 'Normal' ? 'ok' :
    sensor.status === 'Warning' ? 'warning' :
    sensor.status === 'Critical' ? 'critical' : 'unknown'
  );

  const valueColor = $derived(
    sensor.status === 'Warning' ? 'var(--amber)' :
    sensor.status === 'Critical' ? 'var(--red)' :
    'var(--cyan)'
  );

  const rangePercent = $derived.by(() => {
    if (sensor.critical_threshold && sensor.min_value !== null) {
      const range = sensor.critical_threshold - sensor.min_value;
      return range > 0 ? ((sensor.value - sensor.min_value) / range) * 100 : 50;
    }
    return null;
  });
</script>

<div class="sensor-item" class:compact>
  <div class="sensor-name">{sensor.label}</div>
  <div class="sensor-value" style="color: {valueColor};">
    <StatusDot status={dotStatus} size={6} />
    {sensor.value.toFixed(1)}{sensor.unit}
  </div>
  {#if !compact}
    <div class="sensor-range">
      {#if sensor.min_value !== null}Min: {sensor.min_value.toFixed(0)}{sensor.unit}{/if}
      {#if sensor.max_value !== null} &bull; Max: {sensor.max_value.toFixed(0)}{sensor.unit}{/if}
      {#if sensor.critical_threshold !== null} &bull; Crit: {sensor.critical_threshold.toFixed(0)}{sensor.unit}{/if}
    </div>
    {#if rangePercent !== null}
      <div class="sensor-range-bar">
        <div class="indicator" style="left: {Math.min(100, Math.max(0, rangePercent!))}%;"></div>
      </div>
    {/if}
  {/if}
</div>

<style>
  .compact {
    padding: 6px 8px;
  }
  .compact .sensor-name {
    font-size: 9px;
  }
  .compact .sensor-value {
    font-size: 14px;
  }
</style>
