<script lang="ts">
  import StatusDot from './StatusDot.svelte';
  import { formatBytes, formatBytesPerSec } from '$lib/utils/format';
  import type { DiskInfo, DiskMetrics } from '$types/ghost';

  interface Props {
    disk: DiskInfo;
    metrics?: DiskMetrics;
  }

  let { disk, metrics }: Props = $props();

  const usedBytes = $derived(disk.total_bytes - disk.available_bytes);
  const usagePercent = $derived(disk.total_bytes > 0 ? (usedBytes / disk.total_bytes) * 100 : 0);

  const barColor = $derived(
    usagePercent >= 90 ? 'linear-gradient(90deg, var(--amber), var(--red))' :
    usagePercent >= 70 ? 'linear-gradient(90deg, var(--amber), var(--amber))' :
    'linear-gradient(90deg, var(--cyan), var(--green))'
  );

  const pctColor = $derived(
    usagePercent >= 90 ? 'var(--red)' :
    usagePercent >= 70 ? 'var(--amber)' :
    'var(--green)'
  );

  const typeIcon: Record<string, string> = {
    NVMe: '\u26A1',
    SSD: '\uD83D\uDCBE',
    HDD: '\uD83D\uDCBF',
    Unknown: '\u2753'
  };

  const smartStatus = $derived(
    metrics?.smart_status === 'Healthy' ? 'ok' :
    metrics?.smart_status === 'Warning' ? 'warning' :
    metrics?.smart_status === 'Critical' ? 'critical' : 'unknown'
  );
</script>

<div class="disk-item">
  <div class="disk-icon">{typeIcon[disk.disk_type] || '\uD83D\uDCBF'}</div>
  <div class="disk-info">
    <div class="disk-name">{disk.model || disk.name}</div>
    <div class="disk-meta">
      {disk.disk_type} &bull; {disk.file_system} &bull; {disk.mount_point}
      {#if metrics?.temperature_celsius != null} &bull; {metrics.temperature_celsius.toFixed(0)}&deg;C{/if}
    </div>
    <div class="disk-bar">
      <div class="disk-bar-fill" style="width: {Math.min(usagePercent, 100)}%; background: {barColor};"></div>
    </div>
    <div class="disk-meta" style="margin-top: 2px; font-size: 10px;">
      {formatBytes(usedBytes)} / {formatBytes(disk.total_bytes)}
    </div>
    {#if metrics}
      <div class="disk-meta" style="margin-top: 2px;">
        R: {formatBytesPerSec(metrics.read_bytes_per_sec)} &bull; W: {formatBytesPerSec(metrics.write_bytes_per_sec)}
        &bull; <StatusDot status={smartStatus} size={5} />
        {metrics.smart_status || 'Unknown'}
      </div>
    {/if}
  </div>
  <div class="disk-pct" style="color: {pctColor};">{usagePercent.toFixed(0)}%</div>
</div>
