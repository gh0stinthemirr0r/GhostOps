<script lang="ts">
  import { processRows } from '$stores/telemetry';
  import { formatBytes } from '$lib/utils/format';
  import List from '@lucide/svelte/icons/list-tree';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import Terminal from '@lucide/svelte/icons/square-terminal';
  import Box from '@lucide/svelte/icons/box';
  import Globe from '@lucide/svelte/icons/globe';
  import Code from '@lucide/svelte/icons/code-xml';
  import Layers from '@lucide/svelte/icons/layers';
  import Window from '@lucide/svelte/icons/app-window';
  let key = $state<'cpu_usage'|'memory_bytes'>('cpu_usage');
  const top = $derived([...$processRows].sort((a,b) => b[key]-a[key]).slice(0,5));
  function application(name: string) {
    if (/chrome|edge|firefox|brave|opera/i.test(name)) return { icon:Globe, tone:'var(--cyan)' };
    if (/code|studio|codex/i.test(name)) return { icon:Code, tone:'var(--blue)' };
    if (/node|shell|cmd|term|python/i.test(name)) return { icon:Terminal, tone:'var(--green)' };
    if (/win|explorer|dwm|host|system/i.test(name)) return { icon:Layers, tone:'var(--text-secondary)' };
    if (/discord|slack|teams/i.test(name)) return { icon:Box, tone:'var(--violet)' };
    return { icon:Window, tone:'var(--blue)' };
  }
</script>

<section class="glass-panel processes">
  <div class="heading">
    <h2><List size={18}/>Top processes</h2>
    <a href="/processes">View all <ArrowRight size={14}/></a>
  </div>
  <div class="row titles">
    <span>Process</span>
    {#each ['cpu_usage','memory_bytes'] as field}
      <button aria-pressed={key===field} title={field === 'cpu_usage' ? 'Rank by share of total CPU capacity' : 'Rank by memory usage'}
        onclick={() => key = field === 'cpu_usage' ? 'cpu_usage' : 'memory_bytes'}>
        {field === 'cpu_usage' ? 'CPU' : 'Memory'}
        {#if key===field}<ArrowDown size={12}/>{/if}
      </button>
    {/each}
  </div>
  {#each top as task}
    {@const app = application(task.name)}
    {@const Icon = app.icon}
    <div class="row">
      <span class="name" title={task.name + ' · PID ' + task.pid}>
        <Icon size={16} color={app.tone}/><span>{task.name}</span>
      </span>
      <span class:highlight={key==='cpu_usage'}>{task.cpu_usage.toFixed(1)}%</span>
      <span class:highlight={key==='memory_bytes'}>{formatBytes(task.memory_bytes)}</span>
    </div>
  {:else}
    <span class="empty">No processes reported</span>
  {/each}
</section>

<style>
  .processes { display:flex; flex-direction:column; }
  .heading,a,.name,button { display:flex; align-items:center; }
  .heading { justify-content:space-between; gap:12px; min-height:29px; }
  a { font-size:12px; gap:6px; font-weight:550; }
  .row { display:grid; grid-template-columns:minmax(0,1fr) 22% 29%; gap:4px; align-items:center; min-height:39px; flex:1; border-bottom:1px solid var(--border-subtle); font:12px var(--font-mono); color:var(--text-secondary); text-align:right; }
  .row:last-child {border:0;}
  .name,.titles { font:500 13px var(--font-body); text-align:left; }
  .name { gap:10px; color:var(--text-primary); }
  .name span { overflow:hidden; white-space:nowrap; text-overflow:ellipsis; }
  .titles,button { font:500 10px var(--font-mono); text-transform:uppercase; letter-spacing:.08em; color:var(--text-tertiary); }
  .titles { margin-top:7px; }
  button { background:none; border:none; gap:4px; justify-self:end; padding-block:8px; }
  button[aria-pressed=true],button:hover,.highlight { color:var(--cyan); }
  .empty { margin:auto; padding:25px; color:var(--text-secondary); }
</style>
