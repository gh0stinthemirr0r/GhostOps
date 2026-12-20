<script lang="ts">
  import HardDrive from '@lucide/svelte/icons/hard-drive';
  import Activity from '@lucide/svelte/icons/activity';
  import StatusDot from '$components/StatusDot.svelte';
  import TimelineChart from '$components/TimelineChart.svelte';
  import { snapshot, diskHistory, hasDiskCounters, isPaused } from '$stores/telemetry';
  import { formatBytes, formatBytesPerSec, formatTemp, formatPercent } from '$lib/utils/format';

  const disks = $derived($snapshot?.disks ?? []);
  const reporting = $derived($snapshot?.disk_metrics.some(hasDiskCounters));
  const latest = $derived($diskHistory.at(-1));
  const peak = $derived(Math.max(0, ...$diskHistory.map(h => Math.max(h.read, h.write))));
  const scale = $derived(peak >= 1048576 ? 1048576 : peak >= 1024 ? 1024 : 1);
  const unit = $derived(scale === 1 ? 'B/s' : scale === 1024 ? 'KB/s' : 'MB/s');

  function smartStatus(status: string | null): 'ok' | 'warning' | 'critical' | 'unknown' {
    if (status === 'Healthy') return 'ok';
    if (status === 'Warning') return 'warning';
    if (status === 'Critical') return 'critical';
    return 'unknown';
  }
</script>

<div class="storage-view">
  {#if !$snapshot || !disks.length}
    <div role="status" class="glass-panel empty">
      <HardDrive size={28} />
      {$snapshot ? 'No storage devices detected' : 'Waiting for storage data…'}
    </div>
  {:else}
    <section class="glass-panel">
      <header class="panel-header">
        <h2 class="panel-title"><Activity size={17} color="var(--cyan)" /> Disk I/O</h2>
        <span>All drives · {unit}</span>
      </header>
      <div class="panel-body">
        {#if reporting && latest}
          <div class="rates">
            <span>Read <b>{formatBytesPerSec(latest.read)}</b></span>
            <span>Write <b>{formatBytesPerSec(latest.write)}</b></span>
          </div>
        {/if}
        {#if reporting && peak && $diskHistory.length > 1}
          <TimelineChart labels={$diskHistory.map(h => h.time)}
            series={[
              { label: 'Read ' + unit, data: $diskHistory.map(h => h.read / scale), color: '#2de7f4' },
              { label: 'Write ' + unit, data: $diskHistory.map(h => h.write / scale), color: '#af89ff' }
            ]}
            yAxes={[{ id: 'y', label: unit, position: 'left', min: 0 }]} height={202} />
        {:else}
          <p role="status">
            {#if !reporting}
              Disk throughput unavailable.
            {:else if $isPaused}
              Collection paused.
            {:else if $diskHistory.length < 2}
              Collecting disk samples…
            {:else}
              No read or write activity reported in the current window.
            {/if}
          </p>
        {/if}
      </div>
    </section>
    <h2 class="heading">Drives <span>{disks.length}</span></h2>
    <div class="drives">
      {#each disks as disk, i (disk.mount_point + ':' + disk.name)}
        {@const metrics = $snapshot.disk_metrics[i]?.disk_name === disk.name
          ? $snapshot.disk_metrics[i] : $snapshot.disk_metrics.find(m => m.disk_name === disk.name)}
        {@const used = Math.max(0, disk.total_bytes - disk.available_bytes)}
        {@const pct = disk.total_bytes ? used / disk.total_bytes * 100 : 0}
        {@const tone = pct >= 90 ? 'var(--red)' : pct >= 75 ? 'var(--amber)' : 'var(--cyan)'}
        <section class="glass-panel">
          <header class="panel-header">
            <h3 class="panel-title"><HardDrive size={17} color="var(--cyan)" />
              {disk.model || disk.name || disk.mount_point}
            </h3>
            <span>{disk.disk_type === 'Unknown' ? 'Drive' : disk.disk_type}{disk.is_removable ? ' · Removable' : ''}</span>
          </header>
          <div class="panel-body">
            <div class="usage">
              <span>{disk.mount_point} · {disk.file_system || 'Unknown file system'}</span>
              <strong style:color={tone}>{disk.total_bytes ? formatPercent(pct) : '—'}</strong>
            </div>
            {#if disk.total_bytes}
              <div class="track" aria-hidden="true">
                <span style:width={pct + '%'} style:background={tone}></span>
              </div>
              <div class="usage">
                <span>{formatBytes(used)} of {formatBytes(disk.total_bytes)} used</span>
                <span>{formatBytes(disk.available_bytes)} free</span>
              </div>
            {:else}
              <p>Capacity unavailable</p>
            {/if}
            {#if metrics}
              <dl>
                {#if hasDiskCounters(metrics)}
                  <div><dt>Read</dt><dd>{formatBytesPerSec(metrics.read_bytes_per_sec)}</dd></div>
                  <div><dt>Write</dt><dd>{formatBytesPerSec(metrics.write_bytes_per_sec)}</dd></div>
                {/if}
                {#if metrics.iops_read || metrics.iops_write}
                  <div><dt>Read IOPS</dt><dd>{metrics.iops_read.toLocaleString()}</dd></div>
                  <div><dt>Write IOPS</dt><dd>{metrics.iops_write.toLocaleString()}</dd></div>
                {/if}
                {#if metrics.temperature_celsius != null}
                  <div><dt>Temperature</dt><dd class:warn={metrics.temperature_celsius >= 60}>{formatTemp(metrics.temperature_celsius)}</dd></div>
                {/if}
                {#if metrics.queue_depth != null}
                  <div><dt>Queue depth</dt><dd>{metrics.queue_depth}</dd></div>
                {/if}
              </dl>
              <details>
                <summary>Drive health
                  <span><StatusDot status={smartStatus(metrics.smart_status)} size={7} />{metrics.smart_status || 'Unavailable'}</span>
                </summary>
                <dl class="health">
                  <div><dt>S.M.A.R.T. status</dt><dd>{metrics.smart_status || 'Unavailable'}</dd></div>
                  {#if disk.serial_number}<div><dt>Serial number</dt><dd>{disk.serial_number}</dd></div>{/if}
                  {#if metrics.temperature_celsius != null}
                    <div><dt>Temperature</dt><dd class:warn={metrics.temperature_celsius >= 60}>{formatTemp(metrics.temperature_celsius)}</dd></div>
                  {/if}
                  {#if disk.total_bytes}
                    <div><dt>Disk usage</dt><dd style:color={tone}>{formatPercent(pct)}</dd></div>
                  {/if}
                  {#if metrics.latency_read_ms != null}
                    <div><dt>Read latency</dt><dd class:warn={metrics.latency_read_ms > 20}>{metrics.latency_read_ms.toFixed(2)} ms</dd></div>
                  {/if}
                  {#if metrics.latency_write_ms != null}
                    <div><dt>Write latency</dt><dd class:warn={metrics.latency_write_ms > 20}>{metrics.latency_write_ms.toFixed(2)} ms</dd></div>
                  {/if}
                </dl>
              </details>
            {:else}
              <p>No drive metrics available.</p>
            {/if}
          </div>
        </section>
      {/each}
    </div>
  {/if}
</div>

<style>
  .storage-view, .drives { display: grid; gap: 16px; grid-template-columns: minmax(0, 1fr); }
  .drives { grid-template-columns: repeat(auto-fit, minmax(min(435px, 100%), 1fr)); align-items: start; }
  .empty { display: grid; place-items: center; gap: 12px; padding: 52px 14px; }
  .panel-header, .rates, .usage, .health div { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; }
  .panel-header > span, .heading span, dd, summary span { font: 400 12px var(--font-mono); }
  .panel-header > span, .heading span, dt, p, .empty, .usage, summary span { color: var(--text-secondary); }
  .panel-title, dd, .usage { overflow-wrap: anywhere; }
  .heading { margin-top: 4px; font: 700 18px var(--font-display); }
  .heading span { margin-left: 6px; }
  .rates { gap: 8px 32px; margin-bottom: 16px; color: var(--cyan); font-size: 13px; }
  .rates span + span { color: var(--violet); }
  .rates span::before { content: ''; display: inline-block; width: 18px; border-top: 2px solid; vertical-align: middle; margin-right: 8px; }
  b { color: var(--text-primary); font: 700 20px var(--font-number); margin-left: 6px; }
  .usage, .health div { justify-content: space-between; font-size: 13px; }
  strong { font: 700 22px var(--font-number); }
  .track {
    height: 8px; background: var(--border-default); margin: 10px 0;
    mask: repeating-linear-gradient(90deg, black 0 8px, transparent 8px 10px);
  }
  .track span { display: block; height: 100%; }
  details, dl:not(:empty) { border-top: 1px solid var(--border-subtle); margin-top: 16px; padding-top: 14px; }
  dl {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(95px, 1fr));
    gap: 12px;
  }
  dt { font-size: 12px; }
  dd { margin-top: 3px; }
  .warn { color: var(--amber); }
  summary { cursor: pointer; color: var(--text-primary); font-size: 13px; }
  summary:hover { color: var(--cyan); }
  summary span { float: right; display: inline-flex; align-items: center; gap: 6px; }
  .health { grid-template-columns: 1fr; }
  .health dd { margin-top: 0; }
</style>
