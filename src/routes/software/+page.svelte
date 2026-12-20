<script lang="ts">
  // Software Inventory - View 10
  // Real Tauri IPC integration with live data

  import {
    getInstalledSoftware,
    getLoadedDrivers,
    getSystemServices,
    getStartupEntries,
    refreshInventory,
  } from '$lib/api/tauri';
  import type {
    InstalledProgram,
    DriverInfo,
    ServiceInfo,
    StartupEntry,
  } from '$lib/types/ghost';

  type TabId = 'programs' | 'drivers' | 'services' | 'startup' | 'updates';
  type SortDir = 'asc' | 'desc';

  let activeTab: TabId = $state('programs');
  let searchQuery = $state('');
  let sortKey = $state('name');
  let sortDir: SortDir = $state('asc');

  let programs: InstalledProgram[] = $state([]);
  let drivers: DriverInfo[] = $state([]);
  let services: ServiceInfo[] = $state([]);
  let startup: StartupEntry[] = $state([]);

  let loading = $state(true);
  let refreshing = $state(false);
  let error: string | null = $state(null);

  function formatSize(bytes?: number | null): string {
    if (!bytes) return '\u2014';
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  }

  function serviceStatusColor(status: string): string {
    if (status === 'Running') return 'var(--green)';
    if (status === 'Paused') return 'var(--amber)';
    if (status === 'Stopped') return 'var(--red, #ff4444)';
    return 'var(--text-tertiary)';
  }

  function matchesSearch(value: string | null | undefined): boolean {
    if (!searchQuery) return true;
    if (!value) return false;
    return value.toLowerCase().includes(searchQuery.toLowerCase());
  }

  // Filtered results based on search query
  let filteredPrograms = $derived.by(() => {
    if (!searchQuery) return programs;
    return programs.filter(
      (p) => matchesSearch(p.name) || matchesSearch(p.version) || matchesSearch(p.publisher)
    );
  });

  let filteredDrivers = $derived.by(() => {
    if (!searchQuery) return drivers;
    return drivers.filter(
      (d) => matchesSearch(d.name) || matchesSearch(d.provider) || matchesSearch(d.device_class)
    );
  });

  let filteredServices = $derived.by(() => {
    if (!searchQuery) return services;
    return services.filter(
      (s) => matchesSearch(s.name) || matchesSearch(s.display_name)
    );
  });

  let filteredStartup = $derived.by(() => {
    if (!searchQuery) return startup;
    return startup.filter(
      (e) => matchesSearch(e.name) || matchesSearch(e.command)
    );
  });

  // Generic sort helper
  function sortArray<T>(arr: T[], key: string, dir: SortDir): T[] {
    return [...arr].sort((a, b) => {
      const aVal = (a as Record<string, unknown>)[key];
      const bVal = (b as Record<string, unknown>)[key];
      if (aVal == null && bVal == null) return 0;
      if (aVal == null) return dir === 'asc' ? 1 : -1;
      if (bVal == null) return dir === 'asc' ? -1 : 1;
      if (typeof aVal === 'number' && typeof bVal === 'number') {
        return dir === 'asc' ? aVal - bVal : bVal - aVal;
      }
      if (typeof aVal === 'boolean' && typeof bVal === 'boolean') {
        return dir === 'asc' ? (aVal === bVal ? 0 : aVal ? -1 : 1) : (aVal === bVal ? 0 : aVal ? 1 : -1);
      }
      const strA = String(aVal).toLowerCase();
      const strB = String(bVal).toLowerCase();
      return dir === 'asc' ? strA.localeCompare(strB) : strB.localeCompare(strA);
    });
  }

  // Sorted + filtered results
  let sortedPrograms = $derived(sortArray(filteredPrograms, sortKey, sortDir));
  let sortedDrivers = $derived(sortArray(filteredDrivers, sortKey, sortDir));
  let sortedServices = $derived(sortArray(filteredServices, sortKey, sortDir));
  let sortedStartup = $derived(sortArray(filteredStartup, sortKey, sortDir));

  // Tab definitions with dynamic counts
  let tabs = $derived([
    { id: 'programs' as const, label: 'Installed Programs', count: filteredPrograms.length },
    { id: 'drivers' as const, label: 'Drivers', count: filteredDrivers.length },
    { id: 'services' as const, label: 'Services', count: filteredServices.length },
    { id: 'startup' as const, label: 'Startup Programs', count: filteredStartup.length },
    { id: 'updates' as const, label: 'Windows Updates', count: 0 },
  ]);

  function selectTab(tabId: TabId) {
    activeTab = tabId;
    sortKey = tabId === 'drivers' ? 'device_name' : 'name';
    sortDir = 'asc';
  }

  function toggleSort(key: string) {
    if (sortKey === key) {
      sortDir = sortDir === 'asc' ? 'desc' : 'asc';
    } else {
      sortKey = key;
      sortDir = 'asc';
    }
  }

  function sortIndicator(key: string): string {
    if (sortKey !== key) return '';
    return sortDir === 'asc' ? ' \u25B2' : ' \u25BC';
  }

  async function fetchAllData() {
    const [progs, drvs, svcs, starts] = await Promise.all([
      getInstalledSoftware(),
      getLoadedDrivers(),
      getSystemServices(),
      getStartupEntries(),
    ]);
    programs = progs;
    drivers = drvs;
    services = svcs;
    startup = starts;
  }

  async function initialLoad() {
    loading = true;
    error = null;
    try {
      await refreshInventory();
      await fetchAllData();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  async function handleRefresh() {
    refreshing = true;
    error = null;
    try {
      await refreshInventory();
      await fetchAllData();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      refreshing = false;
    }
  }

  // Fetch on mount
  $effect(() => {
    initialLoad();
  });
</script>

<div class="page-software">
  <!-- Tab Header -->
  <div class="glass-panel animate-in" style="animation-delay: 0ms;">
    <div class="tab-header">
      {#each tabs as tab, i}
        <button
          class="tab-btn"
          class:active={activeTab === tab.id}
          onclick={() => selectTab(tab.id)}
          style="animation-delay: {i * 50}ms;"
        >
          {tab.label}
          <span class="tab-count">{tab.count}</span>
        </button>
      {/each}
    </div>
  </div>

  <!-- Search Bar -->
  <div class="glass-panel animate-in" style="animation-delay: 80ms;">
    <div class="search-bar">
      <input
        type="text"
        class="form-input search-input"
        placeholder="Search {activeTab}..."
        bind:value={searchQuery}
      />
      <div class="search-actions">
        {#if error}
          <span class="tag tag-red" title={error}>Error</span>
        {/if}
        <button
          class="refresh-btn"
          onclick={handleRefresh}
          disabled={refreshing}
          title="Refresh inventory data"
        >
          <span class="refresh-icon" class:spinning={refreshing}>&#x21bb;</span>
          {refreshing ? 'Refreshing...' : 'Refresh'}
        </button>
      </div>
    </div>
  </div>

  <!-- Content Table -->
  <div class="glass-panel table-panel animate-in" style="animation-delay: 160ms;">
    <div class="panel-header">
      <span class="panel-title">
        {tabs.find(t => t.id === activeTab)?.label}
        <span class="count-badge">{tabs.find(t => t.id === activeTab)?.count}</span>
      </span>
    </div>

    {#if loading}
      <div class="loading-container">
        <div class="spinner"></div>
        <span class="loading-text">Scanning inventory...</span>
      </div>
    {:else}
      <div class="table-wrap">
        {#if activeTab === 'programs'}
          <table class="data-table">
            <thead>
              <tr>
                <th class="sortable" onclick={() => toggleSort('name')}>Name{sortIndicator('name')}</th>
                <th class="sortable" onclick={() => toggleSort('version')}>Version{sortIndicator('version')}</th>
                <th class="sortable" onclick={() => toggleSort('publisher')}>Publisher{sortIndicator('publisher')}</th>
                <th class="sortable" onclick={() => toggleSort('install_date')}>Install Date{sortIndicator('install_date')}</th>
                <th class="sortable" onclick={() => toggleSort('size_bytes')}>Size{sortIndicator('size_bytes')}</th>
                <th class="sortable" onclick={() => toggleSort('architecture')}>Arch{sortIndicator('architecture')}</th>
              </tr>
            </thead>
            <tbody>
              {#each sortedPrograms as prog, i}
                <tr class="animate-in" style="animation-delay: {200 + Math.min(i, 15) * 20}ms;">
                  <td style="color: var(--text-primary); font-weight: 500;">{prog.name}</td>
                  <td>{prog.version}</td>
                  <td style="color: var(--text-secondary);">{prog.publisher ?? '\u2014'}</td>
                  <td>{prog.install_date ?? '\u2014'}</td>
                  <td>{formatSize(prog.size_bytes)}</td>
                  <td>
                    {#if prog.architecture}
                      <span class="tag tag-cyan">{prog.architecture}</span>
                    {:else}
                      <span style="color: var(--text-tertiary);">{'\u2014'}</span>
                    {/if}
                  </td>
                </tr>
              {:else}
                <tr><td colspan="6" class="empty-msg">No programs found.</td></tr>
              {/each}
            </tbody>
          </table>

        {:else if activeTab === 'drivers'}
          <table class="data-table">
            <thead>
              <tr>
                <th class="sortable" onclick={() => toggleSort('device_name')}>Device{sortIndicator('device_name')}</th>
                <th class="sortable" onclick={() => toggleSort('provider')}>Provider{sortIndicator('provider')}</th>
                <th class="sortable" onclick={() => toggleSort('version')}>Version{sortIndicator('version')}</th>
                <th class="sortable" onclick={() => toggleSort('date')}>Date{sortIndicator('date')}</th>
                <th class="sortable" onclick={() => toggleSort('device_class')}>Class{sortIndicator('device_class')}</th>
                <th class="sortable" onclick={() => toggleSort('is_signed')}>Signed{sortIndicator('is_signed')}</th>
              </tr>
            </thead>
            <tbody>
              {#each sortedDrivers as drv, i}
                <tr class="animate-in" style="animation-delay: {200 + Math.min(i, 15) * 20}ms;">
                  <td style="color: var(--text-primary);">{drv.device_name}</td>
                  <td style="color: var(--text-secondary);">{drv.provider}</td>
                  <td>{drv.version}</td>
                  <td>{drv.date ?? '\u2014'}</td>
                  <td><span class="tag tag-gray">{drv.device_class}</span></td>
                  <td>
                    {#if drv.is_signed}
                      <span class="signed-yes" title={drv.signer ?? 'Signed'}>&#x2714;</span>
                    {:else}
                      <span class="signed-no">&#x2718;</span>
                    {/if}
                  </td>
                </tr>
              {:else}
                <tr><td colspan="6" class="empty-msg">No drivers found.</td></tr>
              {/each}
            </tbody>
          </table>

        {:else if activeTab === 'services'}
          <table class="data-table">
            <thead>
              <tr>
                <th class="sortable" onclick={() => toggleSort('name')}>Name{sortIndicator('name')}</th>
                <th class="sortable" onclick={() => toggleSort('display_name')}>Display Name{sortIndicator('display_name')}</th>
                <th class="sortable" onclick={() => toggleSort('status')}>Status{sortIndicator('status')}</th>
                <th class="sortable" onclick={() => toggleSort('start_type')}>Start Type{sortIndicator('start_type')}</th>
                <th class="sortable" onclick={() => toggleSort('account')}>Account{sortIndicator('account')}</th>
                <th class="sortable" onclick={() => toggleSort('pid')}>PID{sortIndicator('pid')}</th>
              </tr>
            </thead>
            <tbody>
              {#each sortedServices as svc, i}
                <tr class="animate-in" style="animation-delay: {200 + Math.min(i, 15) * 20}ms;">
                  <td style="color: var(--text-primary);">{svc.name}</td>
                  <td style="color: var(--text-secondary);">{svc.display_name}</td>
                  <td>
                    <span style="display: inline-flex; align-items: center; gap: 6px;">
                      <span class="status-dot" class:ok={svc.status === 'Running'} class:warning={svc.status === 'Paused'} class:offline={svc.status === 'Stopped'}></span>
                      <span style="color: {serviceStatusColor(svc.status)};">{svc.status}</span>
                    </span>
                  </td>
                  <td>{svc.start_type}</td>
                  <td style="font-size: 10px;">{svc.account ?? '\u2014'}</td>
                  <td style="color: var(--text-tertiary);">{svc.pid ?? '\u2014'}</td>
                </tr>
              {:else}
                <tr><td colspan="6" class="empty-msg">No services found.</td></tr>
              {/each}
            </tbody>
          </table>

        {:else if activeTab === 'startup'}
          <table class="data-table">
            <thead>
              <tr>
                <th class="sortable" onclick={() => toggleSort('name')}>Name{sortIndicator('name')}</th>
                <th class="sortable" onclick={() => toggleSort('command')}>Command{sortIndicator('command')}</th>
                <th class="sortable" onclick={() => toggleSort('location')}>Location{sortIndicator('location')}</th>
                <th class="sortable" onclick={() => toggleSort('enabled')}>Enabled{sortIndicator('enabled')}</th>
                <th class="sortable" onclick={() => toggleSort('publisher')}>Publisher{sortIndicator('publisher')}</th>
              </tr>
            </thead>
            <tbody>
              {#each sortedStartup as item, i}
                <tr class="animate-in" style="animation-delay: {200 + Math.min(i, 15) * 20}ms;">
                  <td style="color: var(--text-primary);">{item.name}</td>
                  <td class="command-cell" title={item.command}>{item.command}</td>
                  <td style="color: var(--text-secondary); font-size: 11px;">{item.location}</td>
                  <td>
                    {#if item.enabled}
                      <span class="signed-yes">&#x2714;</span>
                    {:else}
                      <span class="signed-no">&#x2718;</span>
                    {/if}
                  </td>
                  <td style="color: var(--text-secondary);">{item.publisher ?? '\u2014'}</td>
                </tr>
              {:else}
                <tr><td colspan="5" class="empty-msg">No startup entries found.</td></tr>
              {/each}
            </tbody>
          </table>

        {:else if activeTab === 'updates'}
          <div class="updates-placeholder">
            <span class="updates-icon">&#x1F6C8;</span>
            <p class="updates-text">Windows Update history requires elevated access. Coming soon.</p>
          </div>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .page-software {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    height: 100%;
    position: relative;
    z-index: 1;
  }

  .tab-header {
    display: flex;
    gap: 2px;
    padding: var(--space-2) var(--space-3);
    overflow-x: auto;
  }

  .tab-btn {
    padding: var(--space-2) var(--space-4);
    border: none;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-secondary);
    font-family: var(--font-body);
    font-size: var(--text-sm);
    font-weight: 500;
    cursor: pointer;
    transition: all var(--duration-fast) var(--ease-smooth);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    white-space: nowrap;
  }

  .tab-btn:hover {
    background: rgba(255, 255, 255, 0.04);
    color: var(--text-primary);
  }

  .tab-btn.active {
    background: rgba(131, 238, 213, 0.1);
    color: var(--cyan);
    font-weight: 600;
  }

  .tab-count {
    font-family: var(--font-mono);
    font-size: 9px;
    padding: 1px 6px;
    border-radius: var(--radius-full);
    background: rgba(131, 238, 213, 0.08);
    color: var(--cyan);
  }

  .search-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--space-2) var(--space-3);
    gap: var(--space-3);
  }

  .search-input {
    width: 300px;
  }

  .search-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .refresh-btn {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: 1px solid rgba(131, 238, 213, 0.2);
    border-radius: var(--radius-md);
    background: rgba(131, 238, 213, 0.06);
    color: var(--cyan);
    font-family: var(--font-body);
    font-size: var(--text-sm);
    font-weight: 500;
    cursor: pointer;
    transition: all var(--duration-fast) var(--ease-smooth);
  }

  .refresh-btn:hover:not(:disabled) {
    background: rgba(131, 238, 213, 0.12);
    border-color: rgba(131, 238, 213, 0.4);
  }

  .refresh-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .refresh-icon {
    display: inline-block;
    font-size: 14px;
    line-height: 1;
  }

  .refresh-icon.spinning {
    animation: spin 1s linear infinite;
  }

  @keyframes spin {
    from { transform: rotate(0deg); }
    to { transform: rotate(360deg); }
  }

  .table-panel {
    flex: 1;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  .table-wrap {
    flex: 1;
    overflow-y: auto;
    overflow-x: auto;
  }

  .sortable {
    cursor: pointer;
    user-select: none;
    white-space: nowrap;
  }

  .sortable:hover {
    color: var(--cyan);
  }

  .signed-yes {
    color: var(--green, #00ff88);
    font-size: 16px;
    font-weight: 700;
  }

  .signed-no {
    color: var(--red, #ff4444);
    font-size: 16px;
    font-weight: 700;
  }

  .command-cell {
    font-size: 10px;
    max-width: 300px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono);
    color: var(--text-secondary);
  }

  .empty-msg {
    text-align: center;
    padding: var(--space-6);
    color: var(--text-tertiary);
    font-style: italic;
  }

  /* Loading spinner */
  .loading-container {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-4);
    padding: var(--space-8);
    flex: 1;
  }

  .spinner {
    width: 40px;
    height: 40px;
    border: 3px solid rgba(131, 238, 213, 0.1);
    border-top-color: var(--cyan);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  .loading-text {
    color: var(--text-tertiary);
    font-family: var(--font-mono);
    font-size: var(--text-sm);
  }

  /* Updates placeholder */
  .updates-placeholder {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    padding: var(--space-8);
    flex: 1;
    min-height: 200px;
  }

  .updates-icon {
    font-size: 32px;
    opacity: 0.4;
  }

  .updates-text {
    color: var(--text-tertiary);
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    text-align: center;
  }
</style>
