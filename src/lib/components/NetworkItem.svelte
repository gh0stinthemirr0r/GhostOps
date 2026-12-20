<script lang="ts">
  import StatusDot from './StatusDot.svelte';
  import { formatBytesPerSec } from '$lib/utils/format';
  import type { NetworkInterface, NetworkMetrics } from '$types/ghost';

  interface Props {
    iface: NetworkInterface;
    metrics?: NetworkMetrics;
  }

  let { iface, metrics }: Props = $props();

  const status = $derived(iface.is_up ? 'ok' : 'offline');
</script>

<div class="net-item" class:inactive={!iface.is_up}>
  <div class="net-name">
    <StatusDot {status} size={6} />
    {iface.name}
    {#if iface.ip_addresses.length > 0}
      <span style="color: var(--text-tertiary); font-size: 10px; font-family: var(--font-mono);">
        ({iface.ip_addresses[0]})
      </span>
    {/if}
  </div>
  <div class="net-speed">
    {#if iface.is_up && metrics}
      <span class="net-up">&uarr; {formatBytesPerSec(metrics.bytes_sent)}</span>
      <span class="net-down">&darr; {formatBytesPerSec(metrics.bytes_received)}</span>
    {:else if iface.is_up}
      <span style="color: var(--text-tertiary);">Connected</span>
    {:else}
      <span style="color: var(--text-tertiary);">Disconnected</span>
    {/if}
    {#if iface.speed_mbps}
      <span style="color: var(--text-tertiary); font-size: 10px;">{iface.speed_mbps} Mbps</span>
    {/if}
  </div>
</div>
