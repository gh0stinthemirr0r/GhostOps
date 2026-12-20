<script lang="ts">
  import { snapshot, isPaused, snapshotError, processCount } from '$stores/telemetry';
  import { getHealthScore, getHealthHistory, isTauri } from '$api/tauri';
  import { computeHealthScore, formatUptime } from '$lib/utils/format';
  import type { EndpointHealthScore } from '$types/ghost';
  import { modal } from '$lib/utils/modal';
  import Core from './Core.svelte';
  import ShieldCheck from '@lucide/svelte/icons/shield-check';
  import Monitor from '@lucide/svelte/icons/monitor';
  import Clock from '@lucide/svelte/icons/clock-3';
  import Activity from '@lucide/svelte/icons/activity';
  import Layers from '@lucide/svelte/icons/layers';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import X from '@lucide/svelte/icons/x';

  let expanded = $state(false);
  let details = $state(false);
  let health = $state<EndpointHealthScore | null>(null);
  let history = $state<EndpointHealthScore[]>([]);
  const device = $derived($snapshot?.identity);
  const hasData = $derived(!!device);
  const score = $derived(health ? Math.round(health.overall) : $snapshot ? computeHealthScore($snapshot) : null);
  const status = $derived(score === null ? 'Waiting' : score >= 80 ? 'Healthy' : score >= 60 ? 'Good' : score >= 40 ? 'Attention' : 'Critical');
  const accent = $derived(score === null ? 'var(--text-tertiary)' : score >= 80 ? 'var(--green)' : score >= 60 ? 'var(--cyan)' : score >= 40 ? 'var(--amber)' : 'var(--red)');
  const subsystems = $derived(health ? Object.entries(health.subsystems).filter(([,value]) => value) : []);
  const rows = $derived([
    { label:'Uptime', value:device ? formatUptime(device.boot_time) : '—', icon:Clock },
    { label:'Processes', value:$snapshot ? $processCount : '—', icon:Layers, route:'/processes' },
    { label:'Sensors', value:$snapshot?.sensors.length ?? '—', icon:Activity, route:'/sensors' }
  ]);

  $effect(() => {
    if (!isTauri() || !hasData || $isPaused || $snapshotError) return;
    let stopped = false;
    function refresh() {
      getHealthScore().then(data => { if (!stopped) health = data; }).catch(() => { if (!stopped) health = null; });
    }
    refresh();
    const timer = setInterval(refresh, 15000);
    return () => { stopped = true; clearInterval(timer); };
  });

  $effect(() => {
    if (details && isTauri()) getHealthHistory(null,48).then(data => history = data).catch(() => history = []);
  });
</script>

<section class="overview" style:--status={accent} aria-label="System overview">
  <div class="grid"></div>
  <div class="spectrum" aria-hidden="true">
    <svg viewBox="0 0 1000 220" preserveAspectRatio="none">
      <defs>
        <linearGradient id="wave"><stop stop-color="#10e8ff" stop-opacity="0"/><stop offset=".26" stop-color="#10e8ff"/><stop offset=".72" stop-color="#c25aff"/><stop offset="1" stop-color="#ff3dce" stop-opacity="0"/></linearGradient>
      </defs>
      {#each Array(18) as _,i}
        <path d={'M30 111 Q145 ' + (120-i*2) + ' 215 110 T325 ' + (64+i*5) + ' S445 192 517 105 T710 ' + (83+i*4) + ' S845 96 990 113'} fill="none" stroke="url(#wave)" stroke-width=".7" opacity=".3"/>
      {/each}
    </svg>
  </div>
  <div class="visual">
    {#if !expanded}<Core onexpand={() => expanded = true}/>{/if}
  </div>
  <div class="reticle" aria-hidden="true"><i></i><i></i><i></i><i></i></div>
  <div class="health">
    <h2><ShieldCheck size={19} />System health</h2>
    <div class="score">{score ?? '—'}<small>/ 100</small></div>
    <div class="meter"><i style:width={(score ?? 0) + '%'}></i></div>
    <div class="diagnosis"><i></i>{status}</div>
    <button class="details" onclick={() => details = true} disabled={!hasData}>Health details <ArrowRight size={14}/></button>
  </div>
  <div class="identity">
    <a class="device" href="/hardware">
      <div class="computer"><Monitor size={20}/></div>
      <div class="name">
        <b title={device?.hostname}>{device?.hostname || 'Local endpoint'}</b>
        <span title={device?.os_version}>{device?.os_name || 'Waiting for data'}</span>
      </div>
      <ArrowUpRight size={16}/>
    </a>
    {#each rows as row}
      {@const Icon = row.icon}
      <svelte:element this={row.route ? 'a' : 'div'} href={row.route} title={row.route === '/processes' ? 'Tracked processes' : undefined} class="stat">
        <Icon size={15}/>{row.label}<strong>{row.value}</strong>
      </svelte:element>
    {/each}
  </div>
</section>

{#if expanded}
  <dialog class="full" aria-label="GhostOps sculpture" use:modal={() => expanded = false}>
    <Core expanded onexpand={() => expanded = false}/>
  </dialog>
{/if}
{#if details}
  <dialog class="modal modal-sm" aria-label="Health details" use:modal={() => details = false}>
    <div class="modal-header">
      <h3>Health details</h3>
      <button class="icon-button" aria-label="Close" onclick={() => details = false}><X size={18}/></button>
    </div>
    <div class="modal-body">
      <h3 style:color={accent}>{status} · {score} / 100 {health ? '· Grade ' + health.grade : ''}</h3>
      {#if health}
        {#each subsystems as [name, data]}
          <div class="stat">{name}<strong>{data.score.toFixed(1)}</strong></div>
        {/each}
        {#each health.factors as factor}
          <p>{factor.subsystem} · {factor.issue} ({factor.impact.toFixed(1)})</p>
        {/each}
        {#if history.length > 1}
          <p>Health history · last {history.length} readings</p>
          <svg class="trend" viewBox="0 0 320 55" aria-label="Health history" role="img">
            <polyline fill="none" stroke={accent} stroke-width="2" points={history.map((h,i) => i * 320/(history.length-1) + ',' + (53-h.overall/2)).join(' ')} />
          </svg>
        {/if}
      {:else}
        <p>Estimated from available CPU and GPU readings, memory use, disk health, free space and battery level. Missing readings are excluded.</p>
        <a class="details" href="/sensors">Inspect sensors <ArrowRight size={14}/></a>
      {/if}
    </div>
  </dialog>
{/if}

<style>
  .overview {
    --inset:clamp(22px,2.35vw,44px);
    position:relative; isolation:isolate; overflow:hidden; border:1px solid transparent;
    border-radius:10px; display:flex; align-items:center; justify-content:space-between;
    min-height:clamp(240px,min(20vw,31vh),345px); padding:20px var(--inset);
    background:
      radial-gradient(ellipse 43% 105% at 35% 60%, #0088c320, transparent 80%) padding-box,
      radial-gradient(ellipse 38% 120% at 65% 45%, #6224a928, transparent 77%) padding-box,
      linear-gradient(110deg,#0b1524,#090b18 54%,#100f22) padding-box,
      linear-gradient(120deg,#246070,#1a374f 39%,#462552 76%,#302e49) border-box;
  }
  .overview::before,.overview::after { position:absolute; pointer-events:none; content:''; }
  .overview::before { width:115px; height:2px; top:0; left:var(--inset); background:linear-gradient(90deg,var(--cyan),transparent); }
  .overview::after { width:34px; height:6px; right:14px; bottom:12px; transform:skew(-36deg); background:repeating-linear-gradient(to right,#bc81fe77 0 5px,transparent 5px 9px); }
  .grid, .spectrum,.visual { position:absolute; inset:0; pointer-events:none; }
  .grid {
    background-image:linear-gradient(#7288c418 1px, transparent 1px),linear-gradient(90deg,#7288c418 1px, transparent 1px);
    background-size:34px 34px; background-position:center; mask-image:linear-gradient(90deg,transparent,#000 25%,#000 75%,transparent);
  }
  .spectrum { inset:0 15%; mask-image:linear-gradient(90deg, transparent, #000 25%, #000 75%, transparent); }
  .spectrum svg { width:100%; height:100%; }
  .reticle { position:absolute; inset:10% 28%; pointer-events:none; }
  .reticle i { position:absolute; width:11px; height:11px; background:linear-gradient(currentColor,currentColor) center / 100% 1px no-repeat,linear-gradient(currentColor,currentColor) center / 1px 100% no-repeat; color:#3cf4ff80; }
  .reticle i:nth-child(even) { color:#d389ff9c; right:0; }
  .reticle i:nth-child(n+3) { bottom:0; }
  .reticle i:last-child { display:none; }
  .identity .stat { text-transform:none; }
  h2, .diagnosis,.details,.device,.stat { display:flex; align-items:center; gap:10px; }
  .health, .identity { position:relative; }
  h2 { font:600 13px var(--font-display); letter-spacing:.13em; text-transform:uppercase; color:var(--cyan); }
  .score { font:600 clamp(64px,5.2vw,98px)/1.12 var(--font-number); letter-spacing:-.06em; margin:7px 0 11px; }
  .score small { color:var(--text-tertiary); font:500 clamp(17px,1.4vw,24px) var(--font-display); margin-left:10px; letter-spacing:0; }
  .meter { width:clamp(160px,14vw,254px); height:7px; background:#35405a; mask:repeating-linear-gradient(90deg,#000 0 calc(4% - 2px),transparent calc(4% - 2px) 4%); }
  .meter i { display:block; height:100%; background:linear-gradient(90deg,var(--cyan),var(--status)); transition:width .3s; }
  .diagnosis { color:var(--status); font-size:15px; font-weight:600; margin-top:13px; }
  .diagnosis i { background:currentColor; height:7px; width:7px; border-radius:50%; box-shadow:0 0 10px currentColor; }
  .details { background:none; color:var(--text-secondary); font-size:13px; font-weight:500; padding:4px 0; margin-top:clamp(10px,1.2vw,22px); border:none; }
  .details:hover, .device:hover, .stat[href]:hover { color:var(--cyan); }
  .identity { width:clamp(210px,18.2vw,320px); }
  .device { padding-bottom:16px; border-bottom:1px solid #71759740; margin-bottom:8px; gap:12px; color:var(--text-primary); }
  .device :global(> svg) { opacity:.65; }
  .name { flex:1; min-width:0; }
  .name b,.name span { display:block; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
  .name b { font:650 16px/1.5 var(--font-display); letter-spacing:.015em; }
  .name span { font-size:12px; color:var(--text-secondary); }
  .computer { display:grid; place-items:center; width:39px; height:39px; background:#ad7afa12; color:var(--violet); border:1px solid #bb83fa3d; border-radius:7px; }
  .stat { line-height:clamp(33px,2.65vw,43px); color:var(--text-secondary); font-size:13px; text-transform:capitalize; }
  .stat strong { margin-left:auto; color:var(--text-primary); font:500 13px var(--font-mono); }
  .stat :global(svg) { color:var(--text-tertiary); }
  .full { position:fixed; margin:0; inset:0; width:100vw; height:100dvh; max-width:none; max-height:none; background:#070913; border:0; overflow:hidden; }
  p { margin:12px 0; color:var(--text-secondary); }
  .trend { width:100%; background:var(--bg-void); }
  @media(max-width:1199px){
    .identity { width:190px; } .overview { --inset:20px; min-height:232px; }
    .reticle { inset:9% 26%; }
  }
  @media(max-width:960px){ .identity { width:174px; } .score{font-size:56px;} .meter{width:145px;} }
  @media(max-width:700px){
    .overview { display:grid; grid-template-columns:1fr 1fr; padding:0 16px 17px; column-gap:18px; }
    .visual { position:relative; width:100%; height:clamp(175px,47vw,245px); grid-column:1/-1; }
    .spectrum { bottom:46%; inset-inline:0; }
    .reticle { inset:6% 8% 52%; }
    .identity { width:100%; min-width:0; }
    .device { padding-bottom:8px; gap:6px; margin-bottom:4px; }
    .name b { font-size:14px; } .name span,.stat { font-size:11px; }
    .stat { line-height:28px; gap:6px; }
    .stat strong { font-size:11px; }
    .computer { display:none; }
    .score { font-size:46px; }.score small {font-size:14px; margin-left:5px;}
    .meter { width:94%; height:5px; }
    h2 { font-size:10px; letter-spacing:.06em; gap:6px; }
    .diagnosis {font-size:13px; margin-top:7px;}
    .details { font-size:12px; margin-top:3px; }
    .overview::after { display:none; }
  }
</style>


