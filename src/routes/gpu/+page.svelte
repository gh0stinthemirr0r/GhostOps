<script lang="ts">
  import Clock from '@lucide/svelte/icons/clock';
  import MemoryStick from '@lucide/svelte/icons/memory-stick';
  import Thermometer from '@lucide/svelte/icons/thermometer';
  import Fan from '@lucide/svelte/icons/fan';
  import Zap from '@lucide/svelte/icons/zap';
  import Gpu from '@lucide/svelte/icons/gpu';
  import Video from '@lucide/svelte/icons/video';
  import ArrowUpDown from '@lucide/svelte/icons/arrow-up-down';
  import DeviceSummary from '$components/DeviceSummary.svelte';
  import { snapshot, gpuHistoryByIndex } from '$stores/telemetry';
  import { formatPercent, formatTemp, formatBytes, formatBytesPerSec } from '$lib/utils/format';

  let selection = $state(0);
  const devices = $derived($snapshot?.gpu_info ?? []);
  const index = $derived(selection < devices.length ? selection : 0);
  const info = $derived(devices[index]);
  const metrics = $derived($snapshot?.gpu_metrics[index]);
  const history = $derived($gpuHistoryByIndex[index] ?? []);
  const vramTotal = $derived(metrics?.vram_total_mb || info?.vram_total_mb);
  // The collector returns a zero total when the memory query fails.
  const vramUsed = $derived(metrics?.vram_total_mb ? metrics.vram_used_mb : null);
  const vramPercent = $derived(vramUsed != null && vramTotal > 0 ? vramUsed / vramTotal * 100 : null);
  const temp = $derived(metrics?.temperature_celsius);
  const power = $derived(metrics?.power_draw_watts);
  const limit = $derived(metrics?.power_limit_watts);
  const pcieLink = $derived([
    info?.pcie_gen ? 'Gen ' + info.pcie_gen : '',
    info?.pcie_width ? '×' + info.pcie_width : ''
  ].filter(Boolean).join(' '));

  function memory(mb: number) {
    return formatBytes(mb * 1024 * 1024, 2);
  }

  function throughput(kbps?: number | null) {
    return kbps == null ? '—' : formatBytesPerSec(kbps * 1024);
  }

  const readings = $derived([
    { icon: Clock, label: 'Core clock', value: metrics?.clock_core_mhz ? metrics.clock_core_mhz + ' MHz' : null },
    { icon: MemoryStick, label: 'Memory clock', value: metrics?.clock_memory_mhz ? metrics.clock_memory_mhz + ' MHz' : null },
    { icon: Thermometer, label: 'GPU temperature', value: temp ? formatTemp(temp) : null,
      tone: temp && temp >= 90 ? 'var(--red)' : temp && temp >= 75 ? 'var(--amber)' : undefined },
    { icon: Fan, label: 'Fan speed', value: metrics?.fan_speed_percent != null ? formatPercent(metrics.fan_speed_percent, 0) : null },
    { icon: Zap, label: limit ? 'Power / limit' : 'Power draw',
      value: limit ? (power?.toFixed(1) ?? '—') + ' / ' + limit.toFixed(0) + ' W' : power != null ? power.toFixed(1) + ' W' : null }
  ]);
</script>

{#snippet meter(label: string, percent: number | null | undefined, color: string)}
  <div class="meter">
    <div>
      <span>{label}</span>
      <strong style:color={percent == null ? undefined : color}>{percent == null ? '—' : formatPercent(percent)}</strong>
    </div>
    {#if percent != null}
      <div class="track" aria-hidden="true">
        <span style:background={color} style:width={Math.min(100, Math.max(0, percent)) + '%'}></span>
      </div>
    {/if}
  </div>
{/snippet}

<div class="graphics">
  {#if !$snapshot || !info}
    <section class="glass-panel empty" role="status">
      <Gpu size={34} strokeWidth={1.5} />
      {#if !$snapshot}
        <p>Waiting for GPU data…</p>
      {:else}
        <h2>No graphics adapter detected</h2>
        <p>Check the display driver and hardware inventory.</p>
        <a href="/hardware" class="btn btn-ghost">View hardware</a>
      {/if}
    </section>
  {:else}
    {#if devices.length > 1}
      <div class="adapters" role="group" aria-label="Graphics adapters">
        {#each devices as device, i}
          <button aria-pressed={index === i} onclick={() => selection = i}>
            <span>GPU {i}</span>{device.name}
          </button>
        {/each}
      </div>
    {/if}

    <DeviceSummary
      kind="GPU" model={info.name || 'Unknown GPU'}
      tags={[
        info.vendor,
        vramTotal ? memory(vramTotal) + ' VRAM' : '',
        info.driver_version ? 'Driver ' + info.driver_version : '',
        pcieLink ? 'PCIe ' + pcieLink : '',
        info.cuda_cores ? info.cuda_cores.toLocaleString() + ' CUDA cores' : '',
        info.compute_capability ? 'Compute capability ' + info.compute_capability : ''
      ]}
      usage={metrics?.gpu_usage_percent} {history} {readings}
    />

    {#if !metrics}
      <div class="glass-panel empty" role="status">
        <h2>Live metrics unavailable</h2>
        <p>The system identified this adapter, but its driver did not provide performance readings.</p>
      </div>
    {:else}
      <div class="details">
        <section class="glass-panel">
          <header class="panel-header">
            <h3 class="panel-title"><MemoryStick size={17} color="var(--magenta)" /> Video memory</h3>
          </header>
          <div class="panel-body">
            {@render meter('VRAM used', vramPercent, vramPercent != null && vramPercent >= 90 ? 'var(--amber)' : 'var(--cyan)')}
            <dl>
              <div><dt>In use</dt><dd>{vramUsed != null ? memory(vramUsed) : '—'}</dd></div>
              <div><dt>Available</dt><dd>{vramUsed != null && vramTotal ? memory(Math.max(0, vramTotal - vramUsed)) : '—'}</dd></div>
            </dl>
          </div>
        </section>

        <section class="glass-panel">
          <header class="panel-header">
            <h3 class="panel-title"><Video size={17} color="var(--magenta)" /> Video engines</h3>
          </header>
          <div class="panel-body">
            {@render meter('Encoder', metrics.encoder_usage_percent, 'var(--magenta)')}
            {@render meter('Decoder', metrics.decoder_usage_percent, 'var(--violet)')}
          </div>
        </section>

        <section class="glass-panel">
          <header class="panel-header">
            <h3 class="panel-title"><ArrowUpDown size={17} color="var(--magenta)" /> PCIe throughput</h3>
          </header>
          <div class="panel-body">
            <dl>
              <div><dt>Transmit</dt><dd>{throughput(metrics.pcie_throughput_tx_kbps)}</dd></div>
              <div><dt>Receive</dt><dd>{throughput(metrics.pcie_throughput_rx_kbps)}</dd></div>
              <div><dt>Link</dt><dd>{pcieLink || '—'}</dd></div>
            </dl>
          </div>
        </section>
      </div>
    {/if}
  {/if}
</div>

<style>
  .graphics {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 16px;
    container-type: inline-size;
  }
  .empty {
    display: grid;
    justify-items: center;
    text-align: center;
    padding: 48px 20px;
    gap: 12px;
    color: var(--text-secondary);
  }
  h2 { font: 700 20px var(--font-display); color: var(--text-primary); }
  .adapters { display: flex; gap: 8px; flex-wrap: wrap; }
  .adapters button {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 14px;
    text-align: left;
    color: var(--text-secondary);
    border: 1px solid var(--border-default);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    cursor: pointer;
    font: 600 13px var(--font-display);
  }
  .adapters span { white-space: nowrap; font: 500 11px var(--font-mono); }
  .adapters button:hover { color: var(--text-primary); }
  .adapters button[aria-pressed="true"] {
    color: var(--text-primary);
    border-color: color-mix(in srgb, var(--magenta) 60%, transparent);
    background: color-mix(in srgb, var(--magenta) 9%, transparent);
  }
  .adapters button[aria-pressed="true"] span { color: var(--magenta); }
  .details {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 16px;
  }
  .panel-body, dl { display: grid; gap: 14px; }
  .panel-body { color: var(--text-secondary); font-size: 13px; }
  .meter > div, dl > div {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }
  dd { color: var(--text-primary); font: 500 13px var(--font-mono); text-align: right; }
  .meter strong { font: 700 18px/1.2 var(--font-number); }
  .track {
    background: var(--border-default);
    height: 6px;
    border-radius: 2px;
    overflow: hidden;
    margin-top: 10px;
  }
  .track span { height: 100%; }
  .meter + .meter { margin-top: 8px; }
  @container (max-width: 750px) {
    .details { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .details section:last-child { grid-column: 1 / -1; }
  }
  @container (max-width: 510px) {
    .details { grid-template-columns: minmax(0, 1fr); }
    .adapters button { width: 100%; }
  }
</style>
