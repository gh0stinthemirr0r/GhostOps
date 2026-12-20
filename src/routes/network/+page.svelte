<script lang="ts">
  import Activity from '@lucide/svelte/icons/activity';
  import Network from '@lucide/svelte/icons/network';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import StatusDot from '$components/StatusDot.svelte';
  import TimelineChart from '$components/TimelineChart.svelte';
  import { snapshot, networkHistory, totalNetTx, totalNetRx, isPaused } from '$stores/telemetry';
  import { formatBytesPerSec, formatPercent } from '$lib/utils/format';

  let activeOnly = $state(false);
  const interfaces = $derived([...($snapshot?.networks ?? [])].sort((a, b) =>
    Number(b.is_up) - Number(a.is_up) || a.name.localeCompare(b.name)
  ));
  const inactive = $derived(interfaces.filter(iface => !iface.is_up).length);
  const visible = $derived(interfaces.filter(iface => !activeOnly || iface.is_up));
  const metrics = $derived(new Map($snapshot?.network_metrics.map(m => [m.interface_name, m] as const)));
  const peak = $derived(Math.max(0, ...$networkHistory.map(h => Math.max(h.tx, h.rx))));
  const scale = $derived(peak >= 1048576 ? 1048576 : peak >= 1024 ? 1024 : 1);
  const unit = $derived(scale === 1 ? 'B/s' : scale === 1024 ? 'KB/s' : 'MB/s');
</script>

<div class="network-view">
  {#if !$snapshot || !interfaces.length}
    <div class="glass-panel empty" role="status">
      <Network size={28} />
      {$snapshot ? 'No network interfaces detected' : 'Waiting for network data…'}
    </div>
  {:else}
    <section class="glass-panel">
      <header class="panel-header">
        <h2 class="panel-title"><Activity color="var(--cyan)" size={17} /> Network throughput</h2>
        <span>All interfaces · {unit}</span>
      </header>
      <div class="panel-body">
        <div class="rates">
          <span><ArrowDown size={16} /> Download <b>{metrics.size ? formatBytesPerSec($totalNetRx) : '—'}</b></span>
          <span><ArrowUp size={16} /> Upload <b>{metrics.size ? formatBytesPerSec($totalNetTx) : '—'}</b></span>
        </div>
        {#if $networkHistory.length > 1}
          <TimelineChart labels={$networkHistory.map(h => h.time)}
            series={[
              { label: 'Download ' + unit, data: $networkHistory.map(h => h.rx / scale), color: '#2de7f4' },
              { label: 'Upload ' + unit, data: $networkHistory.map(h => h.tx / scale), color: '#af89ff' }
            ]}
            yAxes={[{ id: 'y', label: unit, position: 'left', min: 0 }]} height={202} />
        {:else}
          <p class="empty" role="status">
            {!metrics.size ? 'Throughput unavailable' : $isPaused ? 'Collection paused' : 'Collecting throughput samples…'}
          </p>
        {/if}
      </div>
    </section>

    <div class="heading">
      <h2>Interfaces <span>{visible.length}</span></h2>
      {#if inactive || activeOnly}
        <label><input type="checkbox" bind:checked={activeOnly} /> Active only</label>
      {/if}
    </div>
    <div class="adapters">
      {#each visible as iface (iface.name)}
        {@const data = metrics.get(iface.name)}
        <section class="glass-panel">
          <header class="panel-header">
            <h3 class="panel-title"><Network size={16} color="var(--cyan)" /> {iface.name}</h3>
            <span><StatusDot status={iface.is_up ? 'ok' : 'offline'} size={7} />{iface.is_up ? 'Up' : 'Down'}</span>
          </header>
          <div class="panel-body">
            <dl class="addresses">
              <div><dt>Type</dt><dd>{iface.interface_type || '—'}{iface.speed_mbps ? ' · ' + iface.speed_mbps + ' Mbps' : ''}</dd></div>
              <div><dt>MAC</dt><dd>{iface.mac_address || '—'}</dd></div>
              {#each iface.ip_addresses as ip}
                <div><dt>{ip.includes(':') ? 'IPv6' : 'IPv4'}</dt><dd>{ip}</dd></div>
              {:else}
                <div><dt>IP</dt><dd>—</dd></div>
              {/each}
            </dl>

            {#if data && iface.is_up}
              <div class="rates">
                <span><ArrowDown size={15} /> Download <b>{formatBytesPerSec(data.bytes_received)}</b></span>
                <span><ArrowUp size={15} /> Upload <b>{formatBytesPerSec(data.bytes_sent)}</b></span>
              </div>
              {#if data.bandwidth_usage_percent != null}
                <div class="bandwidth">
                  Bandwidth used
                  <progress max="100" value={data.bandwidth_usage_percent} aria-label="Bandwidth used"></progress>
                  {formatPercent(data.bandwidth_usage_percent)}
                </div>
              {/if}
              <dl class="packets">
                <div><dt>Packets sent</dt><dd>{data.packets_sent.toLocaleString()}</dd></div>
                <div><dt>Packets received</dt><dd>{data.packets_received.toLocaleString()}</dd></div>
                <div><dt>Errors in</dt><dd class:error={data.errors_in > 0}>{data.errors_in.toLocaleString()}</dd></div>
                <div><dt>Errors out</dt><dd class:error={data.errors_out > 0}>{data.errors_out.toLocaleString()}</dd></div>
              </dl>
            {:else if iface.is_up}
              <p>No traffic readings available for this interface.</p>
            {/if}
          </div>
        </section>
      {:else}
        <p>No active network interfaces.</p>
      {/each}
    </div>
  {/if}
</div>

<style>
  .network-view, .adapters { display: grid; gap: 16px; grid-template-columns: minmax(0, 1fr); }
  .network-view { container-type: inline-size; }
  .adapters { grid-template-columns: repeat(auto-fit, minmax(min(435px, 100%), 1fr)); align-items: start; }
  .empty { display: grid; place-items: center; gap: 12px; padding: 52px 14px; }
  .panel-header, .rates, .heading, .rates span, .panel-header > span, label, .bandwidth {
    display: flex; align-items: center; flex-wrap: wrap; gap: 8px;
  }
  .panel-header > span, .heading span, dd, .bandwidth { font: 400 12px var(--font-mono); }
  .panel-header > span, .heading span, label, dt, p, .empty, .bandwidth { color: var(--text-secondary); }
  .panel-title, dd { overflow-wrap: anywhere; }
  .heading { justify-content: space-between; margin-top: 4px; }
  .heading h2 { font: 700 18px var(--font-display); }
  .heading span { margin-left: 6px; }
  label { cursor: pointer; font-size: 13px; }
  input, progress { accent-color: var(--cyan); }
  .rates { gap: 8px 32px; margin-bottom: 16px; color: var(--cyan); font-size: 13px; }
  .rates span + span { color: var(--violet); }
  b { color: var(--text-primary); font: 700 20px var(--font-number); }
  .addresses { display: grid; gap: 8px; padding-bottom: 14px; }
  .addresses div { display: flex; justify-content: space-between; gap: 12px; }
  .addresses dd { text-align: right; }
  .adapters .rates { justify-content: space-between; border-top: 1px solid var(--border-subtle); padding-top: 14px; }
  .adapters b { font-size: 16px; }
  .bandwidth { margin-bottom: 16px; }
  progress { flex: 1; min-width: 60px; height: 8px; }
  .packets {
    display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px;
    border-top: 1px solid var(--border-subtle); padding-top: 14px;
  }
  dt { font-size: 12px; }
  .packets dd { margin-top: 4px; font-size: 13px; }
  .error { color: var(--red); }
  @container (min-width: 900px) { .packets { grid-template-columns: 1.1fr 1.4fr .75fr .75fr; } }
</style>
