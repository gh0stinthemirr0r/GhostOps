<script lang="ts">
  interface Props {
    label: string;
    value: string | number | null;
    mono?: boolean;
    copyable?: boolean;
  }

  let {
    label,
    value,
    mono = false,
    copyable = false
  }: Props = $props();

  let copied = $state(false);

  const displayValue = $derived(value === null || value === undefined ? '\u2014' : String(value));
  const isNull = $derived(value === null || value === undefined);

  async function copyToClipboard() {
    if (isNull || !copyable) return;
    try {
      await navigator.clipboard.writeText(displayValue);
      copied = true;
      setTimeout(() => { copied = false; }, 1500);
    } catch {
      // Clipboard API not available
    }
  }
</script>

<div class="info-row" class:copyable>
  <span class="info-label">{label}</span>
  <span class="info-leader"></span>
  <span
    class="info-value"
    class:mono
    class:null-value={isNull}
  >
    {displayValue}
  </span>
  {#if copyable && !isNull}
    <button
      class="copy-btn"
      class:copied
      onclick={copyToClipboard}
      aria-label="Copy {label} to clipboard"
      title={copied ? 'Copied!' : 'Copy'}
    >
      {#if copied}
        <svg width="12" height="12" viewBox="0 0 12 12" fill="none">
          <path d="M2.5 6L5 8.5L9.5 3.5" stroke="var(--green)" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
        </svg>
      {:else}
        <svg width="12" height="12" viewBox="0 0 12 12" fill="none">
          <rect x="4" y="4" width="6.5" height="6.5" rx="1" stroke="currentColor" stroke-width="1.2"/>
          <path d="M8 4V2.5C8 1.95 7.55 1.5 7 1.5H2.5C1.95 1.5 1.5 1.95 1.5 2.5V7C1.5 7.55 1.95 8 2.5 8H4" stroke="currentColor" stroke-width="1.2"/>
        </svg>
      {/if}
    </button>
  {/if}
</div>

<style>
  .info-row {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 4px 0;
    min-height: 28px;
  }

  .info-label {
    color: var(--text-secondary);
    font-size: 13px;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .info-leader {
    flex: 1;
    border-bottom: 1px dotted var(--border-subtle);
    min-width: 20px;
    align-self: center;
    margin-bottom: 3px;
  }

  .info-value {
    color: var(--text-primary);
    font-size: 13px;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .info-value.mono {
    font-family: var(--font-mono);
  }

  .info-value.null-value {
    color: var(--text-tertiary);
  }

  .copy-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    border: none;
    background: transparent;
    color: var(--text-tertiary);
    cursor: pointer;
    border-radius: 4px;
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease-smooth),
                background var(--duration-fast) var(--ease-smooth),
                color var(--duration-fast) var(--ease-smooth);
    flex-shrink: 0;
    padding: 0;
  }

  .copy-btn:hover {
    background: rgba(255, 255, 255, 0.06);
    color: var(--cyan);
  }

  .copy-btn.copied {
    opacity: 1;
  }

  .info-row.copyable:hover .copy-btn {
    opacity: 1;
  }
</style>
