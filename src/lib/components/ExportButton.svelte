<script lang="ts">
  import { onDestroy } from 'svelte';
  import { triggerExport, exportError, activeExport } from '$stores/exports';
  import Download from '@lucide/svelte/icons/download';
  import Check from '@lucide/svelte/icons/check';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import Alert from '@lucide/svelte/icons/circle-alert';

  interface Props {
    format: 'csv' | 'xlsx' | 'pdf' | 'html';
    title?: string;
  }
  let { format, title = 'GhostOps Report' }: Props = $props();
  let saved = $state<string | null>(null);
  let error = $state<string | null>(null);
  let timer: ReturnType<typeof setTimeout>;
  let mounted = true;
  async function handleExport() {
    if ($activeExport) return;
    clearTimeout(timer);
    error = saved = null;
    const path = await triggerExport(format, title);
    if (!mounted) return;
    saved = path;
    error = $exportError;
    timer = setTimeout(() => { error = saved = null; }, 8000);
  }
  onDestroy(() => { mounted = false; clearTimeout(timer); });
</script>

<button class="export-btn" aria-label={'Export ' + format.toUpperCase()} title={saved || error || 'Export ' + format.toUpperCase()}
  onclick={handleExport} disabled={$activeExport != null}>
  {#if $activeExport === format}
    <Loader size={15}/>
  {:else if saved}
    <Check color="var(--green)" size={15}/>
  {:else if error}
    <Alert color="var(--red)" size={15}/>
  {:else}
    <Download size={15}/>
  {/if}
  {format.toUpperCase()}
</button>
{#if saved || error}
  <span role="status" class:failed={!!error}>{saved ? 'Saved to ' + saved : error}</span>
{/if}

<style>
  span { order:1; flex-basis:100%; font-size:13px; overflow-wrap:anywhere; color:var(--green); }
  .failed { color:var(--red); }
</style>
