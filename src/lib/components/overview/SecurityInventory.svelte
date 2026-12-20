<script lang="ts">
  import type { SecurityPosture } from '$types/ghost';
  import Users from '@lucide/svelte/icons/users';
  import Cable from '@lucide/svelte/icons/cable';
  import Search from '@lucide/svelte/icons/search';
  import { formatScanDate } from '$lib/utils/format';

  let { posture }: { posture: SecurityPosture } = $props();
  let accounts = $state(false);
  let flagged = $state(false);
  let search = $state('');
  const flaggedCount = $derived(posture.listening_ports.filter(p => p.flagged).length);
  const ports = $derived.by(() => {
    const query = search.trim().toLowerCase();
    return posture.listening_ports.filter(p => (!flagged || p.flagged) && (
      !query || [p.port,p.process_name,p.service,p.bind_address].some(val => String(val).toLowerCase().includes(query))
    ));
  });
</script>

<section class="glass-panel inventory">
  <div class="head">
    <div class="views">
      <button aria-pressed={!accounts} onclick={() => accounts = false}>
        <Cable size={17}/>Listening ports <small>{posture.listening_ports.length}</small>
      </button>
      <button aria-pressed={accounts} onclick={() => accounts = true}>
        <Users size={17}/>Local accounts <small>{posture.user_accounts.length}</small>
      </button>
    </div>
    {#if !accounts}
      <div class="filters">
        <div class="segmented-control">
          <button class="segmented-btn" class:active={!flagged} aria-pressed={!flagged} onclick={() => flagged = false}>All</button>
          <button class="segmented-btn" class:active={flagged} aria-pressed={flagged} onclick={() => flagged = true}>Flagged ({flaggedCount})</button>
        </div>
        <label><Search size={14}/><input type="search" aria-label="Filter by port, process, service or address" placeholder="Filter ports…" bind:value={search}></label>
      </div>
    {/if}
  </div>
  {#key accounts}
    <div class="scroll">
      <table>
        {#if accounts}
          <thead><tr>
            <th>Account</th><th>Role</th><th>Status</th><th>Password required</th><th>Last logon</th><th>Password age</th>
          </tr></thead>
          <tbody>
            {#each posture.user_accounts as account}
              <tr>
                <td>{account.name}</td><td>{account.account_type}</td>
                <td><span class:ok={account.enabled}>{account.enabled ? 'Active' : 'Disabled'}</span></td>
                <td>{account.password_required == null ? 'Unknown' : account.password_required ? 'Yes' : 'No'}</td>
                <td>{formatScanDate(account.last_logon)}</td>
                <td>{account.password_age_days == null ? '—' : account.password_age_days + 'd'}</td>
              </tr>
            {:else}
              <tr><td colspan="6" class="empty">No local account data available</td></tr>
            {/each}
          </tbody>
        {:else}
          <thead><tr>
            <th>Port</th><th>Process</th><th>PID</th><th>Bind address</th><th>Service</th><th>Status</th>
          </tr></thead>
          <tbody>
            {#each ports as port}
              <tr title={port.flag_reason ?? ''}>
                <td class="number">{port.port}</td><td>{port.process_name}</td>
                <td class="number">{port.pid}</td><td class="number">{port.bind_address}</td><td>{port.service}</td>
                <td><span class:warn={port.flagged}>{port.flagged ? 'Flagged' : 'Not flagged'}</span></td>
              </tr>
            {:else}
              <tr><td colspan="6" class="empty">{search || flagged ? 'No ports match these filters' : 'No listening ports reported'}</td></tr>
            {/each}
          </tbody>
        {/if}
      </table>
    </div>
  {/key}
</section>

<style>
  .head, .views, .filters, label, .views button { display:flex; align-items:center; gap:10px; }
  .head { padding:0 20px; min-height:60px; justify-content:space-between; flex-wrap:wrap; }
  .views { gap:24px; }
  .views button {
    color:var(--text-secondary); border:none; border-bottom:2px solid transparent; background:none;
    height:60px; font:600 15px var(--font-display);
  }
  .views button:hover { color:var(--cyan); }
  .views button[aria-pressed=true] { border-bottom-color:var(--cyan); color:var(--text-primary); }
  .views button[aria-pressed=true] :global(svg) { color:var(--cyan); }
  small { background:var(--bg-elevated); border-radius:4px; padding:2px 6px; font:11px var(--font-mono); color:var(--text-secondary); }
  label { border:1px solid var(--border-default); border-radius:5px; background:var(--bg-void); padding:0 10px; color:var(--text-tertiary); }
  label:focus-within { border-color:var(--cyan); }
  .filters input { outline:none; width:158px; height:31px; background:none; border:none; color:var(--text-primary); font-size:12px; }
  .segmented-btn { min-height:27px; }
  .segmented-btn.active { background:#27e7f423; color:var(--cyan); }
  .scroll { overflow:auto; max-height:430px; }
  table { width:100%; border-collapse:collapse; text-align:left; font-size:13px; white-space:nowrap; }
  th { position:sticky; top:0; font:500 10.5px var(--font-mono); text-transform:uppercase; letter-spacing:.1em; background:var(--bg-elevated); color:var(--text-secondary); }
  th,td { padding:11px 21px; }
  td { color:var(--text-secondary); border-top:1px solid var(--border-subtle); }
  td:first-child, td:nth-child(2) { color:var(--text-primary); }
  .number { font:12px var(--font-mono); }
  tr:hover td { background:#7b9aff08; }
  .ok { color:var(--green); } .warn { color:var(--amber); }
  .empty { text-align:center; padding:28px; }
  @media(max-width:1120px) {
    .head { padding-inline:14px; } .views { gap:14px; } .filters { flex-wrap:wrap; margin:8px 0; }
    .views button { font-size:13px; gap:6px; } .filters input { width:118px; }
    .filters label { flex:1; }
  }
  @media(max-width:560px){
    .views :global(svg) { display:none; }
    .views button { font-size:12px; height:46px; }
    .filters { margin:0 0 12px; } .segmented-btn { padding-inline:7px; }
  }
</style>
