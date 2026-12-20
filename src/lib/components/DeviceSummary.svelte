<script lang="ts">
  import Cpu from '@lucide/svelte/icons/cpu';
  import Gpu from '@lucide/svelte/icons/gpu';
  import Activity from '@lucide/svelte/icons/activity';
  import X from '@lucide/svelte/icons/x';
  import TimelineChart from './TimelineChart.svelte';
  import { formatPercent } from '$lib/utils/format';

  interface Props {
    kind: 'CPU' | 'GPU';
    model: string;
    tags: string[];
    usage?: number;
    history: { time: string; usage: number; temp: number | null; cores?: number[] }[];
    readings: { label: string; icon: typeof Cpu; value: string | null; tone?: string }[];
    selectedCore?: number | null;
    clearCore?: () => void;
  }

  let { kind, model, tags, usage, history, readings, selectedCore = null, clearCore }: Props = $props();
  let showTemp = $state(true);
  const isCpu = $derived(kind === 'CPU');
  const available = $derived(usage != null && Number.isFinite(usage));
  const loads = $derived(history.map(point => point.usage));
  const valid = $derived(loads.filter(Number.isFinite));
  const average = $derived(valid.reduce((a, b) => a + b, 0) / valid.length);
  const temperatures = $derived(history.map(point => point.temp ?? NaN));
  const hasTemperature = $derived(temperatures.some(Number.isFinite));
  const series = $derived.by(() => {
    const result = [{
      label: kind + ' usage %', data: loads, color: isCpu ? '#2de7f4' : '#ff58bc',
      fill: true, borderDash: [] as number[]
    }];
    if (showTemp && hasTemperature) {
      result.push({
        label: 'Temperature °C', data: temperatures, color: '#ffbb63', fill: false, borderDash: [5, 4]
      });
    }
    const core = selectedCore;
    if (core !== null) {
      result.push({
        label: 'Core ' + core + ' %', data: history.map(point => point.cores?.[core] ?? NaN),
        color: '#af89ff', fill: false, borderDash: []
      });
    }
    return result;
  });
</script>

<div class="device" class:graphics={!isCpu}>
  <section class="glass-panel identity">
    <div class="chip" aria-hidden="true">
      {#if isCpu}<Cpu size={32} strokeWidth={1.5} />{:else}<Gpu size={32} strokeWidth={1.5} />{/if}
    </div>
    <div class="model">
      <h2>{model}</h2>
      <ul>
        {#each tags.filter(Boolean) as tag}
          <li>{tag}</li>
        {/each}
      </ul>
    </div>
    {#if available && usage != null}
      <div class="load">
        <span>Utilization</span>
        <strong>{usage.toFixed(1)}<small>%</small></strong>
        <span class="track" aria-hidden="true">
          <span style:width={Math.min(100, Math.max(0, usage)) + '%'}></span>
        </span>
      </div>
    {/if}
  </section>

  {#if available}
    <div class="panels">
      <section class="glass-panel">
        <header class="panel-header">
          <h3 class="panel-title"><Activity size={16} color="var(--accent-color)" /> Performance history</h3>
          {#if valid.length}
            <div class="stats">
              <span>Avg <b>{formatPercent(average)}</b></span>
              <span>Peak <b>{formatPercent(Math.max(...valid))}</b></span>
            </div>
          {/if}
        </header>
        <div class="panel-body">
          <div class="legend">
            <span>{kind} usage %</span>
            {#if hasTemperature}
              <button class="thermal" aria-pressed={showTemp} onclick={() => showTemp = !showTemp}>
                Temperature °C
              </button>
            {/if}
            {#if selectedCore !== null}
              <button class="overlay" onclick={clearCore} aria-label="Remove Core {selectedCore} from chart">
                Core {selectedCore} % <X size={13} />
              </button>
            {/if}
          </div>
          {#if history.length > 1}
            <div role="img" aria-label="{kind} utilization over {history.length} samples. Current usage {usage?.toFixed(1)} percent.">
              <TimelineChart labels={history.map(point => point.time)} {series}
                yAxes={[{ id: 'y', label: 'Usage', position: 'left', min: 0, max: Math.max(100, ...temperatures.filter(Number.isFinite)) }]}
                height={194} />
            </div>
          {:else}
            <p class="placeholder" role="status">Waiting for more samples…</p>
          {/if}
        </div>
      </section>

      <section class="glass-panel readings">
        <header class="panel-header"><h3 class="panel-title">Operating metrics</h3></header>
        <dl>
          {#each readings as { label, value, icon: Icon, tone }}
            <div>
              <dt><Icon size={15} strokeWidth={1.75} /> {label}</dt>
              <dd class:unavailable={!value} style:color={tone}>
                {#if value}{value}{:else}<span aria-label="Unavailable" title="Unavailable">—</span>{/if}
              </dd>
            </div>
          {/each}
        </dl>
      </section>
    </div>
  {/if}
</div>

<style>
  .device {
    --accent-color: var(--cyan);
    container-type: inline-size;
    display: grid;
    gap: 16px;
    min-width: 0;
    grid-template-columns: minmax(0, 1fr);
  }
  .graphics { --accent-color: var(--magenta); }

  .identity {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 20px;
    isolation: isolate;
    padding: 22px 24px;
    background: linear-gradient(105deg, color-mix(in srgb, var(--accent-color) 7%, transparent), transparent 48%), var(--glass-bg);
  }
  .identity::before {
    content: '';
    position: absolute;
    inset: 0;
    pointer-events: none;
    z-index: -1;
    background: radial-gradient(circle, var(--accent-color) 1px, transparent 1px) 0 0 / 10px 10px;
    mask-image: linear-gradient(115deg, transparent 45%, black 70%, transparent 95%);
    opacity: .13;
  }
  .chip {
    color: var(--accent-color);
    display: grid;
    place-items: center;
    width: 60px;
    height: 60px;
    border: 1px solid color-mix(in srgb, currentColor 38%, transparent);
    border-radius: var(--radius-md);
    box-shadow: inset 0 0 18px color-mix(in srgb, currentColor 10%, transparent);
  }
  .model { overflow-wrap: anywhere; }
  h2 {
    font: 700 clamp(19px, 2.2cqi, 26px)/1.2 var(--font-display);
    letter-spacing: -.025em;
  }
  ul, .stats, .legend, .panel-header { display: flex; align-items: center; flex-wrap: wrap; }
  ul {
    list-style: none;
    margin-top: 9px;
    gap: 6px 0;
    font: 400 12px/1.25 var(--font-mono);
    color: var(--text-secondary);
  }
  li:not(:last-child) {
    border-right: 1px solid var(--border-default);
    margin-right: 12px;
    padding-right: 12px;
  }
  .load {
    width: clamp(185px, 22cqi, 280px);
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 10px;
    align-items: baseline;
    font: 500 11px var(--font-mono);
    letter-spacing: .07em;
    text-transform: uppercase;
    color: var(--text-secondary);
  }
  .load strong {
    font: 700 38px/1 var(--font-number);
    letter-spacing: -.03em;
    color: var(--accent-color);
  }
  .load small { font-size: 21px; margin-left: 3px; }
  .track {
    grid-column: 1 / -1;
    height: 8px;
    background: var(--border-subtle);
    mask-image: repeating-linear-gradient(90deg, black 0 6px, transparent 6px 8px);
  }
  .track span { display: block; height: 100%; background: var(--accent-color); }

  .panels {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(280px, 1fr);
    gap: 16px;
  }
  .panels section { min-width: 0; }
  .panel-header { gap: 8px; }
  .stats, .legend {
    gap: 6px 16px;
    font: 400 11px var(--font-mono);
    color: var(--text-secondary);
  }
  .stats b { color: var(--text-primary); font-weight: 500; }
  .legend { margin: -4px 0 12px; }
  .legend > * {
    display: flex;
    gap: 7px;
    align-items: center;
    padding: 6px 0;
    font: inherit;
    color: inherit;
    background: transparent;
    border: none;
  }
  .legend > *::before { content: ''; width: 18px; border-top: 2px solid var(--accent-color); }
  .legend .thermal::before { border-top: 2px dashed #ffbb63; }
  .legend .overlay::before { border-color: var(--violet); }
  .legend button { cursor: pointer; }
  .legend button:hover { color: var(--text-primary); }
  .legend [aria-pressed="false"] { text-decoration: line-through; color: var(--text-tertiary); }
  .legend [aria-pressed="false"]::before { border-color: currentColor; }
  .placeholder {
    height: 194px;
    display: grid;
    place-items: center;
    color: var(--text-secondary);
  }
  .readings { display: flex; flex-direction: column; }
  dl {
    display: grid;
    flex: 1;
    grid-auto-rows: 1fr;
    padding: 4px 18px;
  }
  dl > div, dt { display: flex; align-items: center; gap: 10px; }
  dl > div { justify-content: space-between; min-height: 40px; }
  dl > div + div { border-top: 1px solid var(--border-subtle); }
  dt { color: var(--text-secondary); font-size: 13px; }
  dd { font: 500 13px var(--font-mono); text-align: right; }
  .unavailable { color: var(--text-tertiary); }

  @container (max-width: 750px) {
    .panels { grid-template-columns: minmax(0, 1fr); }
    .identity { gap: 14px; padding: 16px; }
    .chip { width: 48px; height: 48px; }
    .load strong { font-size: 32px; }
  }
  @container (max-width: 590px) {
    .identity { grid-template-columns: auto 1fr; }
    .load { grid-column: 1 / -1; width: auto; }
    .model ul { font-size: 11px; }
    .chip { align-self: start; }
    dl { padding: 4px 14px; }
    dt, dd { font-size: 12px; }
  }
</style>
