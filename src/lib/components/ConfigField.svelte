<script lang="ts">
  interface Props {
    label: string;
    description: string;
    key: string;
    type: 'number' | 'text' | 'boolean' | 'select';
    value: unknown;
    options?: { label: string; value: unknown }[];
    min?: number;
    max?: number;
    step?: number;
    status?: 'idle' | 'saving' | 'saved' | 'error';
    onChange: (key: string, value: unknown) => void;
  }

  let {
    label,
    description,
    key,
    type,
    value,
    options = [],
    min = 0,
    max = 99999,
    step = 1,
    status = 'idle',
    onChange
  }: Props = $props();

  let invalid = $state(false);

  function handleInput(e: Event) {
    const target = e.target as HTMLInputElement;
    if (type === 'number') {
      const num = target.valueAsNumber;
      invalid = !Number.isInteger(num) || num < min || num > max;
      if (!invalid) onChange(key, num);
    } else {
      onChange(key, target.value);
    }
  }

  function handleSelectChange(e: Event) {
    const target = e.target as HTMLSelectElement;
    const selected = options.find(o => String(o.value) === target.value);
    const newValue = selected ? selected.value : target.value;
    onChange(key, newValue);
  }

  function adjust(delta: number) {
    invalid = false;
    onChange(key, Math.max(min, Math.min(max, Number(value) + delta)));
  }
</script>

<div class="config-field">
  <div class="config-field-info">
    <span class="config-field-label">
      {label}
      {#if status === 'saving'}<span class="unsaved-dot" aria-label="Saving" role="status"></span>{/if}
    </span>
    <span class="config-field-desc">{description}</span>
    {#if invalid}
      <span class="field-error" role="alert">Enter a whole number from {min} to {max}</span>
    {:else if status === 'error'}
      <span class="field-error" role="alert">Could not save {label}</span>
    {/if}
  </div>

  <div class="config-field-control">
    {#if type === 'boolean'}
      <button
        type="button"
        class="form-toggle"
        class:active={!!value}
        onclick={() => onChange(key, !value)}
        role="switch"
        aria-checked={!!value}
        aria-label={label}
      ></button>
    {:else if type === 'select'}
      <select
        class="config-select"
        value={String(value)}
        onchange={handleSelectChange}
        aria-label={label}
      >
        {#each options as opt}
          <option value={String(opt.value)}>{opt.label}</option>
        {/each}
      </select>
    {:else if type === 'number'}
      <div class="number-input-group">
        <button class="number-btn" onclick={() => adjust(-step)} aria-label="Decrease {label}" type="button">&minus;</button>
        <input
          class="config-input config-number"
          type="number"
          {min}
          {max}
          step="1"
          aria-invalid={invalid}
          onblur={(event) => {
            if (invalid) event.currentTarget.value = String(value);
            invalid = false;
          }}
          {value}
          oninput={handleInput}
          aria-label={label}
        />
        <button class="number-btn" onclick={() => adjust(step)} aria-label="Increase {label}" type="button">+</button>
      </div>
    {:else}
      <input
        class="config-input"
        type="text"
        {value}
        oninput={handleInput}
        aria-label={label}
      />
    {/if}
  </div>
</div>

<style>
  .config-field {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    padding: var(--space-3) 0;
    border-bottom: 1px solid var(--border-subtle);
  }

  .config-field:last-child {
    border-bottom: none;
  }

  .config-field-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }

  .config-field-label {
    font-size: 14px;
    font-weight: 600;
    color: var(--text-primary);
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .unsaved-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--amber);
    animation: unsavedPulse 1.5s ease-in-out infinite;
  }

  @keyframes unsavedPulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.4; }
  }

  .config-field-desc {
    font-size: 12px;
    color: var(--text-tertiary);
    line-height: 1.4;
  }

  .field-error {
    color: var(--red);
    font-size: var(--text-sm);
  }

  @media (max-width: 520px) {
    .config-field { flex-wrap: wrap; }
    .config-field-info { flex-basis: 180px; }
  }

  .config-field-control {
    flex-shrink: 0;
  }

  .config-input {
    width: 120px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-default);
    background: var(--glass-bg);
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: 13px;
    text-align: right;
    outline: none;
    transition: border-color var(--duration-fast) var(--ease-smooth),
                box-shadow var(--duration-fast) var(--ease-smooth);
  }

  .config-input:focus {
    border-color: var(--cyan);
    box-shadow: 0 0 0 3px rgba(131, 238, 213, 0.1);
  }

  .config-number {
    width: 80px;
    text-align: center;
    border-radius: 0;
    border-left: none;
    border-right: none;
    appearance: textfield;
  }

  .config-number::-webkit-inner-spin-button,
  .config-number::-webkit-outer-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }

  .number-input-group {
    display: flex;
    align-items: center;
  }

  .number-btn {
    width: 28px;
    height: 30px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--border-default);
    background: var(--glass-bg);
    color: var(--text-secondary);
    font-size: 14px;
    cursor: pointer;
    transition: all var(--duration-fast);
    padding: 0;
  }

  .number-btn:first-child {
    border-radius: var(--radius-sm) 0 0 var(--radius-sm);
  }

  .number-btn:last-child {
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
  }

  .number-btn:hover {
    background: rgba(131, 238, 213, 0.08);
    color: var(--cyan);
    border-color: var(--cyan);
  }

  .config-select {
    appearance: none;
    padding: 6px 28px 6px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-default);
    background: var(--bg-elevated) url("data:image/svg+xml,%3Csvg width='10' height='6' viewBox='0 0 10 6' xmlns='http://www.w3.org/2000/svg'%3E%3Cpath d='M1 1l4 4 4-4' stroke='%2394a3b8' fill='none' stroke-width='1.5'/%3E%3C/svg%3E") no-repeat right 8px center;
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: 13px;
    cursor: pointer;
    outline: none;
    transition: border-color var(--duration-fast) var(--ease-smooth);
  }

  .config-select:focus {
    border-color: var(--cyan);
  }
</style>
