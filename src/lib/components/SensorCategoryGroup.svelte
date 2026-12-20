<script lang="ts">
  import StatusDot from './StatusDot.svelte';
  import SensorSparkline from './SensorSparkline.svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import type { SensorReading } from '$types/ghost';

  interface Props {
    category: string;
    icon: LucideIcon;
    selected?: string | null;
    sensors: SensorReading[];
    expanded?: boolean;
    sparklineData?: Map<string, number[]>;
    slopeData?: Map<string, number>;
    onSensorClick?: (sensorId: string) => void;
  }

  let {
    category,
    icon: Icon,
    selected = null,
    sensors,
    expanded = true,
    sparklineData = new Map(),
    slopeData = new Map(),
    onSensorClick
  }: Props = $props();

  let isExpanded = $derived(expanded);

  const averageValue = $derived.by(() => {
    if (!sensors.length || sensors.some(s => s.unit !== sensors[0].unit)) return null;
    const sum = sensors.reduce((acc, s) => acc + s.value, 0);
    return sum / sensors.length;
  });

  const avgDisplay = $derived.by(() => {
    const avg = averageValue;
    if (avg === null) return '';
    const unit = sensors.length > 0 ? sensors[0].unit : '';
    return `AVG ${avg.toFixed(0)}${unit}`;
  });

  function dotStatus(status: string): 'ok' | 'warning' | 'critical' | 'unknown' {
    if (status === 'Normal') return 'ok';
    if (status === 'Warning') return 'warning';
    if (status === 'Critical') return 'critical';
    return 'unknown';
  }

  function sparklineColor(status: string): string {
    if (status === 'Warning') return 'var(--amber)';
    if (status === 'Critical') return 'var(--red)';
    return 'var(--cyan)';
  }

  function thresholdDisplay(sensor: SensorReading): string {
    const parts: string[] = [];
    if (sensor.max_value !== null) parts.push(`${sensor.max_value.toFixed(0)}`);
    if (sensor.critical_threshold !== null) parts.push(`${sensor.critical_threshold.toFixed(0)}${sensor.unit}`);
    if (parts.length === 2) return `${parts[0]}/${parts[1]}`;
    if (parts.length === 1) return parts[0];
    return '\u2014';
  }

  function toggleExpanded() {
    isExpanded = !isExpanded;
  }

  function handleSensorClick(sensorId: string) {
    onSensorClick?.(sensorId);
  }
</script>

<div class="category-group" class:collapsed={!isExpanded}>
  <!-- Category Header -->
  <button class="category-header" onclick={toggleExpanded} aria-expanded={isExpanded}>
    <span class="chevron" class:rotated={!isExpanded}>{'\u25BC'}</span>
    <Icon size={16} />
    <span class="category-name">{category}</span>
    <span class="sensor-count">({sensors.length} sensor{sensors.length !== 1 ? 's' : ''})</span>
    <span class="category-avg">{avgDisplay}</span>
  </button>

  <!-- Sensor Rows -->
  {#if isExpanded}
    <div class="sensor-rows">
      {#each sensors as sensor, i (sensor.sensor_id)}
        <button
          class="sensor-row"
          onclick={() => handleSensorClick(sensor.sensor_id)}
          class:selected={selected === sensor.sensor_id}
          aria-expanded={selected === sensor.sensor_id}
          aria-label="{sensor.label}, {sensor.value.toFixed(1)}{sensor.unit}, {sensor.status}"
        >
          <span class="tree-line" aria-hidden="true">{i === sensors.length - 1 ? '\u2514\u2500' : '\u251C\u2500'}</span>
          <StatusDot status={dotStatus(sensor.status)} size={6} />
          <span class="sensor-label" title={sensor.label}>{sensor.label}</span>
          <span class="sensor-value" class:warning={sensor.status === 'Warning'} class:critical={sensor.status === 'Critical'}>
            {sensor.value.toFixed(1)}{sensor.unit}
          </span>
          <span class="sensor-sparkline">
            {#if sparklineData.has(sensor.sensor_id)}
              <SensorSparkline
                data={sparklineData.get(sensor.sensor_id) ?? []}
                width={90}
                height={24}
                color={sparklineColor(sensor.status)}
                showArea={false}
                extrapolationSlope={slopeData.get(sensor.sensor_id) ?? null}
              />
            {/if}
          </span>
          <span class="sensor-threshold">{thresholdDisplay(sensor)}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .category-group {
    border: 1px solid var(--glass-border);
    border-radius: var(--radius-lg);
    background: var(--glass-bg);
    overflow: hidden;
    margin-bottom: var(--space-2);
  }

  .category-header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    padding: var(--space-3) var(--space-4);
    background: rgba(131, 238, 213, 0.03);
    border: none;
    border-bottom: 1px solid var(--border-subtle);
    color: var(--text-primary);
    cursor: pointer;
    font-family: var(--font-body);
    font-size: var(--text-sm);
    text-align: left;
    transition: background var(--duration-fast) var(--ease-smooth);
    user-select: none;
  }

  .collapsed .category-header {
    border-bottom: none;
  }

  .category-header:hover {
    background: rgba(131, 238, 213, 0.06);
  }

  .chevron {
    font-size: 10px;
    color: var(--text-tertiary);
    transition: transform 200ms var(--ease-smooth);
    display: inline-block;
    width: 14px;
    text-align: center;
  }

  .chevron.rotated {
    transform: rotate(-90deg);
  }

  .category-name {
    font-family: var(--font-display);
    font-size: var(--text-md);
    font-weight: 600;
    color: var(--cyan);
  }

  .sensor-count {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
    padding: 1px 6px;
    background: rgba(131, 238, 213, 0.08);
    border-radius: var(--radius-full);
  }

  .category-avg {
    margin-left: auto;
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-secondary);
    font-weight: 600;
  }

  .sensor-rows {
    display: flex;
    flex-direction: column;
  }

  .sensor-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 6px var(--space-4) 6px var(--space-5);
    border: none;
    border-bottom: 1px solid var(--border-subtle);
    background: transparent;
    color: var(--text-primary);
    cursor: pointer;
    font-family: var(--font-body);
    font-size: var(--text-sm);
    text-align: left;
    width: 100%;
    transition: background var(--duration-fast) var(--ease-smooth);
  }

  .sensor-row:last-child {
    border-bottom: none;
  }

  .sensor-row:hover {
    background: rgba(131, 238, 213, 0.03);
  }

  .tree-line {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    width: 20px;
    flex-shrink: 0;
  }

  .sensor-label {
    flex: 1;
    min-width: 0;
    font-size: var(--text-sm);
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sensor-value {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--cyan);
    min-width: 70px;
    text-align: right;
  }

  .sensor-value.warning {
    color: var(--amber);
  }

  .sensor-value.critical {
    color: var(--red);
  }

  .sensor-sparkline {
    width: 90px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .sensor-threshold {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-tertiary);
    min-width: 70px;
    text-align: right;
  }
  .sensor-row.selected { background: #20ddff0d; }
  @media (max-width: 680px) {
    .category-header { flex-wrap: wrap; padding-inline: var(--space-3); }
    .category-avg { font-size: var(--text-xs); }
    .sensor-row { padding: var(--space-2) var(--space-3); }
    .tree-line, .sensor-threshold { display: none; }
  }
  @media (max-width: 480px) {
    .category-avg, .sensor-sparkline { display: none; }
  }
</style>
