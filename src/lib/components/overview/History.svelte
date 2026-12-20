<script lang="ts">
  import { telemetryHistory, cpuHistory, isPaused } from '$stores/telemetry';
  import { trace, colors } from './plot';
  import type { SystemEvent } from '$types/ghost';
  import Activity from '@lucide/svelte/icons/activity';
  import MapPin from '@lucide/svelte/icons/map-pin';
  import { isTauri } from '$api/tauri';

  let { events }: {events:SystemEvent[]} = $props();
  const series = [
    {key:'cpu', label:'CPU', color:colors.cpu}, {key:'gpu',label:'GPU',color:colors.gpu},
    {key:'memory', label:'Memory',color:colors.memory}, {key:'temp',label:'CPU °C',color:'var(--amber)'}
  ] as const;
  let enabled = $state([true,true,true,false]);
  let duration = $state(60);
  let showEvents = $state(false);
  let position = $state<number | null>(null);
  let width = $state(0);
  const now = $derived($telemetryHistory.at(-1)?.timestamp ?? Date.now());
  const start = $derived(now-duration*1000);
  const samples = $derived($telemetryHistory.map((s,i) => ({...s,temp:$cpuHistory[i]?.temp ?? null})).filter(p => p.timestamp >= start));
  const paths = $derived(series.map(s => trace(samples, s.key, start, now)));
  const flags = $derived(events.filter(e => Date.parse(e.timestamp)>=start && Date.parse(e.timestamp)<=now));
  const ticks = $derived(width < 430 ? 3 : 6);
  const hover = $derived.by(() => {
    if (position === null || !samples.length) return;
    const target = start + position * duration * 1000;
    return samples.reduce((a,b) => Math.abs(a.timestamp-target) < Math.abs(b.timestamp-target) ? a : b);
  });
  const cpu = $derived(samples.map(s => s.cpu));
  const avg = $derived(cpu.reduce((a,b) => a+b,0) / cpu.length);
  const clock = new Intl.DateTimeFormat('en-GB',{timeStyle:'medium',hourCycle:'h23'});
  function x(timestamp: number) { return (timestamp-start)/(duration*10) + '%'; }
</script>

<section class="glass-panel history">
  <div class="heading">
    <h2><Activity size={19}/>System activity</h2>
    <div class="ranges">
      {#each [30,60,300] as seconds}
        <button aria-pressed={duration === seconds} onclick={() => duration = seconds}>
          {seconds < 60 ? seconds+'s' : seconds/60+'m'}
        </button>
      {/each}
    </div>
  </div>
  <div class="legend">
    {#each series as s,i}
      {#if samples.some(p => p[s.key] != null)}
        <button style:--tone={s.color} aria-pressed={enabled[i]} onclick={() => enabled[i] = !enabled[i]}><i></i>{s.label}</button>
      {/if}
    {/each}
    {#if isTauri()}
      <button aria-pressed={showEvents} onclick={() => showEvents = !showEvents} title="Show events on timeline"><MapPin size={12}/>Events</button>
    {/if}
  </div>
  <div class="plot" bind:clientWidth={width} role="img" aria-label="System activity over the last {duration} seconds"
    onpointermove={(e) => position = Math.max(0,Math.min(1,(e.clientX - e.currentTarget.getBoundingClientRect().left)/width))}
    onpointerleave={() => position = null}>
    {#each [0,25,50,75,100] as tick}
      <div class="y" style:bottom={tick+'%'}><span>{tick}{enabled[3] ? '' : '%'}</span></div>
    {/each}
    {#each Array(ticks+1) as _,i}
      <div class="x" style:left={i/ticks*100+'%'}>
        <span>{i===ticks ? ($isPaused ? 'Paused' : 'Now') : '-' + duration*(ticks-i)/ticks + 's'}</span>
      </div>
    {/each}
    <svg viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden="true">
      {#each series as s,i}
        {#if enabled[i]}
          <g style:color={s.color}>
            <defs>
              <linearGradient id={'area'+i} x1="0" x2="0" y1="0" y2="1">
                <stop stop-color="currentColor" stop-opacity=".23"/>
                <stop offset="1" stop-color="currentColor" stop-opacity=".005"/>
              </linearGradient>
            </defs>
            <path fill={'url(#area'+i+')'} d={paths[i].fill}/>
            <path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round" vector-effect="non-scaling-stroke" d={paths[i].line}/>
          </g>
        {/if}
      {/each}
    </svg>
    {#if showEvents}
      {#each flags as event}
        <div class="flag" style:left={x(Date.parse(event.timestamp))} title={event.source + ' · ' + event.message}></div>
      {/each}
    {/if}
    {#if hover}
      <div class="cursor" style:left={x(hover.timestamp)}>
        <div class="tip" class:flip={hover.timestamp > (start+now)/2}>
          <b>{clock.format(hover.timestamp)}</b>
          {#each series as s,i}
            {#if enabled[i] && hover[s.key] != null}
              <span style:color={s.color}>{s.label} {hover[s.key]?.toFixed(1)}{s.key === 'temp' ? '' : '%'}</span>
            {/if}
          {/each}
        </div>
      </div>
    {:else if !paths.some((p,i) => p.line && enabled[i]) || samples.length < 2}
      <div class="empty">{samples.length < 2 ? 'Collecting history…' : 'Select a metric above'}</div>
    {/if}
  </div>
  <div class="summary">
    {#if showEvents}
      {flags.length} events in the selected range
    {:else if samples.length}
      <span>CPU avg <b>{avg.toFixed(1)}%</b></span><span>Peak <b>{Math.max(...cpu).toFixed(1)}%</b></span>
    {/if}
  </div>
</section>

<style>
  .history { display:flex; flex-direction:column; }
  .heading,.legend,.legend button, .ranges, .summary {display:flex; align-items:center;}
  .heading { justify-content:space-between; gap:8px; }
  .ranges { border:1px solid var(--border-default); border-radius:5px; background:var(--bg-void); padding:2px; }
  button { border:0; background:none; font-size:12px; color:var(--text-secondary); }
  .ranges button { padding:4px 10px; font:500 11px var(--font-mono); border-radius:3px; }
  .ranges button[aria-pressed=true] { color:var(--cyan); background:#19dffd21; }
  .legend { gap:16px; flex-wrap:wrap; margin:14px 0 20px; }
  .legend button { gap:6px; font-weight:500; }
  button:hover { color:var(--text-primary); }
  .legend button[aria-pressed=false] { opacity:.65; }
  .legend i { width:8px; height:8px; border-radius:2px; background:var(--tone); }
  button[aria-pressed=false] i { background:none; border:1px solid var(--tone); }
  .plot { margin:0 10px 30px 38px; min-height:132px; flex:1; position:relative; font:10px var(--font-mono); color:var(--text-tertiary); cursor:crosshair; }
  svg,.empty { position:absolute; inset:0; height:100%; width:100%; }
  .empty { display:grid; place-items:center; font-size:12px; }
  .y,.x,.cursor,.flag { position:absolute; }
  .y { width:100%; border-top:1px dashed #96aee729; }
  .x { height:100%; border-left:1px solid #96aee716; }
  .y span,.x span { position:absolute; }
  .y span { right:calc(100% + 10px); transform:translateY(-50%); }
  .x span { top:calc(100% + 8px); transform:translateX(-50%); }
  .cursor,.flag { height:100%; border-left:1px dashed var(--text-secondary); }
  .flag { border-color:var(--amber); width:5px; }
  .cursor { pointer-events:none; }
  .tip { position:absolute; left:6px; top:5px; width:124px; padding:10px; display:grid; gap:5px; font-size:11px; color:var(--text-primary); background:#080e19f5; border:1px solid var(--border-bright); border-radius:5px; }
  .tip.flip { left:auto; right:6px; }
  .summary { gap:18px; margin-top:8px; font-size:12px; color:var(--text-tertiary); }
  .summary b { font:500 12px var(--font-mono); color:var(--text-secondary); }
  @media(max-width:500px){
    .ranges button { padding:5px 6px; } .legend {gap:10px;}
  }
</style>

