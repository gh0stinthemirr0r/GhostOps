<script lang="ts">
  import { activeRoute, clockTime, showCommandPalette, showNotificationDrawer, sidebarCollapsed } from '$stores/ui';
  import { demoMode, isPaused, togglePause, snapshotError, snapshot } from '$stores/telemetry';
  import { alertCount } from '$stores/alerts';
  import { tt } from '$lib/i18n';
  import Search from '@lucide/svelte/icons/search';
  import Bell from '@lucide/svelte/icons/bell';
  import Pause from '@lucide/svelte/icons/pause';
  import Play from '@lucide/svelte/icons/play';
  import Menu from '@lucide/svelte/icons/menu';
  import PanelLeft from '@lucide/svelte/icons/panel-left';
  import Clock from '@lucide/svelte/icons/clock-3';
  import {config} from '$stores/settings';

  let { toggleNavigation, openStatus }: { toggleNavigation: () => void; openStatus: () => void } = $props();
  const status = $derived($isPaused ? 'Paused' : $snapshotError ? 'Offline' : $demoMode ? 'Demo' : $snapshot ? 'Live' : 'Connecting');
</script>

<header>
  <button class="icon-button toggle" title="Toggle navigation (Ctrl+B)" aria-label="Toggle navigation" onclick={toggleNavigation}>
    <span class="desktop" class:collapsed={$sidebarCollapsed}><PanelLeft size={19} /></span>
    <span class="mobile"><Menu size={20} /></span>
  </button>
  <h1>{$tt('nav.' + $activeRoute)}</h1>
  <button class="signal" class:warning={$isPaused || !!$snapshotError} class:demo={$demoMode}
    title="Telemetry source and polling status" onclick={openStatus}>
    <i></i>{status}
  </button>
  <div class="right">
    <button class="search" aria-label="Search" onclick={() => showCommandPalette.set(true)}>
      <Search size={16} /><span>{$tt('common.search').replace(/\.+$/, '')}…</span><kbd>Ctrl K</kbd>
    </button>
    <button class="poll icon-button" title={($isPaused ? 'Resume' : 'Pause') + ' telemetry (Ctrl+Space)'}
      aria-label={$isPaused ? 'Resume telemetry' : 'Pause telemetry'} onclick={togglePause}>
      {#if $isPaused}<Play size={16}/>{:else}<Pause size={16}/>{/if}
      <span>{$isPaused ? 'Resume' : $config.polling_interval_ms / 1000 + 's'}</span>
    </button>
    <button class="icon-button bell" title="Notifications" aria-label="Notifications" onclick={() => showNotificationDrawer.set(true)}>
      <Bell size={19} />
      {#if $alertCount}<i></i>{/if}
    </button>
    <span class="clock"><Clock size={16} />{$clockTime}</span>
  </div>
</header>

<style>
  header { display:flex; align-items:center; padding:0 var(--gutter); gap:15px; border-bottom:1px solid var(--border-default); background:var(--bg-primary); }
  h1 { font:650 23px/1.2 var(--font-display); letter-spacing:-.04em; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; }
  .toggle { width:26px; margin-left:-4px; }
  .desktop { display:grid; }
  .mobile { display:none; }
  .signal {
    --signal-color:var(--green); display:flex; align-items:center; gap:7px; color:var(--signal-color);
    border:1px solid color-mix(in srgb,var(--signal-color) 22%,transparent);
    background:color-mix(in srgb,var(--signal-color) 7%,transparent); border-radius:4px;
    font:500 10.5px/1.2 var(--font-mono); text-transform:uppercase; letter-spacing:.08em; padding:5px 9px;
  }
  .signal.demo { --signal-color:var(--violet); }
  .signal.warning { --signal-color:var(--amber); }
  .signal:hover { border-color:currentColor; }
  .signal i,.bell i { width:6px; height:6px; border-radius:50%; background:currentColor; box-shadow:0 0 8px currentColor; }
  .right, .search,.clock { display:flex; align-items:center; }
  .right { margin-left:auto; gap:12px; }
  .search {
    width:clamp(180px,18vw,300px); height:34px; padding:0 9px 0 12px; gap:9px;
    border:1px solid var(--border-default); border-radius:6px; background:var(--bg-void);
    font-size:13px; color:var(--text-tertiary); margin-right:3px;
  }
  .search:hover { color:var(--text-primary); border-color:var(--border-bright); }
  kbd { font:11px var(--font-mono); margin-left:auto; padding:1px 5px; border:1px solid var(--border-default); border-radius:4px; }
  .poll { display:flex; width:auto; gap:6px; font:12px var(--font-mono); padding:0 7px; }
  .bell { position:relative; }
  .bell i { color:var(--magenta); position:absolute; top:4px; right:5px; }
  .clock { gap:9px; font:500 14px var(--font-mono); letter-spacing:.025em; border-left:1px solid var(--border-default); padding:3px 0 3px 21px; }
  .clock :global(svg) { color:var(--text-tertiary); }
  @media(max-width:970px) { .search { background:none; width:32px; justify-content:center; border:none;padding:0; } .search span,kbd {display:none;} }
  @media(max-width:820px) { .desktop,.clock,.poll span { display:none; } .mobile {display:grid;} .right {gap:3px;} header {gap:9px;} }
  @media(max-width:530px) { h1{font-size:18px;} .signal{font-size:9px; padding:4px 6px;} .right { gap:0; } .search { margin:0; } }
</style>
