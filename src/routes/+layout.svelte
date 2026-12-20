<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { afterNavigate, goto } from '$app/navigation';
  import { page } from '$app/stores';
  import '@fontsource-variable/space-grotesk';
  import '@fontsource-variable/dm-sans';
  import '@fontsource/chakra-petch/latin-600.css';
  import '@fontsource/chakra-petch/latin-700.css';
  import '@fontsource/orbitron/latin-800.css';
  import '$styles/global.css';
  import Sidebar from '$components/Sidebar.svelte';
  import Header from '$components/Header.svelte';
  import { startPolling, stopPolling, togglePause, snapshotError, isPaused, demoMode, retryLive, snapshot } from '$stores/telemetry';
  import { startClock, activeRoute, sidebarCollapsed, showCommandPalette, showNotificationDrawer, initCyberFx } from '$stores/ui';
  import { loadAlertRules, loadActiveAlerts, activeAlerts, acknowledgeAlert, alertError } from '$stores/alerts';
  import { loadApiStatus, loadConfig, apiStatus, config } from '$stores/settings';
  import { getDbStats, isTauri } from '$api/tauri';
  import { formatBytes, relativeTime } from '$lib/utils/format';
  import { initLocale, tt, locale } from '$lib/i18n';
  import { modal } from '$lib/utils/modal';
  import { routes, icons } from '$lib/navigation';
  import type { DbStats, NavRoute } from '$types/ghost';
  import X from '@lucide/svelte/icons/x';
  import Search from '@lucide/svelte/icons/search';
  import Corner from '@lucide/svelte/icons/corner-down-left';
  import Monitor from '@lucide/svelte/icons/monitor';
  import Bell from '@lucide/svelte/icons/bell';
  import Radio from '@lucide/svelte/icons/radio';

  let { children }: { children: Snippet } = $props();
  const native = isTauri();
  const desktopOnly = new Set(['software','benchmarks','reports','snapshots','alerts','fleet']);
  const current = $derived(($page.url.pathname.split('/')[1] || 'dashboard') as NavRoute);
  const needsDesktop = $derived(!native && desktopOnly.has(current));
  const notices = $derived($activeAlerts.filter(a => !a.acknowledged));
  let dbStats = $state<DbStats | null>(null);
  let query = $state('');
  let index = $state(0);
  let drawer = $state(false);
  let connection = $state(false);
  let retrying = $state(false);
  let failed = $state(false);
  let main: HTMLElement;
  let results: HTMLDivElement = $state()!;
  const filtered = $derived(routes.filter(route =>
    (route + ' ' + $tt('nav.' + route)).toLowerCase().includes(query.trim().toLowerCase())
  ));

  $effect(() => { activeRoute.set(current); });
  $effect(() => { document.documentElement.lang = $locale; });

  function toggleNavigation() {
    if (matchMedia('(max-width: 820px)').matches) drawer = !drawer;
    else sidebarCollapsed.update(v => !v);
  }
  function closeMenu() {
    showCommandPalette.set(false);
    query = '';
    index = 0;
  }
  function select(route: NavRoute) {
    closeMenu();
    goto('/' + route);
  }
  function navigate(event: KeyboardEvent) {
    if (event.key === 'Enter' && filtered[index]) select(filtered[index]);
    if (!filtered.length || !['ArrowDown','ArrowUp'].includes(event.key)) return;
    event.preventDefault();
    index = (index + (event.key === 'ArrowUp' ? -1 : 1) + filtered.length) % filtered.length;
    results.children[index]?.scrollIntoView({block:'nearest'});
  }
  function keydown(event: KeyboardEvent) {
    if (!(event.ctrlKey || event.metaKey) || event.repeat) return;
    if (document.querySelector('dialog[open]') && !$showCommandPalette) return;
    if (event.code === 'KeyK') {
      event.preventDefault();
      if ($showCommandPalette) closeMenu();
      else showCommandPalette.set(true);
    } else if (event.code === 'Space') {
      event.preventDefault();
      togglePause();
    } else if (event.code === 'KeyB' && !$showCommandPalette) {
      event.preventDefault();
      toggleNavigation();
    }
  }
  async function reconnect() {
    retrying = true;
    failed = !await retryLive();
    retrying = false;
    if (!failed) connection = false;
  }
  afterNavigate(() => {
    drawer = false;
    showNotificationDrawer.set(false);
    main?.scrollTo(0, 0);
  });

  onMount(() => {
    try { document.body.classList.toggle('high-contrast', localStorage.getItem('ghostops-high-contrast') === 'true'); } catch {}
    initLocale();
    initCyberFx();
    const clock = startClock();
    let stopped = false;
    let timer: ReturnType<typeof setInterval> | undefined;
    if (native) {
      void loadConfig().then(cfg => {
        if (!stopped) startPolling(cfg?.polling_interval_ms ?? $config.polling_interval_ms);
      });
      void loadAlertRules();
      void loadActiveAlerts();
      void loadApiStatus();
      const stats = () => getDbStats().then(s => { dbStats = s; }).catch(() => {});
      void stats();
      timer = setInterval(() => {
        if (!document.hidden && !$isPaused) {
          void loadActiveAlerts();
          void stats();
        }
      }, 15000);
    } else startPolling();
    return () => {
      stopped = true;
      stopPolling();
      clearInterval(clock);
      clearInterval(timer);
    };
  });
</script>

<svelte:head><title>{$tt('nav.' + current)} · GhostOps</title></svelte:head>
<svelte:window onkeydown={keydown}/>

<div class="shell" class:compact={$sidebarCollapsed}>
  <div class="rail"><Sidebar /></div>
  <Header {toggleNavigation} openStatus={() => { failed = false; connection = true; }} />
  <main bind:this={main}>
    <div class="workspace">
      {#if $snapshotError}
        <button class="error" onclick={() => connection = true}>
          Telemetry disconnected. {$snapshot ? 'Showing the last reading.' : ''} Check connection
        </button>
      {/if}
      {#if needsDesktop}
        {@const Icon = icons[current]}
        <section class="desktop-card glass-panel">
          <Icon size={32}/>
          <h2>{$tt('nav.' + current)}</h2>
          <p>Open GhostOps on your desktop to access this view. The browser preview can only read telemetry.</p>
          <a class="btn btn-primary" href="/dashboard">Back to dashboard</a>
        </section>
      {:else}
        {@render children()}
      {/if}
    </div>
  </main>
</div>

{#if drawer}
  <dialog class="drawer" use:modal={() => drawer = false} aria-label="Navigation">
    <Sidebar drawer close={() => drawer = false}/>
  </dialog>
{/if}

{#if $showCommandPalette}
  <dialog class="modal modal-md search-modal" use:modal={closeMenu} aria-label="Search views">
    <div class="modal-header">
      <Search size={18}/>
      <input placeholder="Search views…" aria-label="Search views" bind:value={query}
        oninput={() => { index = 0; results.scrollTop = 0; }} onkeydown={navigate}
        role="combobox" aria-expanded="true" aria-controls="results"
        aria-activedescendant={filtered[index] ? 'nav-' + filtered[index] : undefined} />
      <button class="icon-button" onclick={closeMenu} aria-label="Close search"><X size={17}/></button>
    </div>
    <div class="results" id="results" role="listbox" aria-label="Views" bind:this={results}>
      {#each filtered as route, i}
        {@const Icon = icons[route]}
        <button role="option" aria-selected={index === i} id={'nav-' + route} onclick={() => select(route)} onpointermove={() => index = i}>
          <Icon size={17}/>{$tt('nav.' + route)}
          {#if index === i}<Corner size={15}/>{/if}
        </button>
      {:else}
        <p>No views found</p>
      {/each}
    </div>
  </dialog>
{/if}

{#if $showNotificationDrawer}
  <dialog class="modal modal-sm notifications" use:modal={() => showNotificationDrawer.set(false)} aria-label="Notifications">
    <div class="modal-header">
      <Bell size={18}/><h2>{$tt('dashboard.alerts_title')}</h2>
      <button class="icon-button" onclick={() => showNotificationDrawer.set(false)} aria-label="Close notifications"><X size={18}/></button>
    </div>
    <div class="modal-body">
      {#each notices as alert}
        <div class="notice">
          <span class="tag tag-amber">{alert.severity}</span> {alert.rule_name}
          <p>{alert.message}</p>
          <small>{relativeTime(alert.timestamp)}</small>
          <button class="btn btn-ghost" onclick={() => acknowledgeAlert(alert.id)}>{$tt('alerts.acknowledge')}</button>
        </div>
      {:else}
        <p>{native ? $tt('alerts.no_active') : 'Live alerts are available in the desktop app.'}</p>
      {/each}
      {#if $alertError}<p role="alert">{$alertError}</p>{/if}
    </div>
    {#if native}<div class="modal-footer"><a href="/alerts" class="btn">Manage alerts</a></div>{/if}
  </dialog>
{/if}

{#if connection}
  <dialog class="modal modal-sm" use:modal={() => connection = false} aria-label="Telemetry source">
    <div class="modal-header">
      <Radio size={18}/><h2>Telemetry source</h2>
      <button class="icon-button" onclick={() => connection = false} aria-label="Close"><X size={18}/></button>
    </div>
    <div class="modal-body details">
      <strong><Monitor size={16}/>{$snapshot?.identity.hostname ?? 'Connecting'}</strong>
      {#if $demoMode}
        <p>Demo data is shown while the local API is unavailable. GhostOps retries every minute.</p>
      {:else if $snapshotError}
        <p>{$snapshotError}</p>
      {:else}
        <p>{native ? 'Desktop collector' : 'Local API'} · {$isPaused ? 'Polling paused' : 'Polling every ' + $config.polling_interval_ms / 1000 + 's'}</p>
      {/if}
      {#if dbStats}<p>Database · {formatBytes(dbStats.file_size_bytes)}</p>{/if}
      {#if $apiStatus?.enabled}<a href="/api" onclick={() => connection = false}>API console · port {$apiStatus.port}</a>{/if}
      {#if failed}<p role="status">No connection yet. Check that the collector is running.</p>{/if}
    </div>
    <div class="modal-footer">
      <button class="btn" onclick={togglePause}>{$isPaused ? 'Resume' : 'Pause'}</button>
      {#if $demoMode || $snapshotError}
        <button class="btn btn-primary" disabled={retrying || $isPaused} onclick={reconnect}>{retrying ? 'Connecting…' : 'Retry connection'}</button>
      {/if}
    </div>
  </dialog>
{/if}

<style>
  .shell {
    --header-h:68px; --gutter:clamp(18px,2vw,34px); --rail:clamp(196px,15vw,235px);
    display:grid; height:100dvh; grid-template-columns:var(--rail) minmax(0,1fr);
    grid-template-rows:var(--header-h) minmax(0,1fr);
  }
  .shell.compact { --rail:70px; }
  .rail { grid-row:1/-1; min-height:0; }
  main { overflow:auto; background:radial-gradient(ellipse at 52% 0,#11193066,transparent 65%),var(--bg-void); }
  .workspace { padding:clamp(18px,1.7vw,28px) var(--gutter) 32px; max-width:1920px; margin-inline:auto; }
  .drawer { --header-h:60px; width:250px; height:100dvh; max-height:none; border:0; padding:0; margin:0; }
  .desktop-card { text-align:center; max-width:490px; margin:12vh auto; padding:42px; }
  .desktop-card :global(svg), .modal-header :global(> svg) { color:var(--cyan); }
  .desktop-card p { margin:10px 0 22px; }
  .error { background:#ffaf3512; color:var(--amber); padding:10px 15px; border:1px solid #ffaf3555; border-radius:5px; width:100%; margin-bottom:16px; }
  .modal-header { gap:10px; }
  .modal-header h2 { font:600 17px var(--font-display); margin-right:auto; }
  .search-modal .modal-header { padding-block:10px; }
  input { flex:1; min-width:0; padding:6px 4px; background:transparent; color:inherit; border:none; font:500 16px var(--font-body); outline:0; }
  .results { max-height:min(400px,55vh); padding:8px; overflow:auto; }
  .results button { background:none; color:var(--text-secondary); display:flex; align-items:center; gap:13px; width:100%; border:none; border-radius:5px; padding:11px 14px; }
  .results button[aria-selected=true] { color:var(--cyan); background:#0ae1f516; }
  .results button :global(svg:nth-child(2)) { margin-left:auto; }
  .results p { text-align:center; padding:28px; }
  dialog.notifications { left:auto; right:14px; top:60px; transform:none; animation:fadeIn .18s ease; }
  .notice + .notice { border-top:1px solid var(--border-default); margin-top:12px; padding-top:12px; }
  p { color:var(--text-secondary); overflow-wrap:anywhere; }
  .details { display:grid; gap:12px; }
  .details strong { display:flex; align-items:center; gap:8px; }
  @media(max-width:1100px){ .shell { --rail:178px; --gutter:16px; } }
  @media(max-width:820px){
    .shell { grid-template-columns:minmax(0,1fr); --header-h:57px; --gutter:14px; }
    .rail { display:none; }
    .workspace { padding-block:14px 24px; }
  }
  @media(max-height:790px){ .shell { --header-h:56px; } }
</style>



