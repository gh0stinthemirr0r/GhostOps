<script lang="ts">
  import type { Alert } from '$types/ghost';

  interface Props {
    alert: Alert;
    onAcknowledge?: (id: string) => void;
  }

  let {
    alert,
    onAcknowledge
  }: Props = $props();

  const severityColor = $derived(
    alert.severity === 'Critical' || alert.severity === 'Emergency' ? 'var(--red)' :
    alert.severity === 'Warning' ? 'var(--amber)' :
    'var(--cyan)'
  );

  const severityBg = $derived(
    alert.severity === 'Critical' || alert.severity === 'Emergency' ? 'rgba(239, 68, 68, 0.1)' :
    alert.severity === 'Warning' ? 'rgba(245, 158, 11, 0.1)' :
    'rgba(131, 238, 213, 0.1)'
  );

  const timestamp = $derived.by(() => {
    try {
      const d = new Date(alert.timestamp);
      return d.toLocaleTimeString('en-US', { hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit' });
    } catch {
      return alert.timestamp;
    }
  });
</script>

<div class="alert-history-row" role="row">
  <span class="alert-time">{timestamp}</span>

  <span class="alert-severity" style="--sev-color: {severityColor}; --sev-bg: {severityBg};">
    <span class="severity-dot" style="background: {severityColor};"></span>
    {alert.severity.toUpperCase()}
  </span>

  <span class="alert-message">{alert.message}</span>

  <span class="alert-ack">
    {#if alert.acknowledged}
      <span class="ack-badge acknowledged">
        <svg width="12" height="12" viewBox="0 0 12 12" fill="none">
          <path d="M2.5 6L5 8.5L9.5 3.5" stroke="var(--green)" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
        </svg>
        ACK
      </span>
    {:else if onAcknowledge}
      <button
        class="ack-btn"
        onclick={() => onAcknowledge(alert.id)}
        aria-label="Acknowledge alert {alert.rule_name}"
      >
        ACK
      </button>
    {:else}
      <span class="ack-badge unacknowledged">UNACK</span>
    {/if}
  </span>
</div>

<style>
  .alert-history-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 8px var(--space-4);
    border-bottom: 1px solid var(--border-subtle);
    transition: background var(--duration-fast) var(--ease-smooth);
  }

  .alert-history-row:hover {
    background: rgba(255, 255, 255, 0.02);
  }

  .alert-time {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-tertiary);
    flex-shrink: 0;
    min-width: 70px;
  }

  .alert-severity {
    display: flex;
    align-items: center;
    gap: 6px;
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.05em;
    color: var(--sev-color);
    background: var(--sev-bg);
    padding: 2px 10px;
    border-radius: var(--radius-full);
    flex-shrink: 0;
    min-width: 90px;
  }

  .severity-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .alert-message {
    flex: 1;
    font-size: 13px;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .alert-ack {
    flex-shrink: 0;
    min-width: 60px;
    display: flex;
    justify-content: flex-end;
  }

  .ack-badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: var(--radius-full);
    letter-spacing: 0.05em;
  }

  .ack-badge.acknowledged {
    background: rgba(16, 185, 129, 0.1);
    color: var(--green);
  }

  .ack-badge.unacknowledged {
    background: rgba(255, 255, 255, 0.04);
    color: var(--text-tertiary);
  }

  .ack-btn {
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.05em;
    padding: 3px 10px;
    border-radius: var(--radius-full);
    border: 1px solid var(--border-default);
    background: var(--glass-bg);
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
</style>
