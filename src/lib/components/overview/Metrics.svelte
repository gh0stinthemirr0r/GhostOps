<script lang="ts">
  import { telemetryHistory, snapshot, totalNetRx, totalNetTx } from '$stores/telemetry';
  import { formatBytes, formatBytesPerSec, formatFrequency, formatTemp, formatVramPair } from '$lib/utils/format';
  import { colors, trace, type Metric } from './plot';
  import { icons } from '$lib/navigation';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import Down from '@lucide/svelte/icons/arrow-down';
  import Up from '@lucide/svelte/icons/arrow-up';
  import Thermometer from '@lucide/svelte/icons/thermometer';

  const gpu = $derived($snapshot?.gpu_metrics[0]);
  const cpu = $derived($snapshot?.cpu_metrics);
  const ram = $derived($snapshot?.memory);
  const net = $derived(!!$snapshot?.network_metrics.length);
  const vram = $derived(gpu && formatVramPair(gpu.vram_used_mb, gpu.vram_total_mb));
  const download = $derived(formatBytesPerSec($totalNetRx).split(' '));
  const entries = $derived([
    { key:'cpu', route:'cpu', label:'CPU', temp:cpu?.temperature_celsius, value:cpu?.global_usage_percent.toFixed(1), unit:'%',
      sub:$snapshot ? $snapshot.cpu_info.model_name : 'Waiting for readings' },
    { key:'gpu', route:'gpu', label:'GPU', temp:gpu?.temperature_celsius, value:gpu?.gpu_usage_percent.toFixed(1), unit:'%',
      sub:$snapshot?.gpu_info[0]?.name ?? ($snapshot ? 'No GPU metrics' : 'Waiting for readings') },
    { key:'memory', route:'memory', label:'Memory', temp:null, value:ram?.usage_percent.toFixed(1), unit:'%',
      sub:ram ? formatBytes(ram.used_bytes) + ' / ' + formatBytes(ram.total_bytes) : 'Waiting for readings' },
    { key:'rx', route:'network', label:'Network', temp:null, value:net ? download[0] : null, unit:download[1],
      sub:net ? formatBytesPerSec($totalNetTx) : 'No network readings' }
  ] as const);
  const plots = $derived.by(() => {
    const recent = $telemetryHistory.slice(-55);
    return (['cpu','gpu','memory','rx'] as Metric[]).map(key => {
      const values = recent.flatMap(p => p[key] ?? []);
      if (values.length < 2) return null;
      const low = Math.min(...values), high = Math.max(...values);
      const margin = Math.max(key === 'rx' ? 1 : 4, (high-low)*.16);
      return trace(recent,key,recent[0].timestamp,recent.at(-1)!.timestamp,low-margin,high+margin);
    });
  });
</script>

<div class="cards">
  {#each entries as entry, i}
    {@const Icon = icons[entry.route]}
    {@const plot = plots[i]}
    <a class="glass-panel card" href={'/'+entry.route} style:--tone={colors[entry.key]}
      aria-label={entry.label + ' ' + (entry.value ? entry.value + entry.unit : 'unavailable') + ' · View details'}
      title={entry.key === 'gpu' && vram ? 'VRAM ' + vram.value + ' ' + vram.unit :
        entry.key === 'cpu' && cpu?.per_core_frequency_mhz.length ? formatFrequency(cpu.per_core_frequency_mhz[0]) : entry.sub}>
      <h2><Icon size={19} strokeWidth={1.8}/>{entry.label}<ArrowUpRight size={16}/></h2>
      <div class="value">
        {#if entry.key === 'rx' && net}<Down size={19}/>{/if}
        {entry.value ?? '—'}{#if entry.value != null}<small>{entry.unit}</small>{/if}
        {#if entry.temp && entry.temp > 0}<span><Thermometer size={14}/>{formatTemp(entry.temp)}</span>{/if}
      </div>
      <div class="sub" title={entry.sub}>
        {#if entry.key === 'rx' && net}<Up size={13}/>{/if}{entry.sub}
      </div>
      {#if plot}
        <svg class="plot" viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden="true">
          <defs>
            <linearGradient id={'fill-'+i} x1="0" y1="0" x2="0" y2="1">
              <stop stop-color="currentColor" stop-opacity=".38" />
              <stop offset="1" stop-color="currentColor" stop-opacity=".015"/>
            </linearGradient>
          </defs>
          <path fill={'url(#fill-'+i+')'} d={plot.fill}/>
          <path vector-effect="non-scaling-stroke" fill="none" stroke="currentColor" stroke-linejoin="round" stroke-width="1.65" d={plot.line} />
        </svg>
      {:else}
        <div class="pending">{entry.value == null ? 'Unavailable' : 'Collecting history…'}</div>
      {/if}
    </a>
  {/each}
</div>

<style>
  .cards { display:grid; grid-template-columns:repeat(4,minmax(0,1fr)); gap:var(--gap); }
  .card {
    padding:clamp(14px,min(1.3vw,1.9vh),24px) clamp(14px,1.46vw,26px) 0; color:var(--text-primary);
    height:clamp(163px,min(12.65vw,19vh),210px); transition:border-color .2s;
    background:linear-gradient(120deg,color-mix(in srgb,var(--tone) 4%,#0e1321),#0c111e 65%);
  }
  .card:hover { border-color:color-mix(in srgb,var(--tone) 60%,var(--glass-border)); }
  h2 { display:flex; gap:10px; align-items:center; font:600 15px var(--font-display); }
  h2 :global(svg:first-child), .value :global(>svg), .card:hover h2 :global(svg) { color:var(--tone); }
  h2 :global(svg:last-child) { color:var(--text-tertiary); margin-left:auto; }
  .value {
    display:flex; align-items:baseline; gap:4px; font:600 clamp(32px,min(2.65vw,4.3vh),46px)/1.15 var(--font-number);
    letter-spacing:-.04em; margin:clamp(6px,.72vw,13px) 0 4px;
  }
  .value :global(>svg) { align-self:center; margin-right:1px; }
  small { font:500 16px var(--font-display); color:var(--text-secondary); letter-spacing:0; }
  .value span { display:flex; align-items:center; align-self:center; gap:4px; margin-left:auto; color:var(--text-secondary); font:12px var(--font-mono); letter-spacing:0; }
  .sub,.pending { color:var(--text-secondary); font-size:12px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
  .sub :global(svg) { vertical-align:-2px; margin-right:5px; color:var(--green); }
  .sub,.value { font-variant-numeric:tabular-nums; }
  .plot { position:absolute; color:var(--tone); width:100%; height:29%; bottom:0; left:0; filter:drop-shadow(0 0 5px color-mix(in srgb,var(--tone) 24%,transparent)); }
  .pending { font:11px var(--font-mono); margin-top:16px; color:var(--text-tertiary); }
  @media(max-width:1140px) {
    .value {font-size:29px;} .value span{font-size:11px;gap:1px;} .sub {font-size:11px;}
    .card {padding:14px; height:154px;}
  }
  @media(max-width:960px) and (min-width:821px), (max-width:730px) {
    .cards {grid-template-columns:repeat(2,minmax(0,1fr));}
  }
  @media(max-width:500px){
    .card { padding:12px; height:143px; }
    h2 {font-size:13px; gap:6px;}
    .value {font-size:25px;} .value span {font-size:10px;}
    .value span :global(svg) {display:none;}
    small {font-size:13px;}
  }
</style>

