<script lang="ts">
  import type { AlertRule } from '$types/ghost';

  interface Props {
    rule: AlertRule | null;
    onSave: (data: {
      name: string;
      sensorCategory: string;
      condition: string;
      threshold: number;
      severity: string;
      cooldownSecs: number;
    }) => void;
    onCancel: () => void;
  }

  let { rule, onSave, onCancel }: Props = $props();

  const isEditMode = $derived(rule !== null);
  const formTitle = $derived(isEditMode ? 'Edit Alert Rule' : 'Create Alert Rule');

  // Editable defaults follow the selected rule without mutating it.
  let name = $derived(rule?.name ?? '');
  let sensorCategory = $derived(rule?.sensor_category ?? 'CpuTemperature');
  let condition = $derived(rule?.condition ?? 'GreaterThan');
  let threshold = $derived(rule?.threshold ?? 80);
  let severity = $derived(rule?.severity ?? 'Warning');
  let cooldownSecs = $derived(rule?.cooldown_secs ?? 60);

  // Track if user has interacted with threshold field
  let thresholdTouched = $derived(rule !== null);

  const sensorCategories = [
    'CpuUsage',
    'CpuTemperature',
    'GpuUsage',
    'GpuTemperature',
    'GpuVram',
    'MemoryUsage',
    'SwapUsage',
    'DiskUsage',
    'DiskTemperature',
    'SensorTemperature',
    'FanSpeed',
    'NetworkErrors',
    'ProcessCpu',
    'BatteryLow'
  ];

  const conditions: { label: string; value: string }[] = [
    { label: 'Greater than (>)', value: 'GreaterThan' },
    { label: 'Less than (<)', value: 'LessThan' },
    { label: 'Equal to (=)', value: 'EqualTo' },
    { label: 'Greater or equal (\u2265)', value: 'GreaterThanOrEqual' },
    { label: 'Less or equal (\u2264)', value: 'LessThanOrEqual' }
  ];

  const severities: { label: string; value: string; color: string }[] = [
    { label: 'Info', value: 'Info', color: 'var(--cyan)' },
    { label: 'Warning', value: 'Warning', color: 'var(--amber)' },
    { label: 'Critical', value: 'Critical', color: 'var(--red)' },
    { label: 'Emergency', value: 'Emergency', color: 'var(--red)' }
  ];

  // Validation
  const nameValid = $derived(name.trim().length >= 3 && name.trim().length <= 64);
  const thresholdValid = $derived(Number.isFinite(threshold) && threshold >= 0.01);
  const cooldownValid = $derived(Number.isInteger(cooldownSecs) && cooldownSecs >= 5 && cooldownSecs <= 3600);
  const formValid = $derived(nameValid && thresholdValid && cooldownValid);

  const severityColor = $derived(
    severity === 'Critical' || severity === 'Emergency' ? 'var(--red)' :
    severity === 'Warning' ? 'var(--amber)' :
    'var(--cyan)'
  );

  function handleThresholdInput(e: Event) {
    thresholdTouched = true;
    threshold = Number((e.target as HTMLInputElement).value);
  }

  function handleSubmit() {
    if (!formValid) return;
    onSave({
      name: name.trim(),
      sensorCategory,
      condition,
      threshold,
      severity,
      cooldownSecs
    });
  }
</script>

<div class="editor-panel glass-panel">
  <div class="editor-header">
    <h3 class="editor-title">{formTitle}</h3>
  </div>

  <form class="editor-form" onsubmit={(e) => { e.preventDefault(); handleSubmit(); }}>
    <div class="form-grid">
      <!-- Name -->
      <div class="form-group full-width">
        <label class="form-label" for="rule-name">Name</label>
        <input
          id="rule-name"
          class="form-input"
          type="text"
          bind:value={name}
          placeholder="e.g. CPU Temp Critical"
          minlength="3"
          maxlength="64"
          required
          class:invalid={name.length > 0 && !nameValid}
        />
        {#if name.length > 0 && !nameValid}
          <span class="field-error">Name must be 3-64 characters</span>
        {/if}
      </div>

      <!-- Sensor Category -->
      <div class="form-group">
        <label class="form-label" for="rule-category">Sensor Category</label>
        <select id="rule-category" class="form-select" bind:value={sensorCategory}>
          {#each sensorCategories as cat}
            <option value={cat}>{cat}</option>
          {/each}
        </select>
      </div>

      <!-- Condition -->
      <div class="form-group">
        <label class="form-label" for="rule-condition">Condition</label>
        <select id="rule-condition" class="form-select" bind:value={condition}>
          {#each conditions as cond}
            <option value={cond.value}>{cond.label}</option>
          {/each}
        </select>
      </div>

      <!-- Threshold -->
      <div class="form-group">
        <label class="form-label" for="rule-threshold">Threshold</label>
        <input
          id="rule-threshold"
          class="form-input"
          type="number"
          value={threshold}
          oninput={handleThresholdInput}
          min="0.01"
          step="any"
          required
          class:invalid={thresholdTouched && !thresholdValid}
        />
        {#if thresholdTouched && !thresholdValid}
          <span class="field-error">Enter a number of at least 0.01</span>
        {/if}
      </div>

      <!-- Severity -->
      <div class="form-group">
        <label class="form-label" for="rule-severity">Severity</label>
        <div class="severity-select-wrapper">
          <span class="severity-preview" style="background: {severityColor};"></span>
          <select id="rule-severity" class="form-select severity-sel" bind:value={severity}>
            {#each severities as sev}
              <option value={sev.value}>{sev.label}</option>
            {/each}
          </select>
        </div>
      </div>

      <!-- Cooldown -->
      <div class="form-group">
        <label class="form-label" for="rule-cooldown">Cooldown (secs)</label>
        <input
          id="rule-cooldown"
          class="form-input"
          type="number"
          bind:value={cooldownSecs}
          min="5"
          max="3600"
          required
          class:invalid={!cooldownValid}
        />
        {#if !cooldownValid}
          <span class="field-error">Enter a whole number from 5 to 3600</span>
        {/if}
      </div>
    </div>

    <!-- Actions -->
    <div class="editor-actions">
      <button
        type="button"
        class="btn"
        onclick={onCancel}
      >
        Cancel
      </button>
      <button
        type="submit"
        class="btn btn-primary"
        disabled={!formValid}
      >
        {isEditMode ? 'Save Changes' : 'Create Rule'}
      </button>
    </div>
  </form>
</div>

<style>
  .editor-panel {
    padding: 0;
    overflow: visible;
  }

  .editor-header {
    display: flex;
    align-items: center;
    padding: var(--space-4) var(--space-5);
    border-bottom: 1px solid var(--border-subtle);
  }

  .editor-title {
    font-family: var(--font-display);
    font-size: var(--text-md);
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--cyan);
    margin: 0;
  }

  .editor-form {
    padding: var(--space-5);
  }

  .form-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-4);
  }

  .full-width {
    grid-column: 1 / -1;
  }

  .form-group {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: var(--space-2);
  }

  .form-label {
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .form-input,
  .form-select {
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-md);
    border: 1px solid var(--border-default);
    background: var(--bg-surface);
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: var(--text-base);
    outline: none;
    transition: border-color var(--duration-fast) var(--ease-smooth),
                box-shadow var(--duration-fast) var(--ease-smooth);
  }

  .form-input:focus,
  .form-select:focus {
    border-color: var(--cyan);
    box-shadow: 0 0 0 3px rgba(131, 238, 213, 0.1);
  }

  .form-input.invalid {
    border-color: var(--red);
  }

  .form-input.invalid:focus {
    box-shadow: 0 0 0 3px rgba(239, 68, 68, 0.1);
  }

  .form-select {
    appearance: none;
    padding-right: var(--space-8);
    background-image: url("data:image/svg+xml,%3Csvg width='10' height='6' viewBox='0 0 10 6' xmlns='http://www.w3.org/2000/svg'%3E%3Cpath d='M1 1l4 4 4-4' stroke='%2394a3b8' fill='none' stroke-width='1.5'/%3E%3C/svg%3E");
    background-repeat: no-repeat;
    background-position: right 12px center;
    cursor: pointer;
  }

  .field-error {
    font-size: 10px;
    color: var(--red);
    font-family: var(--font-mono);
  }

  .severity-select-wrapper {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .severity-preview {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex-shrink: 0;
    transition: background var(--duration-fast);
  }

  .severity-sel {
    flex: 1;
    min-width: 0;
  }

  @media (max-width: 590px) {
    .form-grid { grid-template-columns: 1fr; }
  }

  .editor-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-3);
    padding-top: var(--space-5);
    margin-top: var(--space-4);
    border-top: 1px solid var(--border-subtle);
  }

  .editor-actions .btn:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
</style>
