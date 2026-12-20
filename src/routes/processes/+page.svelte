<script lang="ts">
  import { snapshot, processRows } from '$stores/telemetry';
  import { formatBytes, relativeTime } from '$lib/utils/format';
  import type { ProcessInfo } from '$types/ghost';
  import Search from '@lucide/svelte/icons/search';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import List from '@lucide/svelte/icons/list';
  import Tree from '@lucide/svelte/icons/list-tree';

  // View mode
  let viewMode = $state<'flat' | 'tree'>('flat');

  // Search & filter
  let searchQuery = $state('');
  let filterMode: 'all' | 'user' | 'system' = $state('all');

  // Table sort state
  type SortKey = keyof ProcessInfo | 'disk_total';
  let sortKey: SortKey = $state('cpu_usage');
  let sortDir: 'asc' | 'desc' = $state('desc');

  const presets = [
    ['cpu_usage', 'Top CPU'], ['memory_bytes', 'Top Memory'],
    ['disk_total', 'Top Disk'], ['start_time', 'Newest']
  ] as const;

  const columns: { key: SortKey; label: string; hint?: string; optional?: boolean }[] = [
    { key: 'name', label: 'Process' },
    { key: 'cpu_usage', label: 'CPU', hint: 'Share of total CPU capacity' },
    { key: 'memory_bytes', label: 'Memory' },
    { key: 'disk_total', label: 'Disk I/O', hint: 'Read and write bytes combined in the latest sample' },
    { key: 'disk_read_bytes', label: 'Read' },
    { key: 'disk_write_bytes', label: 'Write' },
    { key: 'pid', label: 'PID' },
    { key: 'status', label: 'Status' },
    { key: 'start_time', label: 'Started' },
    { key: 'parent_pid', label: 'Parent PID' },
    { key: 'user', label: 'User', optional: true },
    { key: 'thread_count', label: 'Threads', optional: true },
    { key: 'handle_count', label: 'Handles', optional: true }
  ];
  const visibleColumns = $derived(columns.filter(({ key, optional }) =>
    !optional || key === 'disk_total' || $processRows.some(p => p[key] != null)
  ));

  function toggleSort(key: SortKey) {
    if (sortKey === key) sortDir = sortDir === 'desc' ? 'asc' : 'desc';
    else {
      sortKey = key;
      sortDir = ['name', 'user', 'status', 'pid'].includes(key) ? 'asc' : 'desc';
    }
  }

  function sortValue(p: ProcessInfo) {
    if (sortKey === 'disk_total') return p.disk_read_bytes + p.disk_write_bytes;
    if (sortKey === 'start_time') {
      const time = Date.parse(p.start_time);
      return Number.isFinite(time) ? time : null;
    }
    return p[sortKey];
  }

  function isSystem(user: string | null) {
    return !user || /^(?:system|local service|network service|root|0|S-1-5-(?:18|19|20))$/i.test(user);
  }

  // Filtered + sorted processes
  const filteredProcesses = $derived.by(() => {
    let procs = [...$processRows];

    // Search filter
    if (searchQuery.trim()) {
      const q = searchQuery.trim().toLowerCase();
      procs = procs.filter(p =>
        p.name.toLowerCase().includes(q) ||
        String(p.pid).includes(q) ||
        (p.user ?? '').toLowerCase().includes(q)
      );
    }

    // Category filter
    if (filterMode !== 'all') procs = procs.filter(p => isSystem(p.user) === (filterMode === 'system'));

    // Sort
    procs.sort((a, b) => {
      const aVal = sortValue(a);
      const bVal = sortValue(b);
      if (aVal == null || bVal == null) return Number(aVal == null) - Number(bVal == null);
      const delta = typeof aVal === 'number' && typeof bVal === 'number'
        ? aVal - bVal : String(aVal).localeCompare(String(bVal));
      return (sortDir === 'desc' ? -delta : delta) || a.pid - b.pid;
    });

    return procs;
  });

  // Tree building for process tree view
  type TreeNode = ProcessInfo & { children: TreeNode[]; depth: number };

  const processTree = $derived.by(() => {
    const procs = filteredProcesses;
    const map = new Map<number, TreeNode>();
    const roots: TreeNode[] = [];

    for (const p of procs) {
      map.set(p.pid, { ...p, children: [], depth: 0 });
    }

    for (const p of procs) {
      const node = map.get(p.pid)!;
      if (p.parent_pid && p.parent_pid !== p.pid && map.has(p.parent_pid)) {
        const parent = map.get(p.parent_pid)!;
        parent.children.push(node);
      } else {
        roots.push(node);
      }
    }

    // Flatten tree with cycle-safe recursive depth tracking
    const flat: (ProcessInfo & { depth: number })[] = [];
    const visited = new Set<number>();
    const MAX_DEPTH = 32;
    function walk(nodes: TreeNode[], depth: number) {
      for (const n of nodes) {
        if (visited.has(n.pid)) continue;
        visited.add(n.pid);
        n.depth = depth;
        flat.push(n);
        if (depth < MAX_DEPTH) {
          walk(n.children, depth + 1);
        }
      }
    }
    walk(roots, 0);

    // Append any nodes involved in detached cycles
    for (const node of map.values()) {
      if (!visited.has(node.pid)) {
        walk([node], 0);
      }
    }
    return flat;
  });

  // Aggregate stats
  const aggregateStats = $derived.by(() => {
    const procs = $processRows;
    const running = procs.filter(p => p.status.toLowerCase().includes('run')).length;
    const sleeping = procs.filter(p => p.status.toLowerCase().includes('sleep')).length;
    const other = procs.length - running - sleeping;
    const totalCpu = procs.reduce((s, p) => s + p.cpu_usage, 0);
    const totalMem = procs.reduce((s, p) => s + p.memory_bytes, 0);
    return { total: procs.length, running, sleeping, other, totalCpu, totalMem };
  });

  function statusColor(status: string): string {
    if (status.toLowerCase().includes('run')) return 'var(--green)';
    if (status.toLowerCase().includes('sleep')) return 'var(--text-tertiary)';
    return 'var(--amber)';
  }

  function cpuColor(usage: number): string {
    if (usage >= 50) return 'var(--red)';
    if (usage >= 20) return 'var(--amber)';
    if (usage >= 5) return 'var(--cyan)';
    return 'var(--text-secondary)';
  }

  const displayProcesses: (ProcessInfo & { depth?: number })[] = $derived(
    viewMode === 'tree' ? processTree : filteredProcesses
  );
</script>

<section class="glass-panel processes" aria-label="Tracked processes">
  <div class="toolbar">
    <label class="search">
      <Search size={16}/>
      <input type="search" class="form-input" aria-label="Search by process, PID or user"
        placeholder="Process, PID or user…" bind:value={searchQuery}/>
    </label>
    <div class="segmented-control" role="group" aria-label="Filter by owner">
      {#each ['all', 'user', 'system'] as mode}
        <button class="segmented-btn" class:active={filterMode === mode} aria-pressed={filterMode === mode}
          onclick={() => filterMode = mode as typeof filterMode}>{mode}</button>
      {/each}
    </div>
    <div class="segmented-control views" role="group" aria-label="Process view">
      <button class="segmented-btn" class:active={viewMode === 'flat'} aria-pressed={viewMode === 'flat'}
        onclick={() => viewMode = 'flat'}><List size={14}/>List</button>
      <button class="segmented-btn" class:active={viewMode === 'tree'} aria-pressed={viewMode === 'tree'}
        onclick={() => viewMode = 'tree'}><Tree size={14}/>Tree</button>
    </div>
    <div class="presets" role="group" aria-label="Rank tracked processes">
      {#each presets as [key, label]}
        <button class="btn" aria-pressed={sortKey === key && sortDir === 'desc'}
          onclick={() => { sortKey = key; sortDir = 'desc'; }}>{label}</button>
      {/each}
    </div>
  </div>

  <div class="stats">
    <span class="count"><strong>{aggregateStats.total}</strong> tracked
      {#if filteredProcesses.length !== aggregateStats.total} · {filteredProcesses.length} shown{/if}
    </span>
    <span>Running <strong style:color="var(--green)">{aggregateStats.running}</strong></span>
    <span>Sleeping <strong>{aggregateStats.sleeping}</strong></span>
    {#if aggregateStats.other}<span>Other <strong>{aggregateStats.other}</strong></span>{/if}
    <span class="usage">CPU <strong style:color="var(--cyan)">{aggregateStats.totalCpu.toFixed(1)}%</strong></span>
    <span>Memory <strong style:color="var(--violet)">{formatBytes(aggregateStats.totalMem)}</strong></span>
  </div>

  <div class="table-wrap" role="region" aria-label="Process details">
    <table class="data-table" aria-label="Tracked processes" aria-describedby="process-units">
      <thead>
        <tr>
          {#each visibleColumns as col (col.key)}
            {@const sorted = col.key === sortKey}
            <th scope="col" aria-sort={sorted ? sortDir === 'desc' ? 'descending' : 'ascending' : undefined}>
              <button title={col.hint} onclick={() => toggleSort(col.key)}>
                {col.label}
                <span class:sorted>
                  {#if sorted && sortDir === 'asc'}<ArrowUp size={12}/>{:else}<ArrowDown size={12}/>{/if}
                </span>
              </button>
            </th>
          {/each}
        </tr>
      </thead>
      <tbody>
        {#each displayProcesses as p (p.pid)}
          <tr>
            {#each visibleColumns as col (col.key)}
              {#if col.key === 'name'}
                <td class="name" title={p.name}>
                  <span style:padding-left={Math.min(p.depth ?? 0, 8) * 14 + 'px'}>
                    {#if p.depth}<i aria-hidden="true">└</i>{/if}{p.name}
                  </span>
                </td>
              {:else if col.key === 'cpu_usage'}
                <td class="cpu" style:color={cpuColor(p.cpu_usage)}>
                  {p.cpu_usage.toFixed(1)}%
                  <div class="meter"><div style:width={p.cpu_usage + '%'}></div></div>
                </td>
              {:else if col.key === 'memory_bytes' || col.key === 'disk_read_bytes' || col.key === 'disk_write_bytes'}
                <td>{formatBytes(p[col.key])}</td>
              {:else if col.key === 'disk_total'}
                <td class:highlight={sortKey === 'disk_total'}>{formatBytes(p.disk_read_bytes + p.disk_write_bytes)}</td>
              {:else if col.key === 'status'}
                <td style:color={statusColor(p.status)}>{p.status}</td>
              {:else if col.key === 'start_time'}
                <td title={p.start_time}>{Number.isFinite(Date.parse(p.start_time)) ? relativeTime(p.start_time) : '—'}</td>
              {:else}
                <td title={String(p[col.key] ?? '')}>{p[col.key] ?? '—'}</td>
              {/if}
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
    {#if displayProcesses.length === 0}
      <p class="empty" role="status">
        {!$snapshot ? 'Waiting for process data…' : !$processRows.length ? 'No processes reported' : 'No processes match your filters'}
      </p>
    {/if}
  </div>
  <p id="process-units">CPU shows each process’s share of total capacity. Disk I/O includes reads and writes during the latest sample.</p>
</section>

<style>
  .processes { container-type:inline-size; }
  .toolbar, .stats, .presets, .segmented-btn, th button { display:flex; align-items:center; }
  .toolbar, .stats { flex-wrap:wrap; gap:12px; padding:16px 18px; }
  .search { flex:1; min-width:190px; position:relative; }
  .search :global(svg) { position:absolute; top:50%; left:11px; transform:translateY(-50%); color:var(--text-tertiary); }
  .search input { width:100%; padding-left:35px; height:36px; font:13px var(--font-body); }
  .segmented-btn { height:30px; font:500 12px var(--font-body); text-transform:capitalize; gap:6px; justify-content:center; }
  .segmented-btn:not(.active):hover { color:var(--cyan); }
  .presets { gap:5px; }
  .presets button { padding-inline:10px; font-size:12px; height:34px; justify-content:center; }
  .presets button[aria-pressed=true] { background:#2de7f412; border-color:var(--cyan-dim); color:var(--cyan); }
  .stats { border-block:1px solid var(--border-subtle); padding-block:12px; gap:7px 18px; color:var(--text-secondary); font-size:13px; }
  .stats strong { color:var(--text-primary); font:500 13px var(--font-mono); }
  .count { color:var(--text-primary); }
  .usage { margin-left:auto; }
  .table-wrap { max-height:max(320px, calc(100dvh - var(--header-h) - 230px)); overflow:auto; scrollbar-width:thin; }
  table { border-collapse:separate; border-spacing:0; }
  .data-table th { padding:0; background:var(--bg-surface); color:var(--text-tertiary); }
  th button {
    width:100%; background:none; border:0; padding:13px 10px;
    font:500 10px var(--font-mono); letter-spacing:.07em; text-transform:uppercase;
    justify-content:flex-end; gap:3px;
  }
  th button span { opacity:0; display:flex; }
  th button:hover span, th button:focus-visible span, th .sorted { opacity:1; }
  th button:hover, th[aria-sort] button { color:var(--cyan); }
  .data-table td { text-align:right; padding:11px 10px; color:var(--text-secondary); font-size:12px; max-width:210px; overflow:hidden; text-overflow:ellipsis; }
  .data-table td.highlight { color:var(--cyan); }
  .data-table th:first-child, .data-table td.name {
    position:sticky; left:0; background:var(--bg-surface); border-right:1px solid var(--border-subtle);
  }
  .data-table th:first-child { z-index:3; }
  th:first-child button { justify-content:flex-start; padding-left:18px; }
  .data-table td.name { text-align:left; padding-left:18px; z-index:1; font:500 13px var(--font-body); color:var(--text-primary); }
  .data-table tr:hover td.name { background:var(--bg-elevated); }
  .name span { display:block; width:clamp(130px,17cqi,220px); overflow:hidden; text-overflow:ellipsis; }
  .name i { color:var(--text-tertiary); margin-right:5px; font-style:normal; }
  .cpu { min-width:88px; }
  .meter { height:2px; margin-top:4px; background:var(--border-default); }
  .meter div { height:100%; background:currentColor; }
  #process-units, .empty { color:var(--text-tertiary); font-size:12px; padding:12px 18px; }
  .empty { text-align:center; padding:38px 16px; }
  @container (width < 970px) {
    .presets { order:2; flex:1 1 100%; }
    .presets button { flex:1; }
    .usage { margin-left:0; }
    .table-wrap { max-height:max(320px,calc(100dvh - var(--header-h) - 290px)); }
  }
  @container (width < 605px) {
    .toolbar, .stats { padding:12px; gap:8px; }
    .search { flex-basis:100%; }
    .views { margin-left:auto; }
    .segmented-btn, .presets button { padding-inline:7px; }
    .name span { width:116px; }
    .stats { gap:5px 14px; }
    .count { flex-basis:100%; }
  }
  @container (width < 360px) {
    .presets { display:grid; grid-template-columns:1fr 1fr; }
    .segmented-btn { padding-inline:5px; gap:3px; }
  }
</style>
