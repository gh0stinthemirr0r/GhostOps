<script lang="ts">
  interface Props {
    status?: 'ok' | 'normal' | 'warning' | 'critical' | 'unknown' | 'offline';
    size?: number;
    pulse?: boolean;
  }

  let { status = 'ok', size = 8, pulse = true }: Props = $props();

  const statusClass = $derived(
    status === 'normal' ? 'ok' : status
  );
</script>

<span
  class="status-dot {statusClass}"
  class:no-pulse={!pulse}
  style="width: {size}px; height: {size}px;"
  role="img"
  aria-label="{status} status"
></span>

<style>
  .no-pulse {
    animation: none !important;
  }
</style>
