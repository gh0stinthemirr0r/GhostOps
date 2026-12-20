<script lang="ts">
  import { getSecurityPosture, getApiStatus, getTlsStatus, isTauri } from '$api/tauri';
  import { demoMode, snapshot } from '$stores/telemetry';
  import type { ApiStatus, TlsStatus, SecurityPosture } from '$types/ghost';
  import { formatScanDate } from '$lib/utils/format';
  import { modal } from '$lib/utils/modal';
  import ShieldArtwork from '$components/overview/Shield.svelte';
  import SecurityInventory from '$components/overview/SecurityInventory.svelte';
  import Shield from '@lucide/svelte/icons/shield';
  import ShieldCheck from '@lucide/svelte/icons/shield-check';
  import Firewall from '@lucide/svelte/icons/brick-wall';
  import Scan from '@lucide/svelte/icons/scan-eye';
  import Lock from '@lucide/svelte/icons/lock-keyhole';
  import Server from '@lucide/svelte/icons/server-cog';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import Lightbulb from '@lucide/svelte/icons/lightbulb';
  import Arrow from '@lucide/svelte/icons/chevron-right';
  import Down from '@lucide/svelte/icons/chevron-down';
  import Clock from '@lucide/svelte/icons/clock-3';
  import X from '@lucide/svelte/icons/x';
  import Monitor from '@lucide/svelte/icons/monitor';

  const desktop = isTauri();
  let posture = $state<SecurityPosture | null>(null);
  let api = $state<ApiStatus | null>(null);
  let tls = $state<TlsStatus | null>(null);
  let busy = $state(false);
  let error = $state('');
  let selected = $state<number | null>(null);
  const available = $derived(desktop || (!!$snapshot && !$demoMode));
  let request = 0;

  async function refresh(force = false) {
    const id = ++request;
    busy = true;
    error = '';
    try {
      const [report, status, transport] = await Promise.all([
        getSecurityPosture(force),
        desktop ? getApiStatus().catch(() => null) : null,
        desktop ? getTlsStatus().catch(() => null) : null
      ]);
      if (id !== request) return;
      posture = report;
      api = status;
      tls = transport;
    } catch (err) {
      if (id === request) error = err instanceof Error ? err.message : String(err);
    } finally {
      if (id === request) busy = false;
    }
  }

  $effect(() => {
    if (available) void refresh();
    return () => { request++; };
  });

  const score = $derived(posture?.score);
  const grade = $derived(score == null ? '' : score >= 85 ? 'Hardened' : score >= 70 ? 'Nominal' : score >= 50 ? 'Attention' : 'Exposed');
  const scoreColor = $derived(score == null ? 'var(--text-tertiary)' :
    score >= 85 ? 'var(--green)' : score >= 70 ? 'var(--cyan)' : score >= 50 ? 'var(--amber)' : 'var(--red)');
  const firewall = $derived(posture?.firewall);
  const antivirus = $derived(posture?.antivirus);
  const volumes = $derived(posture?.encryption ?? []);
  const encrypted = $derived(volumes.filter(v => v.status.toLowerCase() === 'encrypted').length);
  const profiles = $derived([firewall?.domain_enabled, firewall?.private_enabled, firewall?.public_enabled]);
  const local = $derived(api ? ['127.0.0.1','localhost','::1'].includes(api.address) : false);
  const recommendations = $derived([...(posture?.recommendations ?? [])].sort((a,b) => rank(a.severity) - rank(b.severity)));
  function rank(severity: string) {
    const i = ['critical','high','medium','low'].indexOf(severity.toLowerCase());
    return i === -1 ? 4 : i;
  }
  function label(value: boolean | undefined | null) {
    return value == null ? 'Unknown' : value ? 'Enabled' : 'Disabled';
  }
  function signal(value: boolean | undefined | null) {
    return value == null ? 'var(--text-tertiary)' : value ? 'var(--green)' : 'var(--amber)';
  }
  const checks = $derived([
    {
      name:'Firewall', icon:Firewall, tint:'var(--cyan)',
      summary:firewall?.provider,
      status:firewall?.status_label,
      enabled:profiles.includes(false) ? false : profiles.every(val => val === true) ? true : null,
      details:[
        ['Provider',firewall?.provider], ['Domain profile',label(firewall?.domain_enabled)],
        ['Private profile',label(firewall?.private_enabled)], ['Public profile',label(firewall?.public_enabled)],
        ['Enabled inbound rules',firewall?.inbound_rules], ['Enabled outbound rules',firewall?.outbound_rules]
      ]
    },
    {
      name:'Antivirus', icon:Scan, tint:'var(--violet)',
      summary:antivirus?.primary_product, status:antivirus?.status_label, enabled:antivirus?.real_time_protection,
      details:[
        ['Product',antivirus?.primary_product],
        ...(antivirus && antivirus.products.length > 1 ? [['Registered engines',antivirus.products.join(', ')]] : []),
        ['Real-time protection',label(antivirus?.real_time_protection)], ['Definitions',antivirus?.definition_version],
        ['Signature update',formatScanDate(antivirus?.last_updated)], ['Last scan',formatScanDate(antivirus?.last_scan)]
      ]
    },
    {
      name:'Disk encryption', icon:Lock, tint:'var(--magenta)',
      summary:volumes.length ? encrypted + ' of ' + volumes.length + ' volumes encrypted' : 'Volume protection',
      status:!volumes.length ? 'Unknown' : encrypted === volumes.length ? 'Encrypted' : encrypted ? 'Partial' : volumes[0].status,
      enabled:!volumes.length ? null : encrypted === volumes.length ? true : volumes.some(d => d.status.toLowerCase() === 'unencrypted') ? false : null,
      details:[]
    },
    {
      name:'API & TLS', icon:Server, tint:'var(--blue)',
      summary:api?.enabled ? (local ? 'Local only' : api.address) : 'GhostOps API',
      status:!api ? 'Unavailable' : !api.enabled ? 'Off' : !tls ? 'Unknown' : tls.enabled ? 'Encrypted' : 'HTTP only',
      enabled:api?.enabled ? tls?.enabled : null,
      details:[
        ['REST API',api ? api.enabled ? api.address + ':' + api.port : 'Disabled' : 'Unavailable'],
        ['Bearer authentication',label(api?.authenticated)], ['TLS', label(tls?.enabled)], ['Mutual TLS',label(tls?.mtls_enabled)]
      ]
    }
  ]);
  const detail = $derived(selected === null ? null : checks[selected]);
</script>

<div class="security">
  <section class="banner" style:--score-color={scoreColor} aria-label="Security overview">
    <div class="art"><ShieldArtwork {busy}/></div>
    <div class="rating">
      <h2><Shield size={18}/>Security score</h2>
      <div class="number">{score ?? '—'}<span>/ 100</span></div>
      <div class="meter"><i style:width={Math.min(100,Math.max(0,score ?? 0)) + '%'}></i></div>
      <div class="grade">
        {#if posture}
          <b>Grade {posture.grade}</b>{grade}
        {:else}
          {busy ? 'Checking protection…' : 'No report'}
        {/if}
      </div>
    </div>
    <div class="context">
      {#if posture}
        <div class="meta"><Monitor size={15}/>{posture.platform} <span>·</span> {posture.elevated ? 'Elevated' : 'Standard user'}</div>
        <div class="meta" title="Last scan"><Clock size={15}/>{formatScanDate(posture.timestamp)}</div>
      {:else if !available}
        <div class="meta"><Monitor size={16}/>Desktop report</div>
        <p>Security data is only shown for a connected device.</p>
      {:else}
        <div class="meta"><Clock size={15}/>{busy ? 'Loading report…' : 'No scan available'}</div>
      {/if}
      {#if available}
        <button class="refresh" class:busy disabled={busy} onclick={() => refresh(true)}>
          <Refresh size={15}/>{busy ? 'Checking…' : !desktop ? 'Refresh report' : error ? 'Retry scan' : 'Rescan'}
        </button>
      {/if}
    </div>
  </section>

  {#if error}
    <div class="error" role="alert">{posture ? 'Refresh failed. Showing the last report.' : 'Report unavailable.'} {error}</div>
  {/if}
  <div class="split">
    <section class="glass-panel">
      <header><ShieldCheck size={18}/><h2>Protection status</h2></header>
      <div class="rows">
        {#each checks as check,i}
          {@const Icon = check.icon}
          <button class="check" onclick={() => selected = i} disabled={!posture} aria-haspopup="dialog">
            <span class="symbol" style:--tint={check.tint}><Icon size={19} strokeWidth={1.7}/></span>
            <span class="description">
              <strong>{check.name}</strong>
              <span title={check.summary}>{check.summary || (busy ? 'Checking…' : 'No data')}</span>
            </span>
            <span class="state" style:color={signal(check.enabled)}>{posture ? check.status || 'Unknown' : '—'}</span>
            <Arrow size={16}/>
          </button>
        {/each}
      </div>
    </section>
    <section class="glass-panel advice">
      <header>
        <Lightbulb size={18}/><h2>Recommendations</h2>
        {#if posture}<span>{recommendations.length}</span>{/if}
      </header>
      {#if recommendations.length}
        <div class="scroll">
          {#key posture?.timestamp}
            {#each recommendations as rec,i}
              <details open={i === 0} style:--tint={rank(rec.severity) < 2 ? 'var(--red)' : rank(rec.severity) === 2 ? 'var(--amber)' : 'var(--cyan)'}>
                <summary>
                  <span class="severity">{rec.severity}</span>
                  <strong>{rec.title}</strong>
                  <Down size={16}/>
                </summary>
                <p>{rec.recommendation}</p>
                <div class="impact"><span>{rec.category}</span>{rec.impact}</div>
              </details>
            {/each}
          {/key}
        </div>
      {:else}
        <div class="empty">
          {#if posture}
            <ShieldCheck size={35} color="var(--green)"/>
            <strong>No recommendations</strong>
            <p>The last scan returned no suggested changes.</p>
          {:else}
            <Shield size={34}/>
            <p>{busy ? 'Waiting for results…' : 'Recommendations appear here when a report is available.'}</p>
          {/if}
        </div>
      {/if}
    </section>
  </div>
  {#if posture}<SecurityInventory {posture}/>{/if}
</div>

{#if detail}
  {@const Icon = detail.icon}
  <dialog class="modal" aria-label={detail.name} use:modal={() => selected = null}>
    <header>
      <Icon size={19} color={detail.tint}/>
      <h2>{detail.name}</h2>
      <button class="icon-button" aria-label="Close details" onclick={() => selected = null}><X size={18}/></button>
    </header>
    <div class="readings">
      {#if selected === 2}
        {#each volumes as volume}
          <dl>
            <div><dt>{volume.drive}</dt><dd>{volume.status}</dd></div>
            <div><dt>Method</dt><dd>{volume.method}</dd></div>
            <div><dt>Protection</dt><dd>{volume.protection} {volume.percentage != null ? '(' + Math.round(volume.percentage) + '%)' : ''}</dd></div>
          </dl>
        {:else}
          <p>Volume encryption information is unavailable for this session.</p>
        {/each}
      {:else}
        <dl>
          {#each detail.details as [name,value]}
            <div><dt>{name}</dt><dd>{value ?? '—'}</dd></div>
          {/each}
        </dl>
      {/if}
    </div>
  </dialog>
{/if}

<style>
  .security { display:grid; grid-template-columns:minmax(0,1fr); gap:18px; --pad:21px; }
  .banner {
    min-height:clamp(208px,16.5vw,270px); display:flex; align-items:center; justify-content:space-between;
    padding:22px clamp(25px,2.4vw,46px); border:1px solid transparent; position:relative; overflow:hidden; border-radius:10px;
    background:radial-gradient(ellipse 39% 100% at 42% 52%,#00caff17,transparent) padding-box,
      radial-gradient(ellipse 35% 89% at 62% 55%,#7732ed25,transparent) padding-box,
      linear-gradient(110deg,#0a1524,#0b0e1f 60%,#111025) padding-box,
      linear-gradient(125deg,#205261,#193653 45%,#452a66) border-box;
  }
  .banner::before {
    content:''; position:absolute; inset:0; background-image:linear-gradient(#7ea5e80e 1px,transparent 1px),linear-gradient(90deg,#779df119 1px,transparent 1px);
    background-size:30px 30px; background-position:center; mask-image:linear-gradient(90deg,transparent,#000 30%,#000 70%,transparent);
  }
  .art { position:absolute; width:52%; inset:0 24%; pointer-events:none; }
  .rating,.context { position:relative; }
  h2 { font:600 16px var(--font-display); letter-spacing:-.02em; }
  .rating h2 { display:flex; align-items:center; gap:9px; font:600 13px var(--font-display); text-transform:uppercase; letter-spacing:.13em; color:var(--cyan); }
  .number { font:600 clamp(58px,4.6vw,84px)/1.2 var(--font-number); letter-spacing:-.055em; margin:6px 0; }
  .number span { color:var(--text-tertiary); font:500 19px var(--font-display); letter-spacing:0; margin-left:10px; }
  .meter { width:clamp(160px,14vw,240px); height:6px; background:#35405a; mask:repeating-linear-gradient(90deg,#000 0 calc(4% - 2px),transparent calc(4% - 2px) 4%); }
  .meter i { display:block; height:100%; background:linear-gradient(90deg,var(--cyan),var(--score-color)); }
  .grade, .meta, .refresh, header, .state, summary, .impact { display:flex; align-items:center; gap:10px; }
  .grade { color:var(--score-color); font-size:14px; font-weight:600; margin-top:14px; }
  .grade b,.severity { padding:3px 7px; font:500 11px var(--font-mono); text-transform:uppercase; letter-spacing:.06em; border-radius:4px; background:color-mix(in srgb,currentColor 11%,transparent); }
  .context { display:grid; gap:13px; width:clamp(193px,16vw,265px); }
  .meta { color:var(--text-secondary); font-size:13px; }
  .meta:first-child { text-transform:capitalize; color:var(--text-primary); font-weight:550; }
  .meta :global(svg) { color:var(--text-tertiary); }
  .refresh {
    justify-content:center; margin-top:6px; border:none; background:var(--cyan); color:#031522; padding:11px;
    font:700 14px var(--font-display); border-radius:5px; transition:background .18s,box-shadow .18s;
  }
  .refresh:hover { background:#94f9ff; box-shadow:0 0 15px #2febff35; }
  .busy :global(svg) { animation:rotate 1.4s linear infinite; }
  @keyframes rotate { to{transform:rotate(360deg);} }
  .split { display:grid; grid-template-columns:minmax(0,1fr) minmax(0,1.16fr); gap:18px; }
  header { min-height:55px; border-bottom:1px solid var(--border-subtle); padding:0 var(--pad); }
  header :global(>svg){color:var(--cyan);}
  header span { color:var(--text-secondary); font:11px var(--font-mono); background:var(--bg-elevated); padding:2px 6px; border-radius:4px; }
  .rows { padding:0 var(--pad); }
  .check {
    background:transparent; display:flex; align-items:center; gap:13px; width:100%; min-height:68px;
    border:0; text-align:left; padding:10px 0;
  }
  .check+.check,details+details { border-top:1px solid var(--border-subtle); }
  .symbol { display:grid; place-items:center; color:var(--tint); background:color-mix(in srgb,var(--tint) 9%,transparent); border:1px solid color-mix(in srgb,var(--tint) 13%,transparent); width:36px; height:36px; border-radius:7px; flex-shrink:0; }
  .description { min-width:0; flex:1; }
  strong { font-size:14px; font-weight:600; line-height:1.35; }
  .description span { display:block; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; margin-top:3px; font-size:12px; color:var(--text-tertiary); }
  .check :global(>svg),summary :global(svg) { color:var(--text-tertiary); }
  .check:hover:not(:disabled) strong,summary:hover strong { color:var(--cyan); }
  .state { font-size:12px; font-weight:550; gap:7px; max-width:36%; }
  .state::before { content:''; flex-shrink:0; width:6px; height:6px; background:currentColor; border-radius:50%; }
  .advice { display:flex; flex-direction:column; }
  .scroll { max-height:272px; overflow:auto; padding:0 var(--pad); }
  summary { cursor:pointer; list-style:none; min-height:56px; padding:12px 0; }
  .severity { color:var(--tint); font-size:10px; }
  summary :global(svg),header button { margin-left:auto; }
  details[open] summary :global(svg) { transform:rotate(180deg); }
  p { font-size:13px; line-height:1.55; color:var(--text-secondary); }
  .impact { font-size:12px; color:var(--text-tertiary); margin:12px 0 17px; align-items:baseline; }
  .impact span { font-weight:600; color:var(--text-secondary); border-right:1px solid var(--border-bright); padding-right:10px; }
  .empty { flex:1; display:flex; flex-direction:column; justify-content:center; align-items:center; gap:10px; text-align:center; padding:32px; color:var(--text-secondary); }
  .empty strong { color:var(--text-primary); }
  .error { color:var(--amber); background:#ffa52b12; border:1px solid #ffa52b30; padding:12px; border-radius:6px; overflow-wrap:anywhere; }
  dialog { --pad:20px; width:480px; }
  .readings { padding:10px 20px 16px; }
  dl+dl { border-top:1px solid var(--border-default); margin-top:10px; padding-top:10px; }
  dl div { display:flex; gap:14px; padding:10px 0; justify-content:space-between; font-size:13px; }
  dt { color:var(--text-secondary); }
  dd { text-align:right; font-weight:600; max-width:64%; overflow-wrap:anywhere; }
  @media(max-width:1070px) {
    .security { --pad:16px; gap:14px; } .split { gap:14px; }
    .check { gap:9px; } .state { font-size:11px; }
  }
  @media(max-width:965px){ .split { grid-template-columns:minmax(0,1fr); } }
  @media(max-width:700px) {
    .art { position:relative; width:100%; height:170px; inset:auto; grid-column:1/-1; }
    .banner { display:grid; grid-template-columns:minmax(0,1fr) minmax(0,1fr); padding:0 16px 19px; gap:12px; }
    .rating h2 { font-size:10px; letter-spacing:.07em; gap:5px; }
    .number { font-size:44px; } .number span { font-size:14px;margin-left:5px; }
    .meter { width:90%; }
    .grade { font-size:12px;gap:6px;flex-wrap:wrap; } .grade b { font-size:10px; }
    .context { width:100%;gap:8px; }
    .meta { font-size:11px; gap:5px; }
    .refresh { padding:9px; }
    .state { max-width:31%; }
  }
</style>
