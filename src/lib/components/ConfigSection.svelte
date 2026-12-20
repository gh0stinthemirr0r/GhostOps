<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    icon?: string;
    description?: string;
    children: Snippet;
  }

  let {
    title,
    icon = '',
    description = '',
    children
  }: Props = $props();
</script>

<div class="config-section glass-panel">
  <div class="config-section-gradient"></div>
  <div class="config-section-header">
    <h3 class="config-section-title">
      {#if icon}<span class="config-section-icon">{icon}</span>{/if}
      {title}
    </h3>
    {#if description}
      <p class="config-section-desc">{description}</p>
    {/if}
  </div>
  <div class="config-section-body">
    {@render children()}
  </div>
</div>

<style>
  .config-section {
    position: relative;
    overflow: hidden;
  }

  .config-section-gradient {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 2px;
    background: var(--gradient-neon, linear-gradient(90deg, var(--cyan), var(--violet)));
    z-index: 1;
  }

  .config-section-header {
    padding: var(--space-4);
    border-bottom: 1px solid var(--border-subtle);
  }

  .config-section-title {
    font-family: var(--font-display);
    font-size: 14px;
    font-weight: 700;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cyan);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: 0;
  }

  .config-section-icon {
    font-size: 16px;
    line-height: 1;
  }

  .config-section-desc {
    font-size: 12px;
    color: var(--text-tertiary);
    margin: 6px 0 0 0;
    line-height: 1.4;
  }

  .config-section-body {
    padding: var(--space-2) var(--space-4) var(--space-4);
  }
</style>
