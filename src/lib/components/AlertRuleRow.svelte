<script lang="ts">
  import type { AlertRule } from '$types/ghost';

  interface Props {
    rule: AlertRule;
    onToggle: (ruleId: string, enabled: boolean) => void;
    onDelete: (ruleId: string) => void;
    onEdit: (rule: AlertRule) => void;
  }

  let { rule, onToggle, onDelete, onEdit }: Props = $props();

  let confirmingDelete = $state(false);

  const severityColor = $derived(
    rule.severity === 'Critical' || rule.severity === 'Emergency' ? 'var(--red)' :
    rule.severity === 'Warning' ? 'var(--amber)' :
    'var(--cyan)'
  );

  const severityClass = $derived(
    rule.severity === 'Critical' || rule.severity === 'Emergency' ? 'tag-red' :
    rule.severity === 'Warning' ? 'tag-amber' :
    'tag-cyan'
  );

  const conditionSymbol = $derived.by(() => {
    const map: Record<string, string> = {
      GreaterThan: '>',
      LessThan: '<',
      EqualTo: '=',
      GreaterThanOrEqual: '\u2265',
      LessThanOrEqual: '\u2264'
    };
    return map[rule.condition] ?? rule.condition;
  });

  const formulaDisplay = $derived(
    `${rule.sensor_category} ${conditionSymbol} ${rule.threshold}`
  );

  function handleToggle() {
    onToggle(rule.id, !rule.enabled);
  }

  function handleEdit() {
    onEdit(rule);
  }

  function handleDeleteClick() {
    if (confirmingDelete) {
      onDelete(rule.id);
      confirmingDelete = false;
    } else {
      confirmingDelete = true;
      // Auto-cancel confirmation after 3 seconds
      setTimeout(() => {
        confirmingDelete = false;
      }, 3000);
    }
  }

  function cancelDelete() {
    confirmingDelete = false;
  }
</script>

<div class="rule-row" class:disabled={!rule.enabled}>
  <div class="rule-main">
    <!-- Toggle -->
    <button
      class="toggle-switch"
      class:active={rule.enabled}
      onclick={handleToggle}
      aria-label="Toggle rule {rule.name}"
      role="switch"
      aria-checked={rule.enabled}
    >
      <span class="toggle-knob"></span>
    </button>

    <!-- Rule Info -->
    <div class="rule-info">
      <div class="rule-top">
        <span class="rule-name">{rule.name}</span>
        <span class="rule-formula">{formulaDisplay}</span>
        <span class="tag {severityClass}">
          <span class="severity-dot" style="background: {severityColor};"></span>
          {rule.severity}
        </span>
      </div>
      <div class="rule-bottom">
        <span class="cooldown">Cooldown: {rule.cooldown_secs}s</span>
      </div>
    </div>

    <!-- Actions -->
    <div class="rule-actions">
      <button class="btn btn-ghost" onclick={handleEdit} aria-label="Edit rule">
        EDIT
      </button>
      {#if confirmingDelete}
        <button class="btn btn-danger" onclick={handleDeleteClick} aria-label="Confirm delete rule">
          CONFIRM?
        </button>
        <button class="btn btn-ghost cancel-btn" onclick={cancelDelete} aria-label="Cancel delete">
          {'\u2715'}
        </button>
      {:else}
        <button class="btn btn-danger" onclick={handleDeleteClick} aria-label="Delete rule">
          {'\u{1F5D1}'} DELETE
        </button>
      {/if}
    </div>
  </div>
</div>

<style>
  .rule-row {
    padding: var(--space-3) var(--space-4);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background: rgba(255, 255, 255, 0.01);
    transition: all var(--duration-fast) var(--ease-smooth);
    margin-bottom: var(--space-2);
  }

  .rule-row:hover {
    border-color: rgba(131, 238, 213, 0.15);
    background: rgba(131, 238, 213, 0.02);
  }

  .rule-row.disabled {
    opacity: 0.5;
  }

  .rule-main {
    display: flex;
    align-items: center;
    gap: var(--space-4);
  }

  /* Toggle switch */
  .toggle-switch {
    position: relative;
    width: 40px;
    height: 22px;
    border-radius: 11px;
    background: var(--bg-surface);
    border: 1px solid var(--border-default);
    cursor: pointer;
    transition: all var(--duration-fast);
    flex-shrink: 0;
    padding: 0;
  }

  .toggle-switch.active {
    background: var(--cyan);
    border-color: var(--cyan);
  }

  .toggle-knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: white;
    transition: transform var(--duration-fast);
    pointer-events: none;
  }

  .toggle-switch.active .toggle-knob {
    transform: translateX(18px);
  }

  /* Rule Info */
  .rule-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .rule-top {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  .rule-name {
    font-weight: 600;
    font-size: var(--text-sm);
    color: var(--text-primary);
  }

  .rule-formula {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--text-secondary);
    padding: 2px 8px;
    background: rgba(255, 255, 255, 0.03);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
  }

  .severity-dot {
    display: inline-block;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    margin-right: 4px;
  }

  .rule-bottom {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .cooldown {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
  }

  /* Actions */
  .rule-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-shrink: 0;
  }

  .cancel-btn {
    padding: 4px 8px;
    font-size: var(--text-sm);
  }
</style>
