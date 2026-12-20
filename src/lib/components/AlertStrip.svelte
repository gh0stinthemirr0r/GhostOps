<script lang="ts">
  import type { Alert } from '$types/ghost';
  import { relativeTime } from '$lib/utils/format';

  interface Props {
    alert: Alert | null;
    onacknowledge?: (id: string) => void;
    ondismiss?: () => void;
  }

  let { alert = null, onacknowledge, ondismiss }: Props = $props();

  const severityClass = $derived(
    alert?.severity === 'Critical' || alert?.severity === 'Emergency' ? 'critical' :
    alert?.severity === 'Warning' ? 'warning' : 'info'
  );

  const severityIcon: Record<string, string> = {
    Emergency: '\uD83D\uDEA8',
    Critical: '\u26A0\uFE0F',
    Warning: '\u26A1',
    Info: '\u2139\uFE0F'
  };
</script>

{#if alert}
  <div class="alert-strip {severityClass}" role="alert" aria-live="assertive">
    <span class="alert-icon">{severityIcon[alert.severity] || '\u2139\uFE0F'}</span>
    <span class="alert-msg">
      <strong>{alert.rule_name}:</strong> {alert.message}
    </span>
    <span class="alert-time">{relativeTime(alert.timestamp)}</span>
    {#if onacknowledge}
      <button class="btn btn-ghost" onclick={() => onacknowledge(alert!.id)} aria-label="Acknowledge alert">
        &check;
      </button>
    {/if}
    {#if ondismiss}
      <button class="btn btn-ghost" onclick={ondismiss} aria-label="Dismiss alert">
        &times;
      </button>
    {/if}
  </div>
{/if}
