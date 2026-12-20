<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    icon?: string;
    children: Snippet;
  }

  let {
    title,
    icon = '',
    children
  }: Props = $props();
</script>

<div class="info-section glass-panel">
  <div class="info-section-header">
    <h3 class="info-section-title">
      {#if icon}<span class="info-section-icon">{icon}</span>{/if}
      {title}
    </h3>
  </div>
  <div class="info-section-body">
    {@render children()}
  </div>
</div>

<style>
  .info-section {
    position: relative;
    overflow: hidden;
  }

  .info-section::before {
    content: '';
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 2px;
    background: var(--gradient-neon);
  }

  .info-section-header {
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--border-subtle);
  }

  .info-section-title {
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

  .info-section-icon {
    font-size: 14px;
    line-height: 1;
  }

  .info-section-body {
    padding: var(--space-3) var(--space-4);
  }
</style>
