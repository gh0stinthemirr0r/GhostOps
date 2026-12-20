<script lang="ts">
  import { activeRoute, sidebarCollapsed } from '$stores/ui';
  import { alertCount } from '$stores/alerts';
  import { tt } from '$lib/i18n';
  import { groups, icons } from '$lib/navigation';
  import type { NavRoute } from '$types/ghost';
  import X from '@lucide/svelte/icons/x';

  let { drawer = false, close }: { drawer?: boolean; close?: () => void } = $props();
</script>

{#snippet link(route: NavRoute)}
  {@const Icon = icons[route]}
  {@const label = $tt('nav.' + route)}
  <a href={'/' + route} class="item" title={label} aria-label={label}
    aria-current={$activeRoute === route ? 'page' : undefined} onclick={close}>
    <Icon size={17} strokeWidth={1.7} />
    <span class="label">{label}</span>
    {#if route === 'alerts' && $alertCount > 0}
      <span class="count">{$alertCount}</span>
    {/if}
  </a>
{/snippet}

<nav class:compact={!drawer && $sidebarCollapsed} class:drawer aria-label="Main">
  <div class="brand">
    <a href="/dashboard" onclick={close} aria-label="GhostOps home">
      <img src="/ghost.svg" alt="" width="33" height="35">
      <span>GHOST<b>OPS</b></span>
    </a>
    {#if drawer}<button class="icon-button" aria-label="Close navigation" onclick={close}><X size={20}/></button>{/if}
  </div>
  <div class="nav-scroll">
    {#each groups as group}
      <div class="section-label"><span>{group.name}</span></div>
      {#each group.routes as route}
        {@render link(route)}
      {/each}
    {/each}
  </div>
  <div class="end">
    {@render link('settings')}
  </div>
</nav>

<style>
  nav {
    --row-height:clamp(32px,calc((100dvh - 274px) / 18),44px);
    height:100%; display:flex; flex-direction:column; background:var(--bg-primary);
    border-right:1px solid var(--border-default); min-height:0; overflow:hidden;
  }
  .brand, .brand a { display:flex; align-items:center; }
  .brand { height:var(--header-h); flex-shrink:0; padding:0 20px; justify-content:space-between; }
  .brand a { color:#f4faff; font:800 17px 'Orbitron',sans-serif; letter-spacing:.055em; gap:10px; }
  .brand b { color:var(--cyan); }
  .brand img { filter:drop-shadow(0 0 9px #16e9f334); }
  .nav-scroll { flex:1; padding:0 12px 10px; overflow:auto; scrollbar-width:thin; scrollbar-color:var(--border-default) transparent; }
  .section-label {
    margin:clamp(13px,2.2vh,25px) 12px 9px; color:var(--text-tertiary);
    font:500 10px/1.4 var(--font-mono); text-transform:uppercase; letter-spacing:.15em;
    display:flex; gap:12px; align-items:center;
  }
  .section-label:first-child { margin-top:14px; }
  .section-label::after { content:''; height:1px; flex:1; background:var(--border-subtle); }
  .item {
    height:var(--row-height); position:relative; display:flex; align-items:center; gap:13px;
    padding:0 13px; border-radius:5px; color:var(--text-secondary);
    font-size:13.5px; font-weight:500; white-space:nowrap;
  }
  .item :global(svg) { color:#8493b1; flex-shrink:0; }
  .item:hover { background:#859ef412; color:var(--text-primary); }
  .item:hover :global(svg),.item[aria-current] :global(svg) { color:inherit; }
  .item[aria-current] {
    background:linear-gradient(90deg,#0bdcf328,#0be3f40c);
    color:var(--cyan); font-weight:650;
    box-shadow:inset 0 0 0 1px #27dffc22;
  }
  .item[aria-current]::before {
    content:''; position:absolute; height:66%; top:17%; left:0; width:3px;
    background:var(--cyan); border-radius:1px; box-shadow:0 0 10px #19def98a;
  }
  .item[aria-current]::after {
    content:''; position:absolute; width:10px; height:10px; right:8px; transform:skew(-27deg);
    background:repeating-linear-gradient(to right,#00edf45e 0 2px,transparent 2px 4px);
  }
  .end { border-top:1px solid var(--border-subtle); padding:10px 12px; }
  .count { color:#ff869e; margin-left:auto; font:600 11px var(--font-mono); }
  .compact .brand { justify-content:center; }
  .compact .label,.compact .brand span,.compact .section-label span,.compact .item::after,.compact .count {display:none;}
  .compact .item { justify-content:center; padding:0; }
  .compact .section-label { margin:15px 6px; }
  .drawer { --row-height:42px; }
  @media(max-width:1160px){
    .brand { padding:0 14px; } .brand a { font-size:15px; gap:7px; }
    .brand img { width:28px; }
  }
  @media(max-height:790px){
    nav { --row-height:30px; }
    .section-label { margin-top:10px; margin-bottom:4px; }
    .section-label:first-child { margin-top:5px; }
    .end { padding-block:6px; }
  }
</style>

