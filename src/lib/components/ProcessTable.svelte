<script lang="ts">
  import type { ProcessInfo } from '$types/ghost';
  import { formatBytes } from '$lib/utils/format';

  interface Props {
    processes: ProcessInfo[];
    maxRows?: number;
  }

  let { processes = [], maxRows = 15 }: Props = $props();

  let sortKey: keyof ProcessInfo = $state('cpu_usage');
  let sortDir: 'asc' | 'desc' = $state('desc');

  function toggleSort(key: keyof ProcessInfo) {
    if (sortKey === key) {
      sortDir = sortDir === 'asc' ? 'desc' : 'asc';
    } else {
      sortKey = key;
      sortDir = 'desc';
    }
  }

  const sorted = $derived.by(() => {
    const copy = [...processes];
    copy.sort((a, b) => {
      const aVal = a[sortKey];
      const bVal = b[sortKey];
      if (typeof aVal === 'number' && typeof bVal === 'number') {
        return sortDir === 'desc' ? bVal - aVal : aVal - bVal;
      }
      const aStr = String(aVal ?? '');
      const bStr = String(bVal ?? '');
      return sortDir === 'desc' ? bStr.localeCompare(aStr) : aStr.localeCompare(bStr);
    });
    return copy.slice(0, maxRows);
  });

  function cpuColor(usage: number): string {
    if (usage >= 50) return 'var(--amber)';
    if (usage >= 20) return 'var(--cyan)';
    return 'var(--text-secondary)';
  }

  function statusColor(status: string): string {
    if (status.toLowerCase().includes('run')) return 'var(--green)';
    if (status.toLowerCase().includes('sleep')) return 'var(--text-tertiary)';
    return 'var(--amber)';
  }
</script>

<div class="process-table-wrap">
  <table class="data-table">
    <thead>
      <tr>
        <th class:sorted={sortKey === 'pid'} onclick={() => toggleSort('pid')}>
          PID <span class="sort-arrow">{sortKey === 'pid' ? (sortDir === 'desc' ? '\u25BC' : '\u25B2') : ''}</span>
        </th>
        <th class:sorted={sortKey === 'name'} onclick={() => toggleSort('name')}>
          Name <span class="sort-arrow">{sortKey === 'name' ? (sortDir === 'desc' ? '\u25BC' : '\u25B2') : ''}</span>
        </th>
        <th class:sorted={sortKey === 'cpu_usage'} onclick={() => toggleSort('cpu_usage')}>
          CPU <span class="sort-arrow">{sortKey === 'cpu_usage' ? (sortDir === 'desc' ? '\u25BC' : '\u25B2') : ''}</span>
        </th>
        <th class:sorted={sortKey === 'memory_bytes'} onclick={() => toggleSort('memory_bytes')}>
          Memory <span class="sort-arrow">{sortKey === 'memory_bytes' ? (sortDir === 'desc' ? '\u25BC' : '\u25B2') : ''}</span>
        </th>
        <th>Disk R/W</th>
        <th>Status</th>
      </tr>
    </thead>
    <tbody>
      {#each sorted as proc, i}
        <tr class="animate-in" style="animation-delay: {i * 30}ms;">
          <td style="color: var(--text-tertiary);">{proc.pid}</td>
          <td title={proc.name}>{proc.name.length > 28 ? proc.name.slice(0, 28) + '\u2026' : proc.name}</td>
          <td style="color: {cpuColor(proc.cpu_usage)};">
            {proc.cpu_usage.toFixed(1)}%
            <span class="proc-cpu-bar" style="width: {Math.min(80, proc.cpu_usage * 1.5)}px; background: linear-gradient(90deg, {cpuColor(proc.cpu_usage)}, {proc.cpu_usage >= 50 ? 'var(--red)' : 'var(--cyan)'});"></span>
          </td>
          <td>{formatBytes(proc.memory_bytes)}</td>
          <td>{formatBytes(proc.disk_read_bytes)}/s / {formatBytes(proc.disk_write_bytes)}/s</td>
          <td style="color: {statusColor(proc.status)};">{proc.status}</td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .process-table-wrap {
    overflow-y: auto;
    max-height: 400px;
  }
</style>
