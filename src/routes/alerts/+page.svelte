<script lang="ts">
  import AlertRuleRow from '$components/AlertRuleRow.svelte';
  import AlertRuleEditor from '$components/AlertRuleEditor.svelte';
  import AlertHistoryRow from '$components/AlertHistoryRow.svelte';
  import StatusDot from '$components/StatusDot.svelte';
  import {
    alertRules, activeAlerts, alertHistory, alertsLoading, alertError, alertCount, enabledRuleCount,
    loadAlertRules, loadActiveAlerts, loadAlertHistory,
    addRule, removeRule, toggleRule, acknowledgeAlert
  } from '$stores/alerts';
  import type { AlertRule, Alert } from '$types/ghost';

  // ── State ──────────────────────────────────────────────────────────
  let showEditor = $state(false);
  let editorVisible = $state(false);       // drives the slide-open transition
  let editingRuleId: string | null = $state(null);
  let editingRule: AlertRule | null = $state(null);

  // Animation state: track which alerts are being acknowledged
  let acknowledgingIds: Set<string> = $state(new Set());
  let ackAllStaggering = $state(false);

  // Animation state: track which rules are being deleted (collapsing)
  let deletingRuleIds: Set<string> = $state(new Set());

  // History filters
  type HistoryRange = { label: string; hours: number };
  const historyRanges: HistoryRange[] = [
    { label: '1H', hours: 1 },
    { label: '6H', hours: 6 },
    { label: '24H', hours: 24 },
    { label: '7D', hours: 168 }
  ];
  let selectedRange = $state(24);
  let historySeverityFilter: 'all' | 'Emergency' | 'Critical' | 'Warning' | 'Info' = $state('all');

  // ── Lifecycle: load data + polling ─────────────────────────────────
  $effect(() => {
    loadAlertRules();
    loadActiveAlerts();
    loadAlertHistory(24);

    const interval = setInterval(() => {
      loadActiveAlerts();
    }, 5000);

    return () => clearInterval(interval);
  });

  // ── Derived: Active (unacknowledged) alerts ────────────────────────
  const severityOrder: Record<string, number> = { Emergency: 0, Critical: 1, Warning: 2, Info: 3 };

  const unacknowledgedAlerts = $derived(
    [...$activeAlerts]
      .filter((a: Alert) => !a.acknowledged)
      .sort((a: Alert, b: Alert) => {
        const sevDiff = (severityOrder[a.severity] ?? 9) - (severityOrder[b.severity] ?? 9);
        if (sevDiff !== 0) return sevDiff;
        return new Date(b.timestamp).getTime() - new Date(a.timestamp).getTime();
      })
  );

  const unacknowledgedCount = $derived(unacknowledgedAlerts.length);

  // ── Derived: Rules summary ─────────────────────────────────────────
  const rulesCount = $derived($alertRules.length);
  const enabledCount = $derived($enabledRuleCount);

  // ── Derived: Filtered alert history ────────────────────────────────
  const filteredHistory = $derived(
    historySeverityFilter === 'all'
      ? $alertHistory
      : $alertHistory.filter((a: Alert) => a.severity === historySeverityFilter)
  );

  // ── Helpers ────────────────────────────────────────────────────────
  function formatTimestamp(iso: string): string {
    try {
      const d = new Date(iso);
      return d.toLocaleTimeString('en-US', {
        hour12: false,
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit'
      });
    } catch {
      return iso;
    }
  }

  function severityDotStatus(sev: string): 'critical' | 'warning' | 'ok' {
    if (sev === 'Emergency' || sev === 'Critical') return 'critical';
    if (sev === 'Warning') return 'warning';
    return 'ok';
  }

  function severityTagClass(sev: string): string {
    if (sev === 'Emergency' || sev === 'Critical') return 'tag-red';
    if (sev === 'Warning') return 'tag-amber';
    return 'tag-cyan';
  }

  // ── Animation helpers ─────────────────────────────────────────────
  function ackStaggerDelay(index: number): string {
    return ackAllStaggering ? `animation-delay: ${index * 50}ms;` : '';
  }

  // ── Actions: Active alerts ─────────────────────────────────────────
  async function handleAck(id: string) {
    // Add to acknowledging set to trigger fade + check animation
    acknowledgingIds = new Set([...acknowledgingIds, id]);
    // Wait for the 300ms CSS transition to complete, then actually acknowledge
    await new Promise((r) => setTimeout(r, 320));
    await acknowledgeAlert(id);
    // Clean up (the alert will be removed from unacknowledgedAlerts by the store)
    const next = new Set(acknowledgingIds);
    next.delete(id);
    acknowledgingIds = next;
  }

  async function handleAckAll() {
    ackAllStaggering = true;
    // Snapshot current alerts so stagger indices are stable
    const snapshot = [...unacknowledgedAlerts];
    // Mark all as acknowledging with stagger
    acknowledgingIds = new Set(snapshot.map((a) => a.id));
    // Wait for the longest stagger to finish: 300ms base + 50ms * (count-1)
    const totalDelay = 300 + snapshot.length * 50;
    await new Promise((r) => setTimeout(r, totalDelay));
    // Now actually acknowledge all
    for (const alert of snapshot) {
      await acknowledgeAlert(alert.id);
    }
    acknowledgingIds = new Set();
    ackAllStaggering = false;
  }

  // ── Actions: Rules ─────────────────────────────────────────────────
  function openCreateEditor() {
    editingRuleId = null;
    editingRule = null;
    showEditor = true;
    // Trigger slide-open on next frame so the wrapper starts at max-height: 0
    requestAnimationFrame(() => {
      editorVisible = true;
    });
  }

  function openEditEditor(rule: AlertRule) {
    editingRuleId = rule.id;
    editingRule = rule;
    showEditor = true;
    requestAnimationFrame(() => {
      editorVisible = true;
    });
  }

  function closeEditor() {
    // Slide closed first, then remove from DOM
    editorVisible = false;
    setTimeout(() => {
      showEditor = false;
      editingRuleId = null;
      editingRule = null;
    }, 300);
  }

  async function handleEditorSave(data: {
    name: string;
    sensorCategory: string;
    condition: string;
    threshold: number;
    severity: string;
    cooldownSecs: number;
  }) {
    const previousRuleId = editingRuleId;
    await addRule(data.name, data.sensorCategory, data.condition, data.threshold, data.severity, data.cooldownSecs);
    if (previousRuleId) {
      await removeRule(previousRuleId);
      await loadAlertRules();
    }
    closeEditor();
  }

  async function handleRuleToggle(ruleId: string, enabled: boolean) {
    await toggleRule(ruleId, enabled);
  }

  async function handleRuleDelete(ruleId: string) {
    // Trigger collapse animation
    deletingRuleIds = new Set([...deletingRuleIds, ruleId]);
    // Wait for the 300ms collapse animation
    await new Promise((r) => setTimeout(r, 320));
    await removeRule(ruleId);
    // Clean up
    const next = new Set(deletingRuleIds);
    next.delete(ruleId);
    deletingRuleIds = next;
  }

  function handleRuleEdit(rule: AlertRule) {
    openEditEditor(rule);
  }

  // ── Actions: History ───────────────────────────────────────────────
  function selectHistoryRange(hours: number) {
    selectedRange = hours;
    loadAlertHistory(hours);
  }
</script>

<div class="page-alerts">

  <!-- ── Header ──────────────────────────────────────────────────── -->
  <div class="alerts-header animate-in" style="animation-delay: 0ms;">
    <div>
      <h2 class="view-title">ALERTS</h2>
      <p class="view-subtitle">
        {rulesCount} rules configured, {unacknowledgedCount} pending alerts
      </p>
    </div>
    <div class="header-actions">
      <button class="btn btn-primary" onclick={openCreateEditor}>
        + NEW RULE
      </button>
    </div>
  </div>

  <!-- ── Error Banner ────────────────────────────────────────────── -->
  {#if $alertError}
    <div class="error-banner animate-in" style="animation-delay: 40ms;">
      <span class="error-text">{$alertError}</span>
    </div>
  {/if}

  <!-- ── Active Alerts Panel (Section 10.3) ──────────────────────── -->
  <div class="glass-panel animate-in" style="animation-delay: 80ms;">
    <div class="panel-header">
      <span class="panel-title">
        Active Alerts
        <span class="count-badge">{unacknowledgedCount}</span>
      </span>
      <div class="panel-actions">
        {#if unacknowledgedCount > 0}
          <button class="btn btn-danger ack-all-btn" onclick={handleAckAll}>
            ACK ALL
          </button>
        {/if}
      </div>
    </div>
    <div class="panel-body active-alerts-wrap">
      {#if unacknowledgedAlerts.length > 0}
        {#each unacknowledgedAlerts as alert, i (alert.id)}
          <div
            class="alert-item animate-in"
            class:acknowledged={acknowledgingIds.has(alert.id) && !ackAllStaggering}
            class:ack-stagger={acknowledgingIds.has(alert.id) && ackAllStaggering}
            style="animation-delay: {120 + i * 50}ms; {acknowledgingIds.has(alert.id) && ackAllStaggering ? ackStaggerDelay(i) : ''}"
          >
            <div class="alert-item-severity">
              <StatusDot status={severityDotStatus(alert.severity)} size={10} pulse={true} />
              <span class="tag {severityTagClass(alert.severity)}">{alert.severity}</span>
            </div>
            <span class="alert-item-time">{formatTimestamp(alert.timestamp)}</span>
            <span class="alert-item-message">{alert.message}</span>
            <div class="alert-item-actions">
              {#if acknowledgingIds.has(alert.id)}
                <span class="ack-check-icon">&#10003;</span>
              {:else}
                <button class="btn ack-btn" onclick={() => handleAck(alert.id)}>
                  ACK
                </button>
              {/if}
            </div>
          </div>
        {/each}
      {:else}
        <div class="empty-state">
          <span class="empty-icon">--</span>
          <span class="empty-text">No unacknowledged alerts</span>
        </div>
      {/if}
    </div>
  </div>

  <!-- ── Alert Rules Panel ───────────────────────────────────────── -->
  <div class="glass-panel animate-in" style="animation-delay: 160ms;">
    <div class="panel-header">
      <span class="panel-title">
        Alert Rules
        <span class="count-badge">{rulesCount} rules, {enabledCount} enabled</span>
      </span>
    </div>
    <div class="panel-body rules-wrap">

      <!-- Inline editor for create / edit (shows at top of rules, slides open) -->
      {#if showEditor}
        <div class="rule-editor-wrapper" class:editor-open={editorVisible}>
          <div class="editor-slot">
            {#key editingRule?.id ?? 'new'}
              <AlertRuleEditor
                rule={editingRule}
                onSave={handleEditorSave}
                onCancel={closeEditor}
              />
            {/key}
          </div>
        </div>
      {/if}

      {#if $alertRules.length > 0}
        {#each $alertRules as rule, i (rule.id)}
          <div
            class="rule-row-wrapper animate-in"
            class:deleting={deletingRuleIds.has(rule.id)}
            style="animation-delay: {200 + i * 40}ms;"
          >
            <!-- If we are editing this specific rule, show inline editor instead -->
            {#if editingRuleId === rule.id && showEditor}
              <!-- Editor is already shown at top; skip inline duplicate -->
            {:else}
              <AlertRuleRow
                {rule}
                onToggle={handleRuleToggle}
                onDelete={handleRuleDelete}
                onEdit={handleRuleEdit}
              />
            {/if}
          </div>
        {/each}
      {:else if !showEditor}
        <div class="empty-state">
          <span class="empty-icon">--</span>
          <span class="empty-text">No alert rules configured</span>
        </div>
      {/if}
    </div>
  </div>

  <!-- ── Alert History Panel ─────────────────────────────────────── -->
  <div class="glass-panel animate-in" style="animation-delay: 240ms;">
    <div class="panel-header">
      <span class="panel-title">
        Alert History
        {#if $alertsLoading}
          <span class="loading-indicator">...</span>
        {/if}
      </span>
      <div class="panel-actions" style="gap: var(--space-3);">
        <!-- Time range selector -->
        <div class="segmented-control">
          {#each historyRanges as range}
            <button
              class="segmented-btn"
              class:active={selectedRange === range.hours}
              onclick={() => selectHistoryRange(range.hours)}
            >
              {range.label}
            </button>
          {/each}
        </div>

        <!-- Severity filter -->
        <div class="segmented-control">
          <button class="segmented-btn" class:active={historySeverityFilter === 'all'} onclick={() => historySeverityFilter = 'all'}>ALL</button>
          <button class="segmented-btn" class:active={historySeverityFilter === 'Emergency'} onclick={() => historySeverityFilter = 'Emergency'}>EMERGENCY</button>
          <button class="segmented-btn" class:active={historySeverityFilter === 'Critical'} onclick={() => historySeverityFilter = 'Critical'}>CRITICAL</button>
          <button class="segmented-btn" class:active={historySeverityFilter === 'Warning'} onclick={() => historySeverityFilter = 'Warning'}>WARNING</button>
          <button class="segmented-btn" class:active={historySeverityFilter === 'Info'} onclick={() => historySeverityFilter = 'Info'}>INFO</button>
        </div>
      </div>
    </div>
    <div class="panel-body history-wrap">
      {#if filteredHistory.length > 0}
        <div class="history-table" role="table">
          {#each filteredHistory as alert, i (alert.id)}
            <div class="animate-in" style="animation-delay: {280 + i * 30}ms;">
              <AlertHistoryRow {alert} onAcknowledge={handleAck} />
            </div>
          {/each}
        </div>
      {:else}
        <div class="empty-state">
          <span class="empty-icon">--</span>
          <span class="empty-text">No alerts match the current filter</span>
        </div>
      {/if}
    </div>
  </div>

</div>

<style>
  /* ── Page Layout ───────────────────────────────────────────────── */
  .page-alerts {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    position: relative;
    z-index: 1;
  }

  /* ── Header ────────────────────────────────────────────────────── */
  .alerts-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .view-title {
    font-family: var(--font-display);
    font-size: var(--text-xl);
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    background: var(--gradient-neon);
    -webkit-background-clip: text;
    -webkit-text-fill-color: transparent;
    background-clip: text;
  }

  .view-subtitle {
    font-size: var(--text-sm);
    color: var(--text-secondary);
    margin-top: var(--space-1);
  }

  .header-actions {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  /* ── Error Banner ──────────────────────────────────────────────── */
  .error-banner {
    padding: var(--space-3) var(--space-4);
    background: rgba(239, 68, 68, 0.1);
    border: 1px solid var(--red);
    border-radius: var(--radius-md);
  }

  .error-text {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--red);
  }

  /* ── Active Alerts ─────────────────────────────────────────────── */
  .active-alerts-wrap {
    max-height: 400px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .alert-item {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    transition: all var(--duration-fast) var(--ease-smooth);
  }

  .alert-item:hover {
    background: rgba(255, 255, 255, 0.04);
    border-color: rgba(255, 255, 255, 0.1);
  }

  .alert-item-severity {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-shrink: 0;
    min-width: 100px;
  }

  .alert-item-time {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    flex-shrink: 0;
    min-width: 70px;
  }

  .alert-item-message {
    flex: 1;
    font-size: var(--text-sm);
    color: var(--text-primary);
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .alert-item-actions {
    flex-shrink: 0;
  }

  .ack-btn {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    font-weight: 700;
    letter-spacing: 0.05em;
    padding: 4px 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-default);
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
    transition: all var(--duration-fast) var(--ease-smooth);
  }

  .ack-btn:hover {
    border-color: var(--cyan);
    color: var(--cyan);
    background: rgba(131, 238, 213, 0.08);
  }

  .ack-btn:active {
    transform: scale(0.95);
  }

  .ack-all-btn {
    font-size: var(--text-xs);
    padding: 4px 14px;
    letter-spacing: 0.05em;
  }

  /* ── Rules Panel ───────────────────────────────────────────────── */
  .rules-wrap {
    display: flex;
    flex-direction: column;
    gap: 0;
  }

  .editor-slot {
    margin-bottom: var(--space-4);
  }

  /* ── History Panel ─────────────────────────────────────────────── */
  .history-wrap {
    max-height: 500px;
    overflow-y: auto;
  }

  .history-table {
    display: flex;
    flex-direction: column;
  }

  .loading-indicator {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--cyan);
    margin-left: var(--space-2);
    animation: pulse-loading 1s ease-in-out infinite;
  }

  /* ── Empty States ──────────────────────────────────────────────── */
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: var(--space-8) var(--space-4);
    gap: var(--space-2);
  }

  .empty-icon {
    font-family: var(--font-mono);
    font-size: var(--text-2xl);
    color: var(--text-tertiary);
    opacity: 0.3;
  }

  .empty-text {
    font-size: var(--text-sm);
    color: var(--text-tertiary);
  }

  /* ── ACK Check Icon ───────────────────────────────────────────── */
  .ack-check-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: var(--text-md);
    color: var(--cyan);
    animation: checkPop 300ms ease-out forwards;
    font-weight: 700;
    width: 28px;
    height: 28px;
  }

  /* ── ACK Single Alert: fade to half opacity ─────────────────── */
  .alert-item.acknowledged {
    opacity: 0.5;
    transition: opacity 300ms ease-out;
  }

  /* ── ACK ALL Stagger: each alert fades with a per-item delay ── */
  .alert-item.ack-stagger {
    animation: ackFade 300ms ease-out forwards;
  }

  /* ── Rule Editor Slide-Open ─────────────────────────────────── */
  .rule-editor-wrapper {
    overflow: hidden;
    max-height: 0;
    transition: max-height 300ms ease-out;
  }

  .rule-editor-wrapper.editor-open {
    max-height: 600px; /* generous upper bound for form height */
  }

  /* ── Rule Row Delete Collapse ───────────────────────────────── */
  .rule-row-wrapper {
    overflow: hidden;
  }

  .rule-row-wrapper.deleting {
    animation: collapseUp 300ms ease-out forwards;
  }

  /* ── Animations ────────────────────────────────────────────────── */
  @keyframes pulse-loading {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.3; }
  }

  @keyframes checkPop {
    0% {
      opacity: 0;
      transform: scale(0.3);
    }
    60% {
      opacity: 1;
      transform: scale(1.15);
    }
    100% {
      opacity: 1;
      transform: scale(1);
    }
  }

  @keyframes ackFade {
    0% {
      opacity: 1;
    }
    100% {
      opacity: 0.5;
    }
  }

  @keyframes collapseUp {
    0% {
      max-height: 120px;
      opacity: 1;
      margin-bottom: var(--space-2);
    }
    100% {
      max-height: 0;
      opacity: 0;
      margin-bottom: 0;
      padding-top: 0;
      padding-bottom: 0;
    }
  }
</style>
