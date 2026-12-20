<script lang="ts">
  import { modal } from '$lib/utils/modal';
  import StatusDot from '$components/StatusDot.svelte';
  import {
    getFleetPeers, getFleetSnapshot, getFleetAlerts,
    addFleetPeer, removeFleetPeer, toggleFleetPeer
  } from '$api/tauri';
  import type { FleetPeer, FleetSnapshot, FleetAlert, EndpointSummary, PeerStatus } from '$types/ghost';
  import { formatPeerStatus } from '$lib/utils/format';

  // State
  let peers = $state<FleetPeer[]>([]);
  let snapshot = $state<FleetSnapshot | null>(null);
  let alerts = $state<FleetAlert[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let refreshing = $state(false);

  // Add Peer Modal
  let showAddPeer = $state(false);
  let newPeerAddress = $state('');
  let newPeerToken = $state('');
  let newPeerTls = $state(false);
  let adding = $state(false);
  let addError = $state('');

  function closeAddPeer() {
    if (adding) return;
    showAddPeer = false;
    addError = '';
    newPeerToken = '';
  }

  // Peer detail
  let selectedPeer = $state<string | null>(null);

  // Derived
  let onlineCount = $derived(snapshot?.online_peers ?? 0);
  let totalCount = $derived(snapshot?.total_peers ?? peers.length);
  let totalAlerts = $derived(alerts.length);
  const avgCpu = $derived.by(() => {
    const readings = (snapshot?.endpoints ?? []).flatMap(ep =>
      ep.cpu_usage_percent === null ? [] : [ep.cpu_usage_percent]
    );
    if (!readings.length) return '—';
    return (readings.reduce((sum, n) => sum + n, 0) / readings.length).toFixed(1) + '%';
  });

  // Load on mount
  $effect(() => {
    loadFleet();
    const interval = setInterval(refreshFleet, 15000);
    return () => clearInterval(interval);
  });

  async function loadFleet() {
    loading = true;
    error = null;
    try {
      const [p, s, a] = await Promise.all([
        getFleetPeers(),
        getFleetSnapshot(),
        getFleetAlerts(),
      ]);
      peers = p;
      snapshot = s;
      alerts = a;
    } catch (err) {
      error = String(err);
      console.error('[GhostOps] Fleet load failed:', err);
    } finally {
      loading = false;
    }
  }

  async function refreshFleet() {
    refreshing = true;
    try {
      const [p, s, a] = await Promise.all([
        getFleetPeers(),
        getFleetSnapshot(),
        getFleetAlerts(),
      ]);
      peers = p;
      snapshot = s;
      alerts = a;
    } catch (err) {
      console.error('[GhostOps] Fleet refresh failed:', err);
    } finally {
      refreshing = false;
    }
  }

  async function handleAddPeer() {
    if (!newPeerAddress.trim() || adding) return;
    addError = '';
    adding = true;
    try {
      await addFleetPeer(newPeerAddress.trim(), newPeerToken || null, newPeerTls);
      newPeerAddress = '';
      newPeerToken = '';
      newPeerTls = false;
      showAddPeer = false;
      await refreshFleet();
    } catch (err) {
      addError = String(err);
    } finally {
      adding = false;
    }
  }

  async function handleRemovePeer(peerId: string) {
    try {
      await removeFleetPeer(peerId);
      await refreshFleet();
    } catch (err) {
      console.error('[GhostOps] Remove peer failed:', err);
    }
  }

  async function handleTogglePeer(peerId: string, enabled: boolean) {
    try {
      await toggleFleetPeer(peerId, enabled);
      await refreshFleet();
    } catch (err) {
      console.error('[GhostOps] Toggle peer failed:', err);
    }
  }

  function healthColor(health: string): string {
    switch (health) {
      case 'Healthy': return 'var(--cyan)';
      case 'Warning': return 'var(--amber)';
      case 'Critical': return 'var(--red)';
      default: return 'var(--text-tertiary)';
    }
  }

  function statusDotStatus(status: PeerStatus): 'ok' | 'warning' | 'critical' | 'offline' {
    if (typeof status === 'object' && status !== null && 'Error' in status) {
      return 'critical';
    }
    switch (status) {
      case 'Online': return 'ok';
      case 'Connecting':
      case 'Discovered': return 'warning';
      case 'AuthFailed': return 'critical';
      default: return 'offline';
    }
  }

  function severityColor(severity: string): string {
    switch (severity) {
      case 'Emergency':
      case 'Critical': return 'var(--red)';
      case 'Warning': return 'var(--amber)';
      default: return 'var(--cyan)';
    }
  }

  function timeAgo(ts: string): string {
    const diff = Date.now() - new Date(ts).getTime();
    const mins = Math.floor(diff / 60000);
    if (mins < 1) return 'just now';
    if (mins < 60) return `${mins}m ago`;
    const hrs = Math.floor(mins / 60);
    if (hrs < 24) return `${hrs}h ago`;
    return `${Math.floor(hrs / 24)}d ago`;
  }
</script>

<div class="page-fleet">

  <!-- Header -->
  <div class="fleet-header animate-in" style="animation-delay: 0ms;">
    <div class="fleet-header-left">
      <h1 class="fleet-title">FLEET MESH</h1>
      <span class="fleet-subtitle">Multi-Endpoint Intelligence</span>
    </div>
    <div class="fleet-header-right">
      <span class="fleet-online-badge">
        <StatusDot status={onlineCount > 0 ? 'ok' : 'offline'} size={8} />
        {onlineCount}/{totalCount} Online
      </span>
      {#if refreshing}
        <span class="refreshing-indicator"></span>
      {/if}
    </div>
  </div>

  {#if loading}
    <div class="fleet-loading animate-in">
      <div class="loading-spinner"></div>
      <span>Scanning fleet...</span>
    </div>
  {:else if error}
    <div class="fleet-error animate-in">
      <span class="error-icon">!</span>
      <span>{error}</span>
      <button class="btn" onclick={loadFleet}>Retry</button>
    </div>
  {:else}

    <!-- Overview Bar -->
    <div class="glass-panel fleet-overview animate-in" style="animation-delay: 50ms;">
      <div class="overview-stat">
        <span class="overview-value">{totalCount}</span>
        <span class="overview-label">Peers</span>
      </div>
      <div class="overview-divider"></div>
      <div class="overview-stat">
        <span class="overview-value" style="color: var(--cyan)">{onlineCount}</span>
        <span class="overview-label">Online</span>
      </div>
      <div class="overview-divider"></div>
      <div class="overview-stat">
        <span class="overview-value" style="color: {totalAlerts > 0 ? 'var(--amber)' : 'var(--text-secondary)'}">{totalAlerts}</span>
        <span class="overview-label">Alerts</span>
      </div>
      <div class="overview-divider"></div>
      <div class="overview-stat">
        <span class="overview-value">{avgCpu}</span>
        <span class="overview-label">Avg CPU</span>
      </div>
    </div>

    <!-- Endpoint Cards Grid -->
    {#if snapshot && snapshot.endpoints.length > 0}
      <div class="endpoint-grid animate-in" style="animation-delay: 100ms;">
        {#each snapshot.endpoints as ep}
          <div
            class="glass-panel endpoint-card"
            style="border-left: 3px solid {healthColor(ep.health)}"
          >
            <div class="ep-header">
              <div class="ep-identity">
                <StatusDot status={statusDotStatus(ep.status)} size={8} pulse={ep.status === 'Online'} />
                <button class="ep-hostname" aria-expanded={selectedPeer === ep.peer_id}
                  onclick={() => selectedPeer = selectedPeer === ep.peer_id ? null : ep.peer_id}>
                  {ep.hostname} <span aria-hidden="true">{selectedPeer === ep.peer_id ? '▴' : '▾'}</span>
                </button>
              </div>
              <span class="ep-latency">{ep.latency_ms === null ? '—' : ep.latency_ms + 'ms'}</span>
            </div>

            <div class="ep-meta">
              <span>{ep.os_info}</span>
            </div>

            <div class="ep-metrics">
              <div class="metric-bar">
                <span class="metric-label">CPU</span>
                <div class="bar-track">
                  <div class="bar-fill" style="width: {Math.min(ep.cpu_usage_percent ?? 0, 100)}%; background: {(ep.cpu_usage_percent ?? 0) > 90 ? 'var(--red)' : (ep.cpu_usage_percent ?? 0) > 70 ? 'var(--amber)' : 'var(--cyan)'}"></div>
                </div>
                <span class="metric-value">{ep.cpu_usage_percent == null ? '—' : Math.round(ep.cpu_usage_percent) + '%'}</span>
              </div>
              <div class="metric-bar">
                <span class="metric-label">GPU</span>
                <div class="bar-track">
                  <div class="bar-fill" style="width: {Math.min(ep.gpu_usage_percent ?? 0, 100)}%; background: var(--violet)"></div>
                </div>
                <span class="metric-value">{ep.gpu_usage_percent == null ? '—' : Math.round(ep.gpu_usage_percent) + '%'}</span>
              </div>
              <div class="metric-bar">
                <span class="metric-label">MEM</span>
                <div class="bar-track">
                  <div class="bar-fill" style="width: {Math.min(ep.memory_usage_percent ?? 0, 100)}%; background: {(ep.memory_usage_percent ?? 0) > 90 ? 'var(--red)' : (ep.memory_usage_percent ?? 0) > 70 ? 'var(--amber)' : 'var(--magenta)'}"></div>
                </div>
                <span class="metric-value">{ep.memory_usage_percent == null ? '—' : Math.round(ep.memory_usage_percent) + '%'}</span>
              </div>
              <div class="metric-bar">
                <span class="metric-label">DSK</span>
                <div class="bar-track">
                  <div class="bar-fill" style="width: {Math.min(ep.disk_usage_percent ?? 0, 100)}%; background: var(--blue)"></div>
                </div>
                <span class="metric-value">{ep.disk_usage_percent == null ? '—' : Math.round(ep.disk_usage_percent) + '%'}</span>
              </div>
            </div>

            <div class="ep-footer">
              <span class="ep-temp">{ep.cpu_temp_celsius != null ? `${ep.cpu_temp_celsius}°C` : '—'}</span>
              <span class="ep-alerts" style="color: {ep.active_alerts > 0 ? 'var(--amber)' : 'var(--text-tertiary)'}">
                {ep.active_alerts} alert{ep.active_alerts !== 1 ? 's' : ''}
              </span>
              <span class="ep-health" style="color: {healthColor(ep.health)}">{ep.health}</span>
            </div>
            {#if selectedPeer === ep.peer_id}
              <div class="ep-details">
                <span>{formatPeerStatus(ep.status)}</span>
                <span>GPU {ep.gpu_temp_celsius == null ? '—' : ep.gpu_temp_celsius + '°C'}</span>
                <span>Updated {ep.last_updated ? timeAgo(ep.last_updated) : '—'}</span>
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {:else if peers.length === 0}
      <div class="glass-panel empty-state animate-in" style="animation-delay: 100ms;">
        <div class="empty-icon">
          <svg width="64" height="64" viewBox="0 0 80 80" fill="none">
            <circle cx="40" cy="40" r="36" stroke="var(--cyan)" stroke-width="2" stroke-dasharray="6 4" opacity="0.3"/>
            <circle cx="40" cy="20" r="6" fill="var(--cyan)" opacity="0.4"/>
            <circle cx="22" cy="52" r="6" fill="var(--violet)" opacity="0.4"/>
            <circle cx="58" cy="52" r="6" fill="var(--magenta)" opacity="0.4"/>
            <line x1="40" y1="26" x2="24" y2="48" stroke="var(--glass-border)" stroke-width="1.5"/>
            <line x1="40" y1="26" x2="56" y2="48" stroke="var(--glass-border)" stroke-width="1.5"/>
            <line x1="28" y1="52" x2="52" y2="52" stroke="var(--glass-border)" stroke-width="1.5"/>
          </svg>
        </div>
        <p class="empty-title">No Fleet Peers</p>
        <p class="empty-desc">Add peers manually or enable mDNS discovery to automatically find GhostOps instances on your network.</p>
        <button class="btn btn-primary" onclick={() => showAddPeer = true}>+ Add Peer</button>
      </div>
    {:else}
      <div class="glass-panel empty-state animate-in" style="animation-delay: 100ms;">
        <p class="empty-title">No snapshots available</p>
        <p class="empty-desc">Peers are configured but no fleet snapshot data is available yet. The health check loop will populate data shortly.</p>
      </div>
    {/if}

    <!-- Fleet Alert Feed -->
    {#if alerts.length > 0}
      <div class="glass-panel fleet-alerts animate-in" style="animation-delay: 150ms;">
        <h3 class="section-title">Fleet Alerts</h3>
        <div class="alert-list">
          {#each alerts.slice(0, 20) as fa}
            <div class="alert-row">
              <span class="alert-severity" style="color: {severityColor(fa.alert.severity)}">{fa.alert.severity === 'Critical' || fa.alert.severity === 'Emergency' ? '!!!' : '!'}</span>
              <span class="alert-peer">{fa.source_hostname}</span>
              <span class="alert-msg">{fa.alert.message}</span>
              <span class="alert-time">{timeAgo(fa.alert.timestamp)}</span>
            </div>
          {/each}
        </div>
      </div>
    {/if}

    <!-- Actions Bar -->
    <div class="fleet-actions animate-in" style="animation-delay: 200ms;">
      <button class="btn btn-primary" onclick={() => showAddPeer = true}>+ Add Peer</button>
      <button class="btn" onclick={refreshFleet} disabled={refreshing}>
        {#if refreshing}Refreshing...{:else}Refresh All{/if}
      </button>
    </div>

    <!-- Peer List (Management) -->
    {#if peers.length > 0}
      <div class="glass-panel peer-list animate-in" style="animation-delay: 250ms;">
        <h3 class="section-title">Peer Management</h3>
        <div class="peer-table">
          {#each peers as peer}
            <div class="peer-row">
              <div class="peer-row-main">
                <StatusDot status={statusDotStatus(peer.status)} size={8} />
                <span class="peer-host">{peer.hostname}</span>
                <span class="peer-addr">{peer.address}</span>
                <span class="tag tag-sm {peer.discovery_method === 'Mdns' ? 'tag-cyan' : 'tag-violet'}">{peer.discovery_method}</span>
                <span class="peer-status">{formatPeerStatus(peer.status)}</span>
              </div>
              <div class="peer-row-actions">
                <button type="button"
                  class="form-toggle"
                  class:active={peer.enabled}
                  onclick={() => handleTogglePeer(peer.peer_id, !peer.enabled)}
                  role="switch"
                  aria-checked={peer.enabled}
                  title={peer.enabled ? 'Disable peer' : 'Enable peer'}
                ></button>
                <button class="btn btn-sm btn-danger" onclick={() => handleRemovePeer(peer.peer_id)}>Remove</button>
              </div>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  {/if}
</div>

<!-- Add Peer Modal -->
{#if showAddPeer}
  <dialog class="modal modal-sm" use:modal={closeAddPeer} aria-labelledby="add-fleet-peer-title">
    <div class="modal-header">
      <span id="add-fleet-peer-title" class="modal-title">Add Fleet Peer</span>
    </div>
    <form onsubmit={(e) => { e.preventDefault(); handleAddPeer(); }}>
      <div class="modal-body">
        <div class="form-group">
          <label class="form-label" for="peer-addr">Address</label>
          <input
            id="peer-addr"
            type="text"
            class="form-input"
            placeholder="192.168.1.50:7700"
            bind:value={newPeerAddress}
          />
        </div>
        <div class="form-group">
          <label class="form-label" for="peer-token">Auth Token (optional)</label>
          <input
            id="peer-token"
            type="password"
            class="form-input"
            placeholder="Bearer token"
            bind:value={newPeerToken}
          />
        </div>
        <div class="form-group form-toggle-row">
          <span class="form-label">Use TLS</span>
          <button type="button"
            class="form-toggle"
            class:active={newPeerTls}
            onclick={() => newPeerTls = !newPeerTls}
            role="switch"
            aria-label="Use TLS"
            aria-checked={newPeerTls}
          ></button>
        </div>
      </div>
      {#if addError}<div role="alert" class="fleet-error">{addError}</div>{/if}
      <div class="modal-footer">
        <button type="button" class="btn" onclick={closeAddPeer} disabled={adding}>Cancel</button>
        <button class="btn btn-primary" type="submit" disabled={adding || !newPeerAddress.trim()}>
          {#if adding}Adding...{:else}Add Peer{/if}
        </button>
      </div>
    </form>
  </dialog>
{/if}

<style>
  .page-fleet {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding-bottom: var(--space-8);
  }

  /* Header */
  .fleet-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-bottom: var(--space-4);
    border-bottom: 1px solid var(--border-subtle);
  }

  .fleet-header-left {
    display: flex;
    align-items: baseline;
    gap: var(--space-3);
  }

  .fleet-title {
    font-family: var(--font-display);
    font-size: var(--text-xl);
    font-weight: 800;
    letter-spacing: 0.15em;
    background: var(--gradient-neon);
    -webkit-background-clip: text;
    -webkit-text-fill-color: transparent;
    background-clip: text;
  }

  .fleet-subtitle {
    font-size: var(--text-sm);
    color: var(--text-tertiary);
  }

  .fleet-header-right {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .fleet-online-badge {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--text-secondary);
  }

  .refreshing-indicator {
    width: 14px;
    height: 14px;
    border: 2px solid var(--border-subtle);
    border-top-color: var(--cyan);
    border-radius: 50%;
    animation: spin 800ms linear infinite;
  }

  /* Overview Bar */
  .fleet-overview {
    display: flex;
    align-items: center;
    justify-content: space-around;
    padding: var(--space-4) var(--space-6);
  }

  .overview-stat {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
  }

  .overview-value {
    font-family: var(--font-mono);
    font-size: var(--text-2xl);
    font-weight: 700;
    color: var(--text-primary);
  }

  .overview-label {
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .overview-divider {
    width: 1px;
    height: 40px;
    background: var(--border-subtle);
  }

  /* Endpoint Grid */
  .endpoint-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
    gap: var(--space-4);
  }

  .endpoint-card {
    position: relative;
    padding: var(--space-4);
    cursor: pointer;
    transition: all var(--duration-fast) var(--ease-smooth);
  }

  .endpoint-card:hover {
    border-color: rgba(131, 238, 213, 0.2);
    transform: translateY(-1px);
  }

  .ep-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: var(--space-2);
  }

  .ep-identity {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .ep-hostname {
    border: 0;
    background: none;
    cursor: pointer;
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    font-weight: 700;
    color: var(--text-primary);
    text-transform: uppercase;
  }

  .ep-hostname::after {
    content: '';
    position: absolute;
    inset: 0;
  }

  .ep-details {
    margin-top: var(--space-3);
    display: flex;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--space-2);
    color: var(--text-secondary);
    font-size: var(--text-xs);
  }

  .ep-latency {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  .ep-meta {
    display: flex;
    gap: var(--space-3);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    margin-bottom: var(--space-3);
  }

  .ep-metrics {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
  }

  .metric-bar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .metric-label {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-tertiary);
    width: 28px;
    flex-shrink: 0;
  }

  .bar-track {
    flex: 1;
    height: 6px;
    background: rgba(255, 255, 255, 0.05);
    border-radius: 3px;
    overflow: hidden;
  }

  .bar-fill {
    height: 100%;
    border-radius: 3px;
    transition: width var(--duration-normal) var(--ease-smooth);
  }

  .metric-value {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-secondary);
    width: 36px;
    text-align: right;
    flex-shrink: 0;
  }

  .ep-footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: var(--text-xs);
    padding-top: var(--space-2);
    border-top: 1px solid var(--border-subtle);
  }

  .ep-temp, .ep-alerts, .ep-health {
    font-family: var(--font-mono);
  }

  /* Empty State */
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: var(--space-8) var(--space-6);
    text-align: center;
  }

  .empty-icon {
    margin-bottom: var(--space-4);
    animation: orbFloat 12s ease-in-out infinite;
  }

  .empty-title {
    font-family: var(--font-display);
    font-size: var(--text-lg);
    font-weight: 700;
    color: var(--text-primary);
    margin-bottom: var(--space-2);
  }

  .empty-desc {
    font-size: var(--text-sm);
    color: var(--text-tertiary);
    max-width: 400px;
    line-height: 1.6;
    margin-bottom: var(--space-4);
  }

  /* Fleet Alerts */
  .fleet-alerts {
    padding: var(--space-4);
  }

  .section-title {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.1em;
    margin-bottom: var(--space-3);
  }

  .alert-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .alert-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    background: rgba(255, 255, 255, 0.02);
    border-radius: var(--radius-sm);
    font-size: var(--text-sm);
  }

  .alert-severity {
    font-weight: 700;
    font-family: var(--font-mono);
    flex-shrink: 0;
  }

  .alert-peer {
    font-family: var(--font-mono);
    font-weight: 600;
    color: var(--text-primary);
    flex-shrink: 0;
    min-width: 120px;
  }

  .alert-msg {
    color: var(--text-secondary);
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .alert-time {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    flex-shrink: 0;
  }

  /* Actions */
  .fleet-actions {
    display: flex;
    gap: var(--space-2);
  }

  /* Peer Management List */
  .peer-list {
    padding: var(--space-4);
  }

  .peer-table {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .peer-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--space-3);
    background: rgba(255, 255, 255, 0.02);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
  }

  .peer-row-main {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .peer-host {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-primary);
  }

  .peer-addr {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  .peer-status {
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  .peer-row-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .tag-sm {
    font-size: 10px;
    padding: 1px 6px;
  }

  /* Loading/Error */
  .fleet-loading {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    padding: var(--space-12);
    color: var(--text-tertiary);
    font-size: var(--text-sm);
  }

  .loading-spinner {
    width: 20px;
    height: 20px;
    border: 2px solid var(--border-subtle);
    border-top-color: var(--cyan);
    border-radius: 50%;
    animation: spin 800ms linear infinite;
  }

  .fleet-error {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    background: rgba(239, 68, 68, 0.08);
    border: 1px solid rgba(239, 68, 68, 0.2);
    border-radius: var(--radius-lg);
    font-size: var(--text-sm);
    color: var(--red);
  }

  .error-icon {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: rgba(239, 68, 68, 0.15);
    color: var(--red);
    display: flex;
    align-items: center;
    justify-content: center;
    font-weight: 700;
    font-size: var(--text-xs);
    flex-shrink: 0;
  }

  /* Form elements for modal */
  .form-group {
    margin-bottom: var(--space-3);
  }

  .form-label {
    display: block;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-primary);
    margin-bottom: var(--space-1);
  }

  .form-input {
    width: 100%;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-default);
    background: var(--glass-bg);
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: 13px;
    outline: none;
    transition: border-color var(--duration-fast) var(--ease-smooth);
    box-sizing: border-box;
  }

  .form-input:focus {
    border-color: var(--cyan);
    box-shadow: 0 0 0 3px rgba(131, 238, 213, 0.1);
  }

  .form-toggle-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }
</style>
