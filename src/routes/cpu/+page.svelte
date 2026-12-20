<script lang="ts">
  import Clock from '@lucide/svelte/icons/clock';
  import Thermometer from '@lucide/svelte/icons/thermometer';
  import Zap from '@lucide/svelte/icons/zap';
  import PlugZap from '@lucide/svelte/icons/plug-zap';
  import Gauge from '@lucide/svelte/icons/gauge';
  import Grid from '@lucide/svelte/icons/grid-3x3';
  import Layers from '@lucide/svelte/icons/layers';
  import Binary from '@lucide/svelte/icons/binary';
  import X from '@lucide/svelte/icons/x';
  import DeviceSummary from '$components/DeviceSummary.svelte';
  import { snapshot, cpuHistory } from '$stores/telemetry';
  import { formatBytes, formatPercent, formatTemp } from '$lib/utils/format';

  const info = $derived($snapshot?.cpu_info);
  const metrics = $derived($snapshot?.cpu_metrics);
  const cores = $derived(metrics?.per_core_usage ?? []);
  const temperatures = $derived(metrics?.per_core_temperature ?? []);
  const clocks = $derived(metrics?.per_core_frequency_mhz.filter(mhz => mhz > 0) ?? []);
  const averageClock = $derived(clocks.reduce((sum, mhz) => sum + mhz, 0) / clocks.length);
  const temp = $derived(metrics?.temperature_celsius);
  const instructions = $derived([...new Set(info?.instruction_sets)]);
  let selectedCore = $state<number | null>(null);

  $effect(() => {
    if (selectedCore !== null && selectedCore >= cores.length) selectedCore = null;
  });

  function clock(mhz?: number) {
    if (!mhz || mhz < 0) return null;
    return mhz < 1000 ? Math.round(mhz) + ' MHz' : (mhz / 1000).toFixed(2) + ' GHz';
  }

  const readings = $derived([
    { icon: Clock, label: 'Average clock', value: clock(averageClock) },
    { icon: Thermometer, label: 'CPU temperature', value: temp != null ? formatTemp(temp) : null,
      tone: temp != null && temp >= 90 ? 'var(--red)' : temp != null && temp >= 75 ? 'var(--amber)' : undefined },
    { icon: Zap, label: 'Power draw', value: metrics?.power_draw_watts != null ? metrics.power_draw_watts.toFixed(1) + ' W' : null },
    { icon: PlugZap, label: 'Voltage', value: metrics?.voltage != null ? metrics.voltage.toFixed(3) + ' V' : null },
    { icon: Gauge, label: 'Throttling', value: metrics?.throttle_detected ? 'Detected' : 'None reported',
      tone: metrics?.throttle_detected ? 'var(--red)' : 'var(--green)' }
  ]);
</script>

<div class="processor">
  {#if !info || !metrics}
    <div class="glass-panel waiting" role="status">Waiting for CPU data…</div>
  {:else}
    <DeviceSummary
      kind="CPU" model={info.model_name || 'Unknown CPU'}
      tags={[
        info.vendor, info.architecture,
        info.physical_cores + ' cores', info.logical_cores + ' threads',
        info.base_frequency_mhz > 0 ? clock(info.base_frequency_mhz) + ' base' : '',
        info.microcode_version ? 'Microcode ' + info.microcode_version : ''
      ]}
      usage={metrics.global_usage_percent} history={$cpuHistory}
      {readings} {selectedCore} clearCore={() => selectedCore = null}
    />

    <section class="glass-panel">
      <header class="panel-header">
        <h3 class="panel-title"><Grid size={16} color="var(--cyan)" /> Logical cores <span class="count-badge">{cores.length}</span></h3>
        {#if selectedCore !== null}
          <button class="clear" onclick={() => selectedCore = null}>
            Remove Core {selectedCore} from chart <X size={14} />
          </button>
        {:else if cores.length}
          <span class="hint">Select a core to compare its history</span>
        {/if}
      </header>
      <div class="panel-body">
        <div class="matrix">
          {#each cores as usage, index}
            {@const mhz = metrics.per_core_frequency_mhz[index]}
            {@const celsius = temperatures.length === cores.length ? temperatures[index] : null}
            <button class="cell" aria-pressed={selectedCore === index}
              title={selectedCore === index ? 'Remove from chart' : 'Compare with overall CPU usage'}
              style:--meter={usage >= 90 ? 'var(--red)' : usage >= 70 ? 'var(--amber)' : 'var(--cyan)'}
              onclick={() => selectedCore = selectedCore === index ? null : index}>
              <span>Core {index}</span>
              <b>{formatPercent(usage, 0)}</b>
              <span class="load" aria-hidden="true"><i style:width={Math.min(100, Math.max(0, usage)) + '%'}></i></span>
              <span class="frequency">{clock(mhz) ?? '—'}</span>
              {#if celsius != null}<span class="temperature">{formatTemp(celsius)}</span>{/if}
            </button>
          {/each}
        </div>
        {#if !cores.length}<p>Per-core readings are unavailable.</p>{/if}
        {#if temperatures.length > 0 && temperatures.length !== cores.length}
          <!-- Some collectors report a list of physical sensors, not one per logical thread. -->
          <div class="sensors">
            <span>CPU temperature sensors</span>
            {#each temperatures as value, index}<span title="Sensor {index + 1}">{formatTemp(value)}</span>{/each}
          </div>
        {/if}
      </div>
    </section>

    <div class="details">
      <section class="glass-panel">
        <header class="panel-header">
          <h3 class="panel-title"><Layers size={16} color="var(--cyan)" /> Cache sizes</h3>
        </header>
        <dl class="panel-body">
          {#each [info.cache_l1, info.cache_l2, info.cache_l3] as kb, index}
            <div>
              <dt>L{index + 1}</dt>
              <dd>{kb ? formatBytes(kb * 1024, 2) : '—'}</dd>
            </div>
          {/each}
        </dl>
      </section>
      <section class="glass-panel">
        <header class="panel-header">
          <h3 class="panel-title"><Binary size={16} color="var(--cyan)" /> Detected instruction sets</h3>
        </header>
        <div class="panel-body">
          {#if instructions.length}
            <ul>
              {#each instructions as instruction}<li>{instruction}</li>{/each}
            </ul>
          {:else}
            <p>No instruction sets reported.</p>
          {/if}
        </div>
      </section>
    </div>
  {/if}
</div>

<style>
  .processor {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    container-type: inline-size;
    gap: 16px;
  }
  .waiting { padding: 60px 16px; text-align: center; color: var(--text-secondary); }
  .panel-header { flex-wrap: wrap; gap: 8px; }
  .hint, .clear, p { font-size: 13px; color: var(--text-secondary); }
  .clear {
    background: none;
    border: 0;
    cursor: pointer;
    display: inline-flex;
    gap: 5px;
    align-items: center;
    color: var(--violet);
    font-family: inherit;
  }
  .clear:hover { color: var(--text-primary); }
  .matrix {
    display: grid;
    gap: 8px;
    grid-template-columns: repeat(auto-fit, minmax(min(115px, 100%), 1fr));
  }
  .cell {
    background: var(--bg-primary);
    border: 1px solid var(--border-default);
    border-radius: var(--radius-sm);
    font: 400 11px var(--font-mono);
    color: var(--text-secondary);
    cursor: pointer;
    padding: 10px;
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 7px 3px;
    align-items: baseline;
    text-align: left;
    transition: background-color 140ms, border-color 140ms;
  }
  .cell:hover {
    background: color-mix(in srgb, var(--cyan) 6%, transparent);
    border-color: color-mix(in srgb, var(--cyan) 55%, transparent);
  }
  .cell[aria-pressed="true"] {
    background: color-mix(in srgb, var(--violet) 10%, transparent);
    border-color: var(--violet);
    color: var(--text-primary);
  }
  .cell b {
    font: 700 16px/1 var(--font-number);
    color: var(--meter);
    justify-self: end;
  }
  .load {
    grid-column: 1 / -1;
    height: 4px;
    background: var(--border-default);
    border-radius: 1px;
    overflow: hidden;
  }
  .load i { height: 100%; display: block; background: var(--meter); }
  .frequency, .temperature { font-size: 10px; }
  .temperature { justify-self: end; }
  ul, .sensors {
    display: flex;
    gap: 7px;
    flex-wrap: wrap;
    list-style: none;
    font: 400 11px var(--font-mono);
  }
  .sensors { margin-top: 16px; gap: 12px; color: var(--text-secondary); }
  li {
    padding: 4px 8px;
    color: var(--cyan);
    background: color-mix(in srgb, var(--cyan) 7%, transparent);
    border: 1px solid color-mix(in srgb, var(--cyan) 18%, transparent);
    border-radius: var(--radius-sm);
  }
  .details { display: grid; grid-template-columns: 1fr 1.4fr; gap: 16px; }
  dl { display: grid; grid-template-columns: repeat(3, 1fr); }
  dl div { padding: 0 10px; text-align: center; }
  dl div + div { border-left: 1px solid var(--border-subtle); }
  dt { font: 500 12px var(--font-mono); color: var(--text-secondary); }
  dd { font: 700 18px var(--font-number); margin-top: 4px; }
  @container (max-width: 780px) {
    .details { grid-template-columns: minmax(0, 1fr); }
    dl div { padding: 0 3px; }
    dd { font-size: 16px; }
  }
</style>
