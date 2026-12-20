<script lang="ts">
  import Health from '$components/overview/Health.svelte';
  import Metrics from '$components/overview/Metrics.svelte';
  import History from '$components/overview/History.svelte';
  import TopProcesses from '$components/overview/TopProcesses.svelte';
  import ExportButton from '$components/ExportButton.svelte';
  import { snapshot, isPaused } from '$stores/telemetry';
  import { activeAlerts, acknowledgeAlert } from '$stores/alerts';
  import { formatBytes, formatBytesPerSec, relativeTime, sensorStatusColor } from '$lib/utils/format';
  import { getSystemEvents, getEventSummary, isTauri } from '$api/tauri';
  import type { SystemEvent, EventSummary } from '$types/ghost';
  import HardDrive from '@lucide/svelte/icons/hard-drive';
  import Radio from '@lucide/svelte/icons/radio';
  import Network from '@lucide/svelte/icons/network';
  import Arrow from '@lucide/svelte/icons/arrow-up-right';
  import Scroll from '@lucide/svelte/icons/scroll-text';
  import Bell from '@lucide/svelte/icons/bell';
  import Chevron from '@lucide/svelte/icons/chevron-down';

  let events = $state<SystemEvent[]>([]);
  let summary = $state<EventSummary | null>(null);
  let eventsError = $state(false);
  const desktop = isTauri();
  const topAlert = $derived($activeAlerts.filter(a => !a.acknowledged)
    .sort((a,b) => ['Emergency','Critical','Warning','Info'].indexOf(a.severity) - ['Emergency','Critical','Warning','Info'].indexOf(b.severity))[0]);
  const sensors = $derived([...($snapshot?.sensors ?? [])].sort((a,b) => {
    const order = ['Critical','Warning','Normal','Unknown'];
    return order.indexOf(a.status)-order.indexOf(b.status);
  }));
  const networks = $derived([...($snapshot?.networks ?? [])].sort((a,b) => Number(b.is_up)-Number(a.is_up)));
  const disks = $derived([...($snapshot?.disks ?? [])].sort((a,b) => a.available_bytes/Math.max(1,a.total_bytes)-b.available_bytes/Math.max(1,b.total_bytes)));

  $effect(() => {
    if (!desktop || $isPaused) return;
    let cancelled = false;
    async function refresh() {
      try {
        const [log,counts] = await Promise.all([getSystemEvents(null,null,null,10), getEventSummary().catch(() => null)]);
        if (!cancelled) { events = log; summary = counts; eventsError = false; }
      } catch { if (!cancelled) eventsError = true; }
    }
    refresh();
    const interval = setInterval(refresh, 30000);
    return () => { cancelled = true; clearInterval(interval); };
  });
</script>

<div class="dashboard">
  {#if topAlert}
    <div class="notice" role="alert">
      <Bell size={17}/><a href="/alerts">{topAlert.rule_name} · {topAlert.message}</a>
      <button class="btn" onclick={() => acknowledgeAlert(topAlert.id)}>Acknowledge</button>
    </div>
  {/if}
  <Health/>
  <Metrics/>
  <div class="primary">
    <History {events}/>
    <TopProcesses/>
  </div>
  <div class="secondary">
    <section class="glass-panel">
      <a href="/sensors"><h2><Radio size={18}/>Sensor readings</h2><Arrow size={16}/></a>
      <div class="scroll">
        {#each sensors as sensor}
          <div class="reading">
            <i style:background={sensorStatusColor(sensor.status)}></i>
            <span title={sensor.label}>{sensor.label}</span>
            <b>{+sensor.value.toFixed(1)} {sensor.unit}</b>
          </div>
        {:else}
          <p>No sensor readings</p>
        {/each}
      </div>
    </section>
    <section class="glass-panel">
      <a href="/storage"><h2><HardDrive size={18}/>Storage</h2><Arrow size={16}/></a>
      <div class="scroll">
        {#each disks as disk}
          {@const used = disk.total_bytes - disk.available_bytes}
          {@const pct = disk.total_bytes ? used * 100 / disk.total_bytes : 0}
          <div class="device">
            <div class="reading"><span>{disk.mount_point} {disk.name}</span><b>{disk.total_bytes ? pct.toFixed(1) + '%' : '—'}</b></div>
            <div class="track"><div style:width={pct + '%'} style:background={pct>90?'var(--amber)':'var(--violet)'}></div></div>
            <small>{formatBytes(used)} / {formatBytes(disk.total_bytes)} · {disk.disk_type}</small>
          </div>
        {:else}
          <p>No drives found</p>
        {/each}
      </div>
    </section>
    <section class="glass-panel">
      <a href="/network"><h2><Network size={18}/>Network interfaces</h2><Arrow size={16}/></a>
      <div class="scroll">
        {#each networks as net}
          {@const metrics = $snapshot?.network_metrics.find(m => m.interface_name === net.name)}
          <div class="device">
            <div class="reading"><i style:background={net.is_up ? 'var(--green)' : 'var(--text-tertiary)'}></i><span>{net.name}</span>
              <b>{net.is_up ? 'Up' : 'Down'}</b></div>
            {#if metrics && net.is_up}
              <small>↓ {formatBytesPerSec(metrics.bytes_received)} &nbsp; ↑ {formatBytesPerSec(metrics.bytes_sent)}</small>
            {/if}
          </div>
        {:else}
          <p>No network interfaces</p>
        {/each}
      </div>
    </section>
  </div>
  {#if desktop}
    <details class="glass-panel">
      <summary>
        <h2><Scroll size={18}/>System events</h2>
        {#if summary}
          <small>{summary.critical_count} critical · {summary.error_count} errors · {summary.warning_count} warnings</small>
        {/if}
        <Chevron size={16}/>
      </summary>
      {#each events as event}
        <div class="event">
          <b>{event.level}</b>
          <span>{event.source} · {event.message}</span>
          <small>{relativeTime(event.timestamp)}</small>
        </div>
      {:else}
        <p>{eventsError ? 'Could not load system events' : 'No recent system events'}</p>
      {/each}
    </details>
    <div class="quick">
      <a href="/reports">Export report <Arrow size={15}/></a>
      <ExportButton format="csv"/><ExportButton format="xlsx"/><ExportButton format="pdf"/><ExportButton format="html"/>
    </div>
  {/if}
</div>

<style>
  .dashboard { --gap:clamp(12px,1.2vw,22px); --padding:clamp(16px,min(1.4vw,2vh),25px); }
  .dashboard, .primary, .secondary { display:grid; min-width:0; gap:var(--gap); }
  .dashboard { grid-template-columns:minmax(0,1fr); }
  .primary { grid-template-columns:minmax(0,1.63fr) minmax(340px,1fr); }
  .secondary { grid-template-columns:repeat(3,minmax(0,1fr)); }
  .primary :global(section),.secondary section, details { padding:var(--padding); }
  .primary :global(h2),.secondary h2,details h2 { display:flex; align-items:center; gap:10px; font:600 16px var(--font-display); letter-spacing:-.02em; }
  .primary :global(h2 svg), .secondary :global(h2 svg), details :global(h2 svg) { color:var(--cyan); }
  .notice,summary,.secondary a,.reading,.event,.quick,.quick a { display:flex; align-items:center; gap:10px; }
  .notice { padding:10px 16px; background:#fa99331a; border:1px solid #fa993351; border-radius:6px; color:var(--amber); }
  .notice a { margin-right:auto; color:inherit; }
  .secondary a,summary { justify-content:space-between; color:var(--text-primary); }
  .secondary a:hover,summary:hover {color:var(--cyan);}
  .scroll { margin-top:12px; padding-right:5px; max-height:192px; overflow:auto; font-size:13px; }
  .reading { padding-block:9px; }
  .reading i { width:6px; height:6px; border-radius:50%; flex-shrink:0; }
  .reading span { flex:1; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .reading b { color:var(--text-secondary); font:500 12px var(--font-mono); }
  .device { padding-bottom:14px; }
  .track { height:5px; background:#8996c11f; border-radius:2px; margin:3px 0 7px; }
  .track div { height:100%; border-radius:2px; }
  small,p { color:var(--text-tertiary); font-size:12px; }
  summary { cursor:pointer; flex-wrap:wrap; }
  summary small,.event small { margin-left:auto; }
  details[open] summary { padding-bottom:18px; }
  details[open] summary :global(>svg) { transform:rotate(180deg); }
  .event { padding:10px 0; font-size:13px; border-top:1px solid var(--border-subtle); overflow-wrap:anywhere; }
  .event small { white-space:nowrap; }
  .quick { flex-wrap:wrap; }
  .quick a { margin-right:auto; font-size:13px; }
  @media(max-width:960px){
    .primary,.secondary {grid-template-columns:minmax(0,1fr);}
  }
  @media(max-width:500px){
    .dashboard { --gap:11px; --padding:14px; }
    .primary :global(h2),.secondary h2,details h2 {font-size:14px;gap:7px;}
  }
</style>

