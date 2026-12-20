<script lang="ts">
  import { modal } from '$lib/utils/modal';
  import InfoRow from '$components/InfoRow.svelte';
  import ConfigField from '$components/ConfigField.svelte';
  import ConfigSection from '$components/ConfigSection.svelte';
  import StatusDot from '$components/StatusDot.svelte';
  import { isTauri, getConfig, updateConfig, getDbStats, getApiStatus, runMaintenance, getWebhookConfigs, saveWebhookConfig, deleteWebhook, testWebhook, getWebhookLog, getTlsStatus, regenerateTlsCert, rotateApiToken, setAutostartEnabled } from '$api/tauri';
  import { getHealthWeights, updateHealthWeights, createBackup, listBackups, restoreBackup, getBackupStatus, deleteBackup, getDatabaseStatsFull } from '$lib/api/tauri';
  import { config as configStore } from '$stores/settings';
  import { cyberFxEnabled, toggleCyberFx } from '$stores/ui';
  import { startPolling } from '$stores/telemetry';
  import { formatBytes } from '$lib/utils/format';
  import { locale, setLocale, supportedLocales } from '$lib/i18n';
  import { openReleases } from '$lib/updater';
  import type { GhostConfig, DbStats, MaintenanceReport, WebhookConfig, WebhookLogEntry, TlsStatus } from '$types/ghost';
  import type { SubsystemWeightConfig, BackupManifest, BackupJobStatus, DatabaseStats } from '$lib/types/ghost';

  // ---------------------------------------------------------------------------
  // State
  // ---------------------------------------------------------------------------

  const desktop = isTauri();
  let config = $state<GhostConfig | null>(null);
  let dbStats = $state<DbStats | null>(null);
  let apiStatus = $state<{ enabled: boolean; port: number; address: string; authenticated: boolean } | null>(null);
  let loadError = $state<string | null>(null);
  let showResetConfirm = $state(false);
  let showPurgeConfirm = $state(false);
  let showTokenPlain = $state(false);
  let purging = $state(false);
  let vacuuming = $state(false);
  let maintenanceRunning = $state(false);
  let lastMaintenance = $state<MaintenanceReport | null>(null);

  // Phase 8: Webhooks
  let webhooks = $state<WebhookConfig[]>([]);
  let webhookLog = $state<WebhookLogEntry[]>([]);
  let showAddWebhook = $state(false);
  let editingWebhook = $state<WebhookConfig | null>(null);
  let testingWebhookId = $state<string | null>(null);
  let webhookTestResult = $state<{ status_code: number; response: string } | null>(null);

  // Phase 8: TLS
  let tlsStatus = $state<TlsStatus | null>(null);
  let regeneratingCert = $state(false);
  let rotatingToken = $state(false);
  let newToken = $state<string | null>(null);

  // Per-field save status: 'idle' | 'saving' | 'saved' | 'error'
  let saveStatus = $state<Record<string, 'idle' | 'saving' | 'saved' | 'error'>>({});

  let highContrast = $state(false);

  // Phase 10: Health Weights
  let healthWeights = $state<SubsystemWeightConfig | null>(null);
  let healthWeightsLoading = $state(false);
  let healthWeightsSaving = $state(false);
  let healthWeightsSaved = $state(false);
  let healthWeightsError = $state<string | null>(null);

  // Phase 10: Data Management - Backups
  let backups = $state<BackupManifest[]>([]);
  let backupsLoading = $state(false);
  let creatingBackup = $state(false);
  let backupProgress = $state<number | null>(null);
  let lastBackupPath = $state<string | null>(null);
  let backupError = $state<string | null>(null);

  // Phase 10: Data Management - Restore
  let restorePath = $state('');
  let restoreMergeMode: 'Replace' | 'Merge' = $state('Replace');
  let restoreConfig = $state(true);
  let restoreCorrections = $state(true);
  let restoreAlertRules = $state(true);
  let restoring = $state(false);
  let restoreResult = $state<string | null>(null);

  // Phase 10: Data Management - Database Stats Full
  let fullDbStats = $state<DatabaseStats | null>(null);

  // Non-null config accessor for use inside {#if config} template blocks
  // (Svelte snippet boundaries don't propagate type narrowing)
  function cfg(): GhostConfig { return config!; }

  // Debounce timers keyed by config field name
  const debounceTimers: Record<string, ReturnType<typeof setTimeout>> = {};
  const DEBOUNCE_MS = 500;

  // ---------------------------------------------------------------------------
  // Defaults (for reset)
  // ---------------------------------------------------------------------------

  const DEFAULTS: Omit<GhostConfig, 'db_path'> = {
    polling_interval_ms: 1000,
    history_retention_days: 90,
    api_enabled: true,
    api_port: 7700,
    api_bind_address: '127.0.0.1',
    api_auth_token: null,
    export_directory: './exports',
    alerts_enabled: true,
    process_monitoring: true,
    max_processes_tracked: 100,
    sensor_log_interval_ms: 2000,
    compaction_threshold_days: 7,
    notification_prefs: {
      enabled: true,
      min_severity: 'Warning' as const,
      sound_enabled: true,
      dnd_start_hour: null,
      dnd_end_hour: null,
    },
    tray_enabled: true,
    tray_show_stats: true,
    minimize_to_tray: true,
    autostart_enabled: false,
    autostart_launch_minimized: true,
    fleet: {
      enabled: false,
      mdns_enabled: true,
      mdns_service_type: '_ghostops._tcp.local.',
      health_check_interval_secs: 30,
      request_timeout_ms: 5000,
      max_concurrent_connections: 10,
      peer_offline_threshold_secs: 120,
      static_peers: [],
    },
    webhooks: [],
    tls: {
      enabled: false,
      auto_generate: true,
      cert_path: null,
      key_path: null,
      san_entries: [],
      validity_days: 365,
      mtls_enabled: false,
      mtls_ca_path: null,
    },
  };

  // ---------------------------------------------------------------------------
  // Load on mount
  // ---------------------------------------------------------------------------

  $effect(() => {
    if (desktop) loadAll();
    // Initialize high contrast from body class
    highContrast = document.body.classList.contains('high-contrast');
  });

  async function loadAll() {
    try {
      const [cfg, stats, api, wh, whLog, tls] = await Promise.all([
        getConfig(),
        getDbStats(),
        getApiStatus(),
        getWebhookConfigs().catch(() => []),
        getWebhookLog().catch(() => []),
        getTlsStatus().catch(() => null),
      ]);
      config = cfg;
      configStore.set(cfg);
      dbStats = stats;
      apiStatus = api;
      webhooks = wh;
      webhookLog = whLog;
      tlsStatus = tls;
      loadError = null;
    } catch (err) {
      loadError = String(err);
      console.error('[GhostOps] Settings load failed:', err);
    }

    // Phase 10: Load health weights and backups in parallel
    loadHealthWeights();
    loadBackups();
    loadFullDbStats();
  }

  // ---------------------------------------------------------------------------
  // Phase 10: Health Weights
  // ---------------------------------------------------------------------------

  async function loadHealthWeights() {
    healthWeightsLoading = true;
    try {
      healthWeights = await getHealthWeights();
    } catch (err) {
      console.error('[GhostOps] Failed to load health weights:', err);
    } finally {
      healthWeightsLoading = false;
    }
  }

  function setWeight(key: keyof SubsystemWeightConfig, value: number) {
    if (!healthWeights) return;
    healthWeights = { ...healthWeights, [key]: value };
  }

  const weightsSum = $derived(
    healthWeights
      ? healthWeights.cpu + healthWeights.gpu + healthWeights.memory +
        healthWeights.storage + healthWeights.network + healthWeights.thermal +
        healthWeights.battery
      : 0
  );

  const weightsSumDisplay = $derived(
    Math.round(weightsSum * 100)
  );

  const weightsSumOk = $derived(
    weightsSum >= 0.95 && weightsSum <= 1.05
  );

  async function handleSaveWeights() {
    if (!healthWeights) return;
    healthWeightsSaving = true;
    healthWeightsError = null;
    healthWeightsSaved = false;
    try {
      await updateHealthWeights(healthWeights);
      healthWeightsSaved = true;
      setTimeout(() => { healthWeightsSaved = false; }, 3000);
    } catch (err) {
      healthWeightsError = String(err);
      console.error('[GhostOps] Save health weights failed:', err);
    } finally {
      healthWeightsSaving = false;
    }
  }

  // ---------------------------------------------------------------------------
  // Phase 10: Backup Management
  // ---------------------------------------------------------------------------

  async function loadBackups() {
    backupsLoading = true;
    try {
      backups = await listBackups();
    } catch (err) {
      console.error('[GhostOps] Failed to load backups:', err);
    } finally {
      backupsLoading = false;
    }
  }

  async function handleCreateBackup() {
    creatingBackup = true;
    backupProgress = 0;
    backupError = null;
    lastBackupPath = null;

    // Poll progress
    const progressInterval = setInterval(async () => {
      try {
        const status = await getBackupStatus();
        if (status.progress !== null) {
          backupProgress = status.progress;
        }
      } catch { /* ignore polling errors */ }
    }, 500);

    try {
      const manifest = await createBackup();
      lastBackupPath = manifest.archive_path;
      backupProgress = 100;
      await loadBackups();
    } catch (err) {
      backupError = String(err);
      console.error('[GhostOps] Create backup failed:', err);
    } finally {
      clearInterval(progressInterval);
      creatingBackup = false;
    }
  }

  async function handleDeleteBackup(filename: string) {
    try {
      await deleteBackup(filename);
      backups = backups.filter(b => !b.archive_path.endsWith(filename));
      await loadBackups();
    } catch (err) {
      console.error('[GhostOps] Delete backup failed:', err);
    }
  }

  async function handleRestore() {
    if (!restorePath.trim()) return;
    restoring = true;
    restoreResult = null;
    try {
      await restoreBackup(restorePath, restoreMergeMode, restoreConfig, restoreCorrections, restoreAlertRules);
      restoreResult = 'success';
      // Refresh DB stats after restore
      const stats = await getDbStats();
      dbStats = stats;
      await loadFullDbStats();
    } catch (err) {
      restoreResult = String(err);
      console.error('[GhostOps] Restore failed:', err);
    } finally {
      restoring = false;
    }
  }

  // ---------------------------------------------------------------------------
  // Phase 10: Full Database Stats
  // ---------------------------------------------------------------------------

  async function loadFullDbStats() {
    try {
      fullDbStats = await getDatabaseStatsFull();
    } catch (err) {
      console.error('[GhostOps] Failed to load full DB stats:', err);
    }
  }

  function formatBackupFilename(path: string): string {
    const parts = path.replace(/\\/g, '/').split('/');
    return parts[parts.length - 1] || path;
  }

  function formatTimestamp(iso: string): string {
    const d = new Date(iso);
    return d.toLocaleString('en-US', {
      month: 'short', day: 'numeric', year: 'numeric',
      hour: '2-digit', minute: '2-digit', hour12: false,
    });
  }

  // ---------------------------------------------------------------------------
  // Debounced config update helper
  // ---------------------------------------------------------------------------

  function readConfigField(c: GhostConfig, key: string): unknown {
    switch (key) {
      case 'notification_enabled': return c.notification_prefs.enabled;
      case 'notification_sound': return c.notification_prefs.sound_enabled;
      case 'notification_min_severity': return c.notification_prefs.min_severity;
      case 'notification_dnd_start': return c.notification_prefs.dnd_start_hour;
      case 'notification_dnd_end': return c.notification_prefs.dnd_end_hour;
      default: return (c as unknown as Record<string, unknown>)[key];
    }
  }

  function writeConfigField(c: GhostConfig, key: string, value: unknown) {
    switch (key) {
      case 'notification_enabled':
        c.notification_prefs = { ...c.notification_prefs, enabled: Boolean(value) };
        break;
      case 'notification_sound':
        c.notification_prefs = { ...c.notification_prefs, sound_enabled: Boolean(value) };
        break;
      case 'notification_min_severity':
        c.notification_prefs = {
          ...c.notification_prefs,
          min_severity: value as GhostConfig['notification_prefs']['min_severity'],
        };
        break;
      case 'notification_dnd_start':
        c.notification_prefs = { ...c.notification_prefs, dnd_start_hour: value as number | null };
        break;
      case 'notification_dnd_end':
        c.notification_prefs = { ...c.notification_prefs, dnd_end_hour: value as number | null };
        break;
      default:
        (c as unknown as Record<string, unknown>)[key] = value;
    }
  }

  async function persistConfigField(key: string, value: unknown): Promise<void> {
    if (key === 'autostart_enabled') {
      await setAutostartEnabled(Boolean(value));
    } else {
      await updateConfig(key, value);
    }
    if (config) {
      configStore.set({ ...config });
    }
    if (key === 'polling_interval_ms' && typeof value === 'number') {
      startPolling(value);
    }
  }

  function handleChange(key: string, value: unknown) {
    if (!config) return;

    // Optimistic local update
    writeConfigField(config, key, value);

    // Clear any pending timer for this key
    if (debounceTimers[key]) clearTimeout(debounceTimers[key]);

    saveStatus[key] = 'saving';

    debounceTimers[key] = setTimeout(async () => {
      try {
        await persistConfigField(key, value);
        saveStatus[key] = 'saved';
        setTimeout(() => {
          if (saveStatus[key] === 'saved') saveStatus[key] = 'idle';
        }, 2000);
      } catch (err) {
        console.error(`[GhostOps] Failed to update ${key}:`, err);
        saveStatus[key] = 'error';
        setTimeout(() => {
          if (saveStatus[key] === 'error') saveStatus[key] = 'idle';
        }, 3000);
      }
    }, DEBOUNCE_MS);
  }

  // ---------------------------------------------------------------------------
  // ConfigField onChange adapter
  // ---------------------------------------------------------------------------
  // Save switches immediately. Text and number inputs share the debounce above.

  function onFieldChange(key: string, value: unknown) {
    if (!config) return;
    if (typeof readConfigField(config, key) === 'boolean') {
      const prev = Boolean(readConfigField(config, key));
      writeConfigField(config, key, Boolean(value));
      saveStatus[key] = 'saving';

      persistConfigField(key, Boolean(value))
        .then(() => {
          saveStatus[key] = 'saved';
          setTimeout(() => {
            if (saveStatus[key] === 'saved') saveStatus[key] = 'idle';
          }, 2000);
        })
        .catch((err) => {
          console.error(`[GhostOps] Failed to toggle ${key}:`, err);
          saveStatus[key] = 'error';
          if (config) writeConfigField(config, key, prev);
        });
    } else {
      handleChange(key, value);
    }
  }

  // ---------------------------------------------------------------------------
  // Reset defaults
  // ---------------------------------------------------------------------------

  async function resetDefaults() {
    if (!config) return;
    showResetConfirm = false;
    for (const timeout of Object.values(debounceTimers)) clearTimeout(timeout);
    saveStatus = {};
    const scalarDefaults: Array<[string, unknown]> = [
      ['polling_interval_ms', DEFAULTS.polling_interval_ms],
      ['history_retention_days', DEFAULTS.history_retention_days],
      ['api_enabled', DEFAULTS.api_enabled],
      ['api_port', DEFAULTS.api_port],
      ['api_bind_address', DEFAULTS.api_bind_address],
      ['api_auth_token', DEFAULTS.api_auth_token],
      ['export_directory', DEFAULTS.export_directory],
      ['alerts_enabled', DEFAULTS.alerts_enabled],
      ['process_monitoring', DEFAULTS.process_monitoring],
      ['max_processes_tracked', DEFAULTS.max_processes_tracked],
      ['sensor_log_interval_ms', DEFAULTS.sensor_log_interval_ms],
      ['compaction_threshold_days', DEFAULTS.compaction_threshold_days],
      ['tray_enabled', DEFAULTS.tray_enabled],
      ['tray_show_stats', DEFAULTS.tray_show_stats],
      ['minimize_to_tray', DEFAULTS.minimize_to_tray],
      ['autostart_launch_minimized', DEFAULTS.autostart_launch_minimized],
      ['notification_enabled', DEFAULTS.notification_prefs.enabled],
      ['notification_sound', DEFAULTS.notification_prefs.sound_enabled],
      ['notification_min_severity', DEFAULTS.notification_prefs.min_severity],
      ['notification_dnd_start', DEFAULTS.notification_prefs.dnd_start_hour],
      ['notification_dnd_end', DEFAULTS.notification_prefs.dnd_end_hour],
    ];
    try {
      for (const [key, value] of scalarDefaults) {
        await updateConfig(key, value);
      }
      await setAutostartEnabled(false);
      await loadAll();
      startPolling(DEFAULTS.polling_interval_ms);
    } catch (err) {
      console.error('[GhostOps] Reset defaults failed:', err);
    }
  }

  // ---------------------------------------------------------------------------
  // Database actions (wired to IPC)
  // ---------------------------------------------------------------------------

  async function handlePurge() {
    showPurgeConfirm = false;
    purging = true;
    try {
      lastMaintenance = await runMaintenance();
      const [stats] = await Promise.all([getDbStats(), loadFullDbStats()]);
      dbStats = stats;
    } catch (err) {
      console.error('[GhostOps] Purge failed:', err);
    } finally {
      purging = false;
    }
  }

  async function handleVacuum() {
    vacuuming = true;
    try {
      lastMaintenance = await runMaintenance();
      const [stats] = await Promise.all([getDbStats(), loadFullDbStats()]);
      dbStats = stats;
    } catch (err) {
      console.error('[GhostOps] Vacuum failed:', err);
    } finally {
      vacuuming = false;
    }
  }

  async function handleMaintenance() {
    maintenanceRunning = true;
    try {
      const report = await runMaintenance();
      lastMaintenance = report;
      // Refresh stats after maintenance
      const [stats] = await Promise.all([getDbStats(), loadFullDbStats()]);
      dbStats = stats;
    } catch (err) {
      console.error('[GhostOps] Maintenance failed:', err);
    } finally {
      maintenanceRunning = false;
    }
  }

  // ---------------------------------------------------------------------------
  // Phase 8: Webhook handlers
  // ---------------------------------------------------------------------------

  function newEmptyWebhook(): WebhookConfig {
    return {
      id: crypto.randomUUID(),
      name: '',
      url: '',
      webhook_type: 'GenericHttp',
      enabled: true,
      secret: null,
      headers: [],
      min_severity: 'Warning',
      cooldown_seconds: 300,
      last_fired: null,
      include_snapshot: false,
      max_retries: 3,
      retry_delay_ms: 2000,
    };
  }

  async function handleSaveWebhook(wh: WebhookConfig) {
    try {
      await saveWebhookConfig(wh);
      showAddWebhook = false;
      editingWebhook = null;
      const configs = await getWebhookConfigs();
      webhooks = configs;
    } catch (err) {
      console.error('[GhostOps] Save webhook failed:', err);
    }
  }

  async function handleDeleteWebhook(id: string) {
    try {
      await deleteWebhook(id);
      const configs = await getWebhookConfigs();
      webhooks = configs;
    } catch (err) {
      console.error('[GhostOps] Delete webhook failed:', err);
    }
  }

  async function handleTestWebhook(id: string) {
    testingWebhookId = id;
    webhookTestResult = null;
    try {
      const result = await testWebhook(id);
      webhookTestResult = result;
    } catch (err) {
      webhookTestResult = { status_code: 0, response: String(err) };
    } finally {
      testingWebhookId = null;
    }
  }

  // ---------------------------------------------------------------------------
  // Phase 8: TLS/Security handlers
  // ---------------------------------------------------------------------------

  async function handleRegenerateCert() {
    regeneratingCert = true;
    try {
      await regenerateTlsCert();
      const status = await getTlsStatus();
      tlsStatus = status;
    } catch (err) {
      console.error('[GhostOps] Regenerate cert failed:', err);
    } finally {
      regeneratingCert = false;
    }
  }

  async function handleRotateToken() {
    rotatingToken = true;
    try {
      const result = await rotateApiToken();
      newToken = result.token;
      // Refresh config to get the new token
      const cfg = await getConfig();
      config = cfg;
    } catch (err) {
      console.error('[GhostOps] Rotate token failed:', err);
    } finally {
      rotatingToken = false;
    }
  }

  // ---------------------------------------------------------------------------
  // Helpers
  // ---------------------------------------------------------------------------

  function fieldStatusIcon(key: string): string {
    switch (saveStatus[key]) {
      case 'saving': return 'saving';
      case 'saved': return 'saved';
      case 'error': return 'error';
      default: return '';
    }
  }

  const sections = ['collection', 'api', 'storage', 'alerts', 'dbstats', 'about'] as const;
</script>

<!-- ====================================================================== -->
<!-- SETTINGS PAGE                                                          -->
<!-- ====================================================================== -->

<div class="page-settings">

  <div class="glass-panel">
    <div class="panel-header"><span class="panel-title">Display</span></div>
    <div class="panel-body">
      <ConfigField
        key="language"
        label="Display Language"
        description="Choose a language for navigation and translated labels"
        type="select"
        options={supportedLocales.map(loc => ({ label: loc.label, value: loc.code }))}
        value={$locale}
        onChange={(_, next) => setLocale(String(next))}
      />
      <ConfigField
        key="contrast"
        label="High Contrast Mode"
        description="Increase contrast and disable glass effects"
        type="boolean"
        value={highContrast}
        onChange={(_, next) => {
          highContrast = Boolean(next);
          document.body.classList.toggle('high-contrast', highContrast);
          try { localStorage.setItem('ghostops-high-contrast', String(highContrast)); } catch {}
        }}
      />
      <ConfigField
        key="motion"
        label="3D Animation"
        description="Allow the dashboard sculpture and 3D views to animate"
        type="boolean"
        value={$cyberFxEnabled}
        onChange={toggleCyberFx}
      />
      {#if !desktop}
        <p style="color: var(--text-secondary); padding-top: var(--space-4);">
          Collection and system settings are available in the GhostOps desktop app.
        </p>
      {/if}
    </div>
  </div>

  {#if loadError}
    <div class="settings-error animate-in" style="animation-delay: 50ms;">
      <span class="error-icon">!</span>
      <span>Failed to load configuration: {loadError}</span>
      <button class="btn" onclick={loadAll}>Retry</button>
    </div>
  {/if}

  {#if config}
    <div class="settings-page-header">
      <h2 class="settings-page-title">System configuration</h2>
      <button class="btn btn-danger" onclick={() => showResetConfirm = true}>Reset Defaults</button>
    </div>
    <div class="settings-sections">

      <!-- ================================================================ -->
      <!-- 1. COLLECTION ENGINE                                             -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 100ms;">
        <ConfigSection title="COLLECTION ENGINE" description="Controls how GhostOps gathers telemetry from the endpoint">
          {#snippet children()}
            <ConfigField
              label="Polling Interval"
              description="How often the collector samples system telemetry (ms)"
              key="polling_interval_ms"
              status={saveStatus['polling_interval_ms']}
              type="number"
              value={cfg().polling_interval_ms}
              min={250}
              max={60000}
              step={100}
              onChange={onFieldChange}
            />
            <ConfigField
              label="Sensor Log Interval"
              description="Interval between sensor data persistence to disk (ms)"
              key="sensor_log_interval_ms"
              status={saveStatus['sensor_log_interval_ms']}
              type="number"
              value={cfg().sensor_log_interval_ms}
              min={1000}
              max={60000}
              step={1000}
              onChange={onFieldChange}
            />
            <ConfigField
              label="Process Monitoring"
              description="Track running processes and their resource usage"
              key="process_monitoring"
              status={saveStatus['process_monitoring']}
              type="boolean"
              value={cfg().process_monitoring}
              onChange={onFieldChange}
            />
            <ConfigField
              label="Max Processes Tracked"
              description="Maximum number of processes to monitor simultaneously"
              key="max_processes_tracked"
              status={saveStatus['max_processes_tracked']}
              type="number"
              value={cfg().max_processes_tracked}
              min={10}
              max={500}
              step={1}
              onChange={onFieldChange}
            />
          {/snippet}
        </ConfigSection>
      </div>

      <!-- ================================================================ -->
      <!-- 2. API SERVER                                                    -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 200ms;">
        <ConfigSection title="API SERVER" description="Embedded REST API for remote telemetry queries">
          {#snippet children()}
            <ConfigField
              label="API Enabled"
              description="Enable or disable the embedded REST API server"
              key="api_enabled"
              status={saveStatus['api_enabled']}
              type="boolean"
              value={cfg().api_enabled}
              onChange={onFieldChange}
            />
            <ConfigField
              label="API Port"
              description="TCP port the API server listens on (requires restart)"
              key="api_port"
              status={saveStatus['api_port']}
              type="number"
              value={cfg().api_port}
              min={1024}
              max={65535}
              step={1}
              onChange={onFieldChange}
            />
            <ConfigField
              label="Bind Address"
              description="Network interface to bind to (requires restart)"
              key="api_bind_address"
              status={saveStatus['api_bind_address']}
              type="text"
              value={cfg().api_bind_address}
              onChange={onFieldChange}
            />
            <!-- Auth Token: custom field for password reveal toggle -->
            <div class="config-field">
              <div class="config-field-info">
                <span class="config-field-label">
                  Auth Token
                  {#if fieldStatusIcon('api_auth_token')}
                    <span class="save-indicator {fieldStatusIcon('api_auth_token')}">
                      {#if saveStatus['api_auth_token'] === 'saving'}
                        <StatusDot status="warning" size={6} pulse={true} />
                      {:else if saveStatus['api_auth_token'] === 'saved'}
                        <StatusDot status="ok" size={6} pulse={false} />
                      {:else if saveStatus['api_auth_token'] === 'error'}
                        <StatusDot status="critical" size={6} pulse={false} />
                      {/if}
                    </span>
                  {/if}
                </span>
                <span class="config-field-desc">Bearer token for API authentication (empty = no auth)</span>
              </div>
              <div class="config-field-control">
                <div class="token-input-row">
                  <input
                    id="api_auth_token"
                    type={showTokenPlain ? 'text' : 'password'}
                    class="config-input token-input"
                    value={cfg().api_auth_token ?? ''}
                    placeholder="No token"
                    oninput={(e) => handleChange('api_auth_token', (e.target as HTMLInputElement).value || null)}
                  />
                  <button
                    class="btn btn-eye"
                    onclick={() => showTokenPlain = !showTokenPlain}
                    aria-label={showTokenPlain ? 'Hide token' : 'Show token'}
                    title={showTokenPlain ? 'Hide token' : 'Show token'}
                  >
                    {#if showTokenPlain}
                      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                        <path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94"/>
                        <path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19"/>
                        <line x1="1" y1="1" x2="23" y2="23"/>
                      </svg>
                    {:else}
                      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                        <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/>
                        <circle cx="12" cy="12" r="3"/>
                      </svg>
                    {/if}
                  </button>
                </div>
              </div>
            </div>
          {/snippet}
        </ConfigSection>
      </div>

      <!-- ================================================================ -->
      <!-- 3. STORAGE                                                       -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 300ms;">
        <ConfigSection title="STORAGE" description="Database and export settings">
          {#snippet children()}
            <ConfigField
              label="Retention Period"
              description="Number of days to keep historical data before auto-purge"
              key="history_retention_days"
              status={saveStatus['history_retention_days']}
              type="number"
              value={cfg().history_retention_days}
              min={1}
              max={3650}
              step={1}
              onChange={onFieldChange}
            />
            <ConfigField
              label="Export Directory"
              description="Default output path for data exports"
              key="export_directory"
              status={saveStatus['export_directory']}
              type="text"
              value={cfg().export_directory}
              onChange={onFieldChange}
            />
            <!-- Database Path (read-only) -->
            <div class="config-field">
              <div class="config-field-info">
                <span class="config-field-label">Database Path</span>
                <span class="config-field-desc">Location of the SQLite database file (read-only)</span>
              </div>
              <div class="config-field-control">
                <span class="readonly-value">{cfg().db_path}</span>
              </div>
            </div>
          {/snippet}
        </ConfigSection>
      </div>

      <!-- ================================================================ -->
      <!-- 4. ALERTS                                                        -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 400ms;">
        <ConfigSection title="ALERTS" description="Threshold-based alerting system">
          {#snippet children()}
            <ConfigField
              label="Alerts Enabled"
              description="Enable or disable the threshold-based alerting system"
              key="alerts_enabled"
              status={saveStatus['alerts_enabled']}
              type="boolean"
              value={cfg().alerts_enabled}
              onChange={onFieldChange}
            />
          {/snippet}
        </ConfigSection>
      </div>

      <!-- ================================================================ -->
      <!-- 4.5 NOTIFICATIONS                                                -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 420ms;">
        <ConfigSection title="NOTIFICATIONS" description="Desktop notification preferences for alert delivery">
          {#snippet children()}
            <ConfigField
              label="Notifications Enabled"
              description="Enable desktop notifications when alerts fire"
              key="notification_enabled"
              status={saveStatus['notification_enabled']}
              type="boolean"
              value={cfg().notification_prefs.enabled}
              onChange={onFieldChange}
            />
            <ConfigField
              label="Sound"
              description="Play a sound when notifications are shown"
              key="notification_sound"
              status={saveStatus['notification_sound']}
              type="boolean"
              value={cfg().notification_prefs.sound_enabled}
              onChange={onFieldChange}
            />
            <div class="config-field">
              <div class="config-field-info">
                <span class="config-field-label">Minimum Severity</span>
                <span class="config-field-desc">Only show notifications at or above this severity level</span>
              </div>
              <div class="config-field-control">
                <select
                  class="config-select"
                  value={cfg().notification_prefs.min_severity}
                  onchange={(e) => onFieldChange('notification_min_severity', (e.target as HTMLSelectElement).value)}
                >
                  <option value="Info">Info</option>
                  <option value="Warning">Warning</option>
                  <option value="Critical">Critical</option>
                  <option value="Emergency">Emergency</option>
                </select>
              </div>
            </div>
          {/snippet}
        </ConfigSection>
      </div>

      <!-- ================================================================ -->
      <!-- 4.6 SYSTEM TRAY & STARTUP                                        -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 440ms;">
        <ConfigSection title="SYSTEM TRAY & STARTUP" description="Tray behavior and OS integration">
          {#snippet children()}
            <ConfigField
              label="System Tray"
              description="Show GhostOps icon in the system tray"
              key="tray_enabled"
              status={saveStatus['tray_enabled']}
              type="boolean"
              value={cfg().tray_enabled}
              onChange={onFieldChange}
            />
            <ConfigField
              label="Show Stats in Tray"
              description="Display CPU/MEM/GPU usage in the tray menu"
              key="tray_show_stats"
              status={saveStatus['tray_show_stats']}
              type="boolean"
              value={cfg().tray_show_stats}
              onChange={onFieldChange}
            />
            <ConfigField
              label="Minimize to Tray"
              description="Close button minimizes to tray instead of quitting"
              key="minimize_to_tray"
              status={saveStatus['minimize_to_tray']}
              type="boolean"
              value={cfg().minimize_to_tray}
              onChange={onFieldChange}
            />
            <ConfigField
              label="Auto-Start on Boot"
              description="Launch GhostOps automatically when the system starts"
              key="autostart_enabled"
              status={saveStatus['autostart_enabled']}
              type="boolean"
              value={cfg().autostart_enabled}
              onChange={onFieldChange}
            />
            <ConfigField
              label="Start Minimized"
              description="Start in the background without opening the main window"
              key="autostart_launch_minimized"
              status={saveStatus['autostart_launch_minimized']}
              type="boolean"
              value={cfg().autostart_launch_minimized}
              onChange={onFieldChange}
            />
          {/snippet}
        </ConfigSection>
      </div>

      <!-- ================================================================ -->
      <!-- 5. WEBHOOK INTEGRATIONS (Phase 8)                                -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 460ms;">
        <ConfigSection title="WEBHOOK INTEGRATIONS" description="Alert delivery to external services">
          {#snippet children()}
            {#if webhooks.length > 0}
              <div class="webhook-list">
                {#each webhooks as wh}
                  <div class="webhook-item">
                    <div class="webhook-item-info">
                      <div class="webhook-item-header">
                        <StatusDot status={wh.enabled ? 'ok' : 'offline'} size={8} />
                        <span class="webhook-name">{wh.name || 'Unnamed'}</span>
                        <span class="tag tag-sm tag-cyan">{wh.webhook_type}</span>
                      </div>
                      <div class="webhook-item-meta">
                        Min: {wh.min_severity} &middot; Cooldown: {wh.cooldown_seconds}s
                      </div>
                    </div>
                    <div class="webhook-item-actions">
                      <button class="btn btn-sm" onclick={() => handleTestWebhook(wh.id)} disabled={testingWebhookId === wh.id}>
                        {testingWebhookId === wh.id ? '...' : 'Test'}
                      </button>
                      <button class="btn btn-sm" onclick={() => { editingWebhook = {...wh}; }}>Edit</button>
                      <button class="btn btn-sm btn-danger" onclick={() => handleDeleteWebhook(wh.id)}>Delete</button>
                    </div>
                  </div>
                {/each}
              </div>
            {:else}
              <p class="no-webhooks">No webhooks configured. Add one to receive alert notifications in Slack, Discord, PagerDuty, or other services.</p>
            {/if}

            {#if webhookTestResult}
              <div class="webhook-test-result" class:success={webhookTestResult.status_code >= 200 && webhookTestResult.status_code < 300}>
                <span>Test result: HTTP {webhookTestResult.status_code}</span>
                <span class="webhook-test-body">{webhookTestResult.response.substring(0, 200)}</span>
              </div>
            {/if}

            <div class="webhook-actions">
              <button class="btn btn-primary btn-sm" onclick={() => { editingWebhook = newEmptyWebhook(); showAddWebhook = true; }}>+ Add Webhook</button>
            </div>

            {#if webhookLog.length > 0}
              <div class="webhook-log">
                <span class="webhook-log-title">Recent Deliveries</span>
                <div class="webhook-log-table">
                  {#each webhookLog.slice(0, 20) as entry}
                    <div class="webhook-log-row">
                      <span class="wl-time">{new Date(entry.timestamp).toLocaleTimeString()}</span>
                      <span class="wl-name">{entry.webhook_id}</span>
                      <span class="wl-status" class:wl-success={entry.success} class:wl-fail={!entry.success}>
                        {entry.success ? '\u2713' : '\u2717'} {entry.status_code ?? '---'}
                      </span>
                    </div>
                  {/each}
                </div>
              </div>
            {/if}
          {/snippet}
        </ConfigSection>
      </div>

      <!-- ================================================================ -->
      <!-- 5.5 API SECURITY (Phase 8)                                       -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 480ms;">
        <ConfigSection title="API SECURITY" description="TLS certificates and authentication">
          {#snippet children()}
            <!-- Auth Token Management -->
            <div class="security-block">
              <span class="security-block-title">Auth Token</span>
              <div class="security-row">
                <span class="security-label">Current token</span>
                <span class="security-value mono">{config?.api_auth_token ? '\u25CF'.repeat(16) : 'None'}</span>
              </div>
              {#if newToken}
                <div class="new-token-display">
                  <span class="new-token-label">New token (copy now):</span>
                  <code class="new-token-value">{newToken}</code>
                </div>
              {/if}
              <div class="security-actions">
                <button class="btn btn-sm" onclick={handleRotateToken} disabled={rotatingToken}>
                  {rotatingToken ? 'Rotating...' : 'Rotate Token'}
                </button>
              </div>
            </div>

            <!-- TLS Status -->
            {#if tlsStatus}
              <div class="security-block">
                <span class="security-block-title">TLS / HTTPS</span>
                <div class="security-row">
                  <span class="security-label">Status</span>
                  <span class="security-value">
                    <StatusDot status={tlsStatus.enabled ? 'ok' : 'offline'} size={8} />
                    {tlsStatus.enabled ? 'Enabled (self-signed)' : 'Disabled'}
                  </span>
                </div>
                {#if tlsStatus.cert_path}
                  <div class="security-row">
                    <span class="security-label">Certificate</span>
                    <span class="security-value mono">{tlsStatus.cert_path}</span>
                  </div>
                {/if}
                {#if tlsStatus.cert_expiry}
                  <div class="security-row">
                    <span class="security-label">Expires</span>
                    <span class="security-value" class:expiring={tlsStatus.needs_renewal}>{tlsStatus.cert_expiry}</span>
                  </div>
                {/if}
                {#if (tlsStatus.san_entries?.length ?? 0) > 0}
                  <div class="security-row">
                    <span class="security-label">SANs</span>
                    <span class="security-value mono">{tlsStatus.san_entries.join(', ')}</span>
                  </div>
                {/if}
                <div class="security-row">
                  <span class="security-label">mTLS</span>
                  <span class="security-value">{tlsStatus.mtls_enabled ? 'Enabled' : 'Disabled'}</span>
                </div>
                <div class="security-actions">
                  <button class="btn btn-sm" onclick={handleRegenerateCert} disabled={regeneratingCert}>
                    {regeneratingCert ? 'Regenerating...' : 'Regenerate Certificate'}
                  </button>
                </div>
              </div>
            {/if}
          {/snippet}
        </ConfigSection>
      </div>

      <!-- ================================================================ -->
      <!-- 5.7 HEALTH WEIGHTS (Phase 10)                                    -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 500ms;">
        <ConfigSection title="HEALTH WEIGHTS" description="Subsystem weight configuration for the composite health score">
          {#snippet children()}
            {#if healthWeightsLoading}
              <div class="loading-placeholder">Loading health weights...</div>
            {:else if healthWeights}
              <p class="hw-desc">Adjust the relative importance of each subsystem in the overall health score. Values should sum to approximately 100%.</p>

              <div class="hw-sliders">
                {#each [
                  { key: 'cpu' as const, label: 'CPU' },
                  { key: 'gpu' as const, label: 'GPU' },
                  { key: 'memory' as const, label: 'Memory' },
                  { key: 'storage' as const, label: 'Storage' },
                  { key: 'network' as const, label: 'Network' },
                  { key: 'thermal' as const, label: 'Thermal' },
                  { key: 'battery' as const, label: 'Battery' },
                ] as item}
                  <div class="hw-slider-row">
                    <span class="hw-slider-label">{item.label}</span>
                    <input
                      type="range"
                      class="hw-range"
                      min="0"
                      max="100"
                      step="1"
                      value={Math.round(healthWeights[item.key] * 100)}
                      oninput={(e) => setWeight(item.key, parseInt((e.target as HTMLInputElement).value) / 100)}
                    />
                    <span class="hw-slider-value">{Math.round(healthWeights[item.key] * 100)}%</span>
                  </div>
                {/each}
              </div>

              <div class="hw-summary">
                <div class="hw-sum-row">
                  <span class="hw-sum-label">Total Weight:</span>
                  <span class="hw-sum-value" class:hw-sum-ok={weightsSumOk} class:hw-sum-warn={!weightsSumOk}>
                    {weightsSumDisplay}%
                  </span>
                </div>
                {#if !weightsSumOk}
                  <span class="hw-sum-hint">Weights should sum to approximately 100% for accurate scoring.</span>
                {/if}
              </div>

              <div class="hw-actions">
                <button
                  class="btn btn-primary btn-sm"
                  onclick={handleSaveWeights}
                  disabled={healthWeightsSaving}
                >
                  {healthWeightsSaving ? 'Saving...' : 'Save Weights'}
                </button>
                {#if healthWeightsSaved}
                  <span class="hw-save-ok">Saved</span>
                {/if}
                {#if healthWeightsError}
                  <span class="hw-save-err">{healthWeightsError}</span>
                {/if}
              </div>
            {:else}
              <div class="loading-placeholder">Failed to load health weights.</div>
            {/if}
          {/snippet}
        </ConfigSection>
      </div>

      <!-- ================================================================ -->
      <!-- 5.8 DATA MANAGEMENT (Phase 10)                                   -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 510ms;">
        <ConfigSection title="DATA MANAGEMENT" description="Backup, restore, and database maintenance">
          {#snippet children()}
            <!-- Create Backup -->
            <div class="dm-block">
              <span class="dm-block-title">Create Backup</span>
              <p class="dm-block-desc">Export all database data and configuration into a portable .ghostpak archive.</p>
              <div class="dm-backup-action">
                <button
                  class="btn btn-primary btn-sm"
                  onclick={handleCreateBackup}
                  disabled={creatingBackup}
                >
                  {creatingBackup ? 'Creating Backup...' : 'Create Backup'}
                </button>
              </div>
              {#if creatingBackup && backupProgress !== null}
                <div class="dm-progress-bar">
                  <div class="dm-progress-fill" style="width: {backupProgress}%;"></div>
                </div>
                <span class="dm-progress-label">{backupProgress}% complete</span>
              {/if}
              {#if lastBackupPath}
                <div class="dm-success">
                  Backup saved to: <code>{lastBackupPath}</code>
                </div>
              {/if}
              {#if backupError}
                <div class="dm-error">{backupError}</div>
              {/if}
            </div>

            <!-- Restore from Backup -->
            <div class="dm-block">
              <span class="dm-block-title">Restore from Backup</span>
              <div class="dm-restore-form">
                <div class="dm-form-group">
                  <label class="dm-form-label" for="restore-path">Backup File Path</label>
                  <input
                    id="restore-path"
                    type="text"
                    class="form-input"
                    bind:value={restorePath}
                    placeholder="/path/to/backup.ghostpak"
                  />
                </div>
                <div class="dm-form-group">
                  <span id="merge-mode" class="dm-form-label">Merge Mode</span>
                  <div class="dm-merge-selector" role="group" aria-labelledby="merge-mode">
                    <button
                      class="dm-merge-btn"
                      class:active={restoreMergeMode === 'Replace'}
                      aria-pressed={restoreMergeMode === 'Replace'}
                      onclick={() => restoreMergeMode = 'Replace'}
                    >Replace</button>
                    <button
                      class="dm-merge-btn"
                      class:active={restoreMergeMode === 'Merge'}
                      aria-pressed={restoreMergeMode === 'Merge'}
                      onclick={() => restoreMergeMode = 'Merge'}
                    >Merge</button>
                  </div>
                </div>
                <div class="dm-form-group">
                  <span id="restore-options" class="dm-form-label">Restore Options</span>
                  <div class="dm-restore-checks" role="group" aria-labelledby="restore-options">
                    <label class="dm-check">
                      <input type="checkbox" bind:checked={restoreConfig} />
                      <span>Configuration</span>
                    </label>
                    <label class="dm-check">
                      <input type="checkbox" bind:checked={restoreCorrections} />
                      <span>Sensor Corrections</span>
                    </label>
                    <label class="dm-check">
                      <input type="checkbox" bind:checked={restoreAlertRules} />
                      <span>Alert Rules</span>
                    </label>
                  </div>
                </div>
                <button
                  class="btn btn-primary btn-sm"
                  onclick={handleRestore}
                  disabled={restoring || !restorePath.trim()}
                >
                  {restoring ? 'Restoring...' : 'Restore'}
                </button>
                {#if restoreResult === 'success'}
                  <div class="dm-success" style="margin-top: var(--space-2);">Restore completed successfully.</div>
                {:else if restoreResult}
                  <div class="dm-error" style="margin-top: var(--space-2);">{restoreResult}</div>
                {/if}
              </div>
            </div>

            <!-- Existing Backups -->
            <div class="dm-block">
              <span class="dm-block-title">Existing Backups</span>
              {#if backupsLoading}
                <div class="loading-placeholder">Loading backups...</div>
              {:else if backups.length === 0}
                <p class="dm-block-desc">No backups found.</p>
              {:else}
                <div class="dm-backup-list">
                  {#each backups as bk}
                    <div class="dm-backup-item">
                      <div class="dm-backup-info">
                        <span class="dm-backup-name">{formatBackupFilename(bk.archive_path)}</span>
                        <span class="dm-backup-meta">
                          {formatBytes(bk.db_size_bytes)} &middot;
                          {formatTimestamp(bk.created_at)} &middot;
                          {bk.snapshot_count.toLocaleString()} snapshots,
                          {bk.sensor_reading_count.toLocaleString()} readings,
                          {bk.alert_count.toLocaleString()} alerts
                        </span>
                      </div>
                      <button
                        class="btn btn-sm btn-danger"
                        onclick={() => handleDeleteBackup(formatBackupFilename(bk.archive_path))}
                      >Delete</button>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          {/snippet}
        </ConfigSection>
      </div>

      <!-- ================================================================ -->
      <!-- 5. DATABASE STATISTICS                                           -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 520ms;">
        <ConfigSection title="DATABASE STATISTICS" description="Storage metrics and maintenance actions">
          {#snippet children()}
            {#if dbStats}
              <div class="db-stats-grid">
                <InfoRow label="File Size" value={formatBytes(dbStats.file_size_bytes)} mono={true} />
                <InfoRow label="Snapshots" value={dbStats.snapshot_count.toLocaleString()} mono={true} />
                {#if fullDbStats}
                  <InfoRow label="Named Snapshots" value={fullDbStats.named_snapshot_count.toLocaleString()} mono={true} />
                {/if}
                <InfoRow label="Sensor Readings" value={dbStats.sensor_reading_count.toLocaleString()} mono={true} />
                <InfoRow label="Alerts" value={dbStats.alert_count.toLocaleString()} mono={true} />
                <InfoRow label="Benchmarks" value={dbStats.benchmark_count.toLocaleString()} mono={true} />
                {#if fullDbStats}
                  <InfoRow label="Events" value={fullDbStats.event_count.toLocaleString()} mono={true} />
                  <InfoRow label="Last VACUUM" value={fullDbStats.last_vacuum ? formatTimestamp(fullDbStats.last_vacuum) : 'Never'} mono={true} />
                {/if}
                <InfoRow label="Oldest Record" value={dbStats.oldest_record ?? 'None'} mono={true} />
                <InfoRow label="Newest Record" value={dbStats.newest_record ?? 'None'} mono={true} />
              </div>

              <div class="db-actions">
                <button class="btn btn-danger" onclick={() => showPurgeConfirm = true} disabled={purging}>
                  {#if purging}
                    <span class="btn-spinner"></span> Purging...
                  {:else}
                    Purge Old Records
                  {/if}
                </button>
                <button class="btn" onclick={handleVacuum} disabled={vacuuming}>
                  {#if vacuuming}
                    <span class="btn-spinner"></span> Vacuuming...
                  {:else}
                    Vacuum Database
                  {/if}
                </button>
              </div>

              <div class="db-actions">
                <button class="btn" onclick={handleMaintenance} disabled={maintenanceRunning}>
                  {#if maintenanceRunning}
                    <span class="btn-spinner"></span> Running Maintenance...
                  {:else}
                    Run Maintenance
                  {/if}
                </button>
              </div>

              {#if lastMaintenance}
                <div class="maintenance-report">
                  <span class="maintenance-title">Last Maintenance Report</span>
                  <div class="maintenance-stats">
                    <InfoRow label="Records Purged" value={lastMaintenance.records_purged.toLocaleString()} mono={true} />
                    <InfoRow label="Snapshots Compacted" value={lastMaintenance.snapshots_compacted.toLocaleString()} mono={true} />
                    <InfoRow label="Space Reclaimed" value={formatBytes(lastMaintenance.space_reclaimed_bytes)} mono={true} />
                    <InfoRow label="Duration" value={`${lastMaintenance.duration_ms}ms`} mono={true} />
                  </div>
                </div>
              {/if}
            {:else}
              <div class="loading-placeholder">Loading database statistics...</div>
            {/if}
          {/snippet}
        </ConfigSection>
      </div>

      <!-- ================================================================ -->
      <!-- 8. UPDATES                                                       -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 680ms;">
        <!-- UPDATES -->
        <div class="glass-panel" style="margin-bottom: var(--space-4);">
          <div class="panel-header">
            <div class="panel-title">Updates</div>
          </div>
          <div class="panel-body">
            <div style="display: flex; align-items: center; gap: var(--space-4);">
              <button class="btn btn-primary" onclick={openReleases}>View GitHub Releases</button>
              <span style="font-size: 12px; color: var(--text-tertiary);">Current version: v1.0.0</span>
            </div>
          </div>
        </div>
      </div>

      <!-- ================================================================ -->
      <!-- 9. ABOUT                                                         -->
      <!-- ================================================================ -->
      <div class="animate-in" style="animation-delay: 620ms;">
        <ConfigSection title="ABOUT" description="Application information and runtime details">
          {#snippet children()}
            <div class="about-body">
              <div class="about-logo-block">
                <span class="about-logo-text">GhostOps</span>
                <span class="about-version">v1.0.0</span>
              </div>
              <p class="about-tagline">Unified Endpoint Intelligence Platform</p>
              <div class="about-tech-stack">
                <span class="tag tag-cyan">Rust</span>
                <span class="tag tag-cyan">Tauri 2.0</span>
                <span class="tag tag-cyan">SvelteKit</span>
              </div>
            </div>
            <div class="about-runtime-details">
              <InfoRow label="Runtime" value="Tauri 2.0" mono={true} />
              <InfoRow label="Webview" value="WebView2 (Windows)" mono={true} />
              <InfoRow label="Rust" value="2021 Edition" mono={true} />
            </div>
          {/snippet}
        </ConfigSection>
      </div>

    </div>
  {:else if desktop && !loadError}
    <div class="settings-loading animate-in">
      <div class="loading-spinner"></div>
      <span>Loading configuration...</span>
    </div>
  {/if}
</div>

<!-- ====================================================================== -->
<!-- RESET DEFAULTS CONFIRMATION MODAL                                      -->
<!-- ====================================================================== -->
{#if showResetConfirm}
  <dialog class="modal modal-sm" use:modal={() => showResetConfirm = false} aria-labelledby="reset-to-defaults-title">
    <div class="modal-header">
      <span id="reset-to-defaults-title" class="modal-title">Reset to Defaults</span>
    </div>
    <div class="modal-body">
      <p style="color: var(--text-secondary); font-size: var(--text-sm);">
        This will reset all configuration values to their factory defaults. Your database and collected data will not be affected.
      </p>
    </div>
    <div class="modal-footer">
      <button class="btn" onclick={() => showResetConfirm = false}>Cancel</button>
      <button class="btn btn-danger" onclick={resetDefaults}>Reset All Settings</button>
    </div>
  </dialog>
{/if}

<!-- ====================================================================== -->
<!-- PURGE CONFIRMATION MODAL                                               -->
<!-- ====================================================================== -->
{#if showPurgeConfirm}
  <dialog class="modal modal-sm" use:modal={() => showPurgeConfirm = false} aria-labelledby="purge-old-records-title">
    <div class="modal-header">
      <span id="purge-old-records-title" class="modal-title">Purge Old Records</span>
    </div>
    <div class="modal-body">
      <p style="color: var(--text-secondary); font-size: var(--text-sm);">
        This will permanently delete records older than the configured retention period ({config?.history_retention_days ?? '?'} days). This action cannot be undone.
      </p>
    </div>
    <div class="modal-footer">
      <button class="btn" onclick={() => showPurgeConfirm = false}>Cancel</button>
      <button class="btn btn-danger" onclick={handlePurge} disabled={purging}>
        {#if purging}
          Purging...
        {:else}
          Purge Records
        {/if}
      </button>
    </div>
  </dialog>
{/if}

<!-- ====================================================================== -->
<!-- WEBHOOK EDIT MODAL                                                      -->
<!-- ====================================================================== -->
{#if editingWebhook}
  <dialog class="modal modal-sm" use:modal={() => { editingWebhook = null; showAddWebhook = false; }} aria-labelledby="webhook-title">
    <div class="modal-header">
      <span id="webhook-title" class="modal-title">{showAddWebhook ? 'Add Webhook' : 'Edit Webhook'}</span>
    </div>
    <div class="modal-body">
      <div class="form-group">
        <label class="form-label" for="wh-name">Name</label>
        <input id="wh-name" type="text" class="form-input" bind:value={editingWebhook.name} placeholder="e.g. Slack #ops-alerts" />
      </div>
      <div class="form-group">
        <label class="form-label" for="wh-url">URL</label>
        <input id="wh-url" type="text" class="form-input" bind:value={editingWebhook.url} placeholder="https://hooks.slack.com/..." />
      </div>
      <div class="form-group">
        <label class="form-label" for="wh-type">Type</label>
        <select id="wh-type" class="config-select" bind:value={editingWebhook.webhook_type}>
          <option value="Slack">Slack</option>
          <option value="Discord">Discord</option>
          <option value="PagerDuty">PagerDuty</option>
          <option value="MsTeams">MS Teams</option>
          <option value="GenericHttp">Generic HTTP</option>
        </select>
      </div>
      <div class="form-group">
        <label class="form-label" for="wh-severity">Min Severity</label>
        <select id="wh-severity" class="config-select" bind:value={editingWebhook.min_severity}>
          <option value="Info">Info</option>
          <option value="Warning">Warning</option>
          <option value="Critical">Critical</option>
          <option value="Emergency">Emergency</option>
        </select>
      </div>
      <div class="form-group">
        <label class="form-label" for="wh-secret">Secret (optional)</label>
        <input id="wh-secret" type="password" class="form-input" bind:value={editingWebhook.secret} placeholder="HMAC signing secret" />
      </div>
      <div class="form-group">
        <label class="form-label" for="wh-cooldown">Cooldown (seconds)</label>
        <input id="wh-cooldown" type="number" class="form-input" bind:value={editingWebhook.cooldown_seconds} min="0" max="86400" />
      </div>
    </div>
    <div class="modal-footer">
      <button class="btn" onclick={() => { editingWebhook = null; showAddWebhook = false; }}>Cancel</button>
      <button class="btn btn-primary" onclick={() => editingWebhook && handleSaveWebhook(editingWebhook)} disabled={!editingWebhook?.name || !editingWebhook?.url}>
        Save
      </button>
    </div>
  </dialog>
{/if}

<style>
  /* -- Page Layout -------------------------------------------------------- */

  .page-settings {
    position: relative;
    z-index: 1;
    max-width: 940px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
    padding-bottom: var(--space-8);
  }

  /* -- Page Header -------------------------------------------------------- */

  .settings-page-header {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: center;
    justify-content: space-between;
    padding-bottom: var(--space-4);
    border-bottom: 1px solid var(--border-subtle);
  }

  .settings-page-title {
    font: 600 var(--text-lg)/1.2 var(--font-display);
  }

  .settings-sections :global(.config-section-title) {
    font: 600 var(--text-md)/1.4 var(--font-display);
    letter-spacing: 0.01em;
    color: var(--text-primary);
  }

  .settings-sections :global(.config-section-gradient) {
    display: none;
  }

  /* -- Sections Container ------------------------------------------------- */

  .settings-sections {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  /* -- Custom config-field styling (for inline custom fields) ------------- */

  .config-field {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    padding: var(--space-3) 0;
    border-bottom: 1px solid var(--border-subtle);
  }

  .config-field:last-child {
    border-bottom: none;
  }

  .config-field-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }

  .config-field-label {
    font-size: 14px;
    font-weight: 600;
    color: var(--text-primary);
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .config-field-desc {
    font-size: 12px;
    color: var(--text-tertiary);
    line-height: 1.4;
  }

  .config-field-control {
    flex-shrink: 0;
  }

  /* -- Save Indicator ----------------------------------------------------- */

  .save-indicator {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 10px;
    font-family: var(--font-mono);
    transition: opacity var(--duration-fast) var(--ease-smooth);
  }

  .save-indicator.saving {
    color: var(--amber);
  }

  .save-indicator.saved {
    color: var(--green);
  }

  .save-indicator.error {
    color: var(--red);
  }

  /* -- Token Input Row ---------------------------------------------------- */

  .token-input-row {
    display: flex;
    gap: var(--space-2);
    align-items: center;
  }

  .token-input {
    width: 180px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-default);
    background: var(--glass-bg);
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: 13px;
    outline: none;
    transition: border-color var(--duration-fast) var(--ease-smooth),
                box-shadow var(--duration-fast) var(--ease-smooth);
  }

  .token-input:focus {
    border-color: var(--cyan);
    box-shadow: 0 0 0 3px rgba(131, 238, 213, 0.1);
  }

  .btn-eye {
    width: 36px;
    height: 36px;
    padding: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-default);
    background: var(--glass-bg);
    color: var(--text-secondary);
    cursor: pointer;
    transition: all var(--duration-fast) var(--ease-smooth);
  }

  .btn-eye:hover {
    border-color: var(--cyan);
    color: var(--cyan);
  }

  /* -- Read-Only Value ---------------------------------------------------- */

  .readonly-value {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--text-tertiary);
    padding: var(--space-2) var(--space-3);
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    user-select: all;
    max-width: 300px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* -- Database Stats Grid ------------------------------------------------ */

  .db-stats-grid {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .db-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    padding-top: var(--space-4);
    margin-top: var(--space-4);
    border-top: 1px solid var(--border-subtle);
  }

  /* -- Button Spinner ----------------------------------------------------- */

  .btn-spinner {
    display: inline-block;
    width: 12px;
    height: 12px;
    border: 2px solid rgba(255, 255, 255, 0.3);
    border-top-color: currentColor;
    border-radius: 50%;
    animation: spin 800ms linear infinite;
    vertical-align: middle;
    margin-right: 4px;
  }

  /* -- About Section ------------------------------------------------------ */

  .about-body {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-6) var(--space-4) var(--space-2);
  }

  .about-logo-block {
    display: flex;
    align-items: baseline;
    gap: var(--space-3);
  }

  .about-logo-text {
    font-family: var(--font-display);
    font-size: var(--text-3xl);
    font-weight: 900;
    background: var(--gradient-neon);
    -webkit-background-clip: text;
    -webkit-text-fill-color: transparent;
    background-clip: text;
  }

  .about-version {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--text-tertiary);
  }

  .about-tagline {
    font-size: var(--text-sm);
    color: var(--text-secondary);
    text-align: center;
  }

  .about-tech-stack {
    display: flex;
    gap: var(--space-2);
    margin-top: var(--space-2);
  }

  .about-runtime-details {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding-top: var(--space-3);
    margin-top: var(--space-2);
    border-top: 1px solid var(--border-subtle);
  }

  /* -- Loading State ------------------------------------------------------ */

  .settings-loading {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    padding: var(--space-12);
    color: var(--text-tertiary);
    font-size: var(--text-sm);
  }

  .loading-spinner {
    width: 20px;
    height: 20px;
    border: 2px solid var(--border-subtle);
    border-top-color: var(--cyan);
    border-radius: 50%;
    animation: spin 800ms linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .loading-placeholder {
    color: var(--text-tertiary);
    font-size: var(--text-sm);
    font-style: italic;
    padding: var(--space-4) 0;
  }

  /* -- Error State -------------------------------------------------------- */

  .settings-error {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    background: rgba(239, 68, 68, 0.08);
    border: 1px solid rgba(239, 68, 68, 0.2);
    border-radius: var(--radius-lg);
    font-size: var(--text-sm);
    color: var(--red);
  }

  .error-icon {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: rgba(239, 68, 68, 0.15);
    color: var(--red);
    display: flex;
    align-items: center;
    justify-content: center;
    font-weight: 700;
    font-size: var(--text-xs);
    flex-shrink: 0;
  }

  /* -- Config Select (for severity dropdown) ------------------------------ */

  .config-select {
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-default);
    background: var(--glass-bg);
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: 13px;
    outline: none;
    cursor: pointer;
    transition: border-color var(--duration-fast) var(--ease-smooth);
  }

  .config-select:focus {
    border-color: var(--cyan);
    box-shadow: 0 0 0 3px rgba(131, 238, 213, 0.1);
  }

  /* -- Maintenance Report ------------------------------------------------- */

  .maintenance-report {
    margin-top: var(--space-4);
    padding: var(--space-3);
    background: rgba(131, 238, 213, 0.04);
    border: 1px solid rgba(131, 238, 213, 0.15);
    border-radius: var(--radius-md);
  }

  .maintenance-title {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--cyan);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    display: block;
    margin-bottom: var(--space-2);
  }

  .maintenance-stats {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  /* -- Phase 8: Webhooks -------------------------------------------------- */

  .webhook-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .webhook-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--space-3);
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }

  .webhook-item-info {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .webhook-item-header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .webhook-name {
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-primary);
  }

  .webhook-item-meta {
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    padding-left: 16px;
  }

  .webhook-item-actions {
    display: flex;
    gap: var(--space-1);
  }

  .no-webhooks {
    font-size: var(--text-sm);
    color: var(--text-tertiary);
    padding: var(--space-3) 0;
  }

  .webhook-test-result {
    margin-top: var(--space-3);
    padding: var(--space-3);
    border-radius: var(--radius-md);
    font-size: var(--text-sm);
    background: rgba(239, 68, 68, 0.08);
    border: 1px solid rgba(239, 68, 68, 0.2);
    color: var(--red);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .webhook-test-result.success {
    background: rgba(131, 238, 213, 0.05);
    border-color: rgba(131, 238, 213, 0.15);
    color: var(--cyan);
  }

  .webhook-test-body {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    opacity: 0.7;
    word-break: break-all;
  }

  .webhook-actions {
    padding-top: var(--space-3);
    margin-top: var(--space-3);
    border-top: 1px solid var(--border-subtle);
  }

  .webhook-log {
    margin-top: var(--space-4);
    padding-top: var(--space-3);
    border-top: 1px solid var(--border-subtle);
  }

  .webhook-log-title {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    display: block;
    margin-bottom: var(--space-2);
  }

  .webhook-log-table {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .webhook-log-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-1) var(--space-2);
    font-size: var(--text-xs);
    font-family: var(--font-mono);
  }

  .wl-time { color: var(--text-tertiary); width: 80px; }
  .wl-name { color: var(--text-secondary); flex: 1; }
  .wl-status { flex-shrink: 0; }
  .wl-success { color: var(--green); }
  .wl-fail { color: var(--red); }

  /* -- Phase 8: Security -------------------------------------------------- */

  .security-block {
    padding: var(--space-3) 0;
    border-bottom: 1px solid var(--border-subtle);
  }

  .security-block:last-child {
    border-bottom: none;
  }

  .security-block-title {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--cyan);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    display: block;
    margin-bottom: var(--space-2);
  }

  .security-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--space-1) 0;
    font-size: var(--text-sm);
  }

  .security-label { color: var(--text-secondary); }
  .security-value {
    color: var(--text-primary);
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .security-value.mono { font-family: var(--font-mono); font-size: var(--text-xs); }
  .security-value.expiring { color: var(--amber); }

  .security-actions {
    padding-top: var(--space-3);
    display: flex;
    gap: var(--space-2);
  }

  .new-token-display {
    margin-top: var(--space-2);
    padding: var(--space-3);
    background: rgba(131, 238, 213, 0.05);
    border: 1px solid rgba(131, 238, 213, 0.15);
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .new-token-label {
    font-size: var(--text-xs);
    color: var(--cyan);
    font-weight: 600;
  }

  .new-token-value {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--text-primary);
    word-break: break-all;
    user-select: all;
  }

  .form-group {
    margin-bottom: var(--space-3);
  }

  .form-label {
    display: block;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-primary);
    margin-bottom: var(--space-1);
  }

  .form-input {
    width: 100%;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-default);
    background: var(--glass-bg);
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: 13px;
    outline: none;
    box-sizing: border-box;
  }

  .form-input:focus {
    border-color: var(--cyan);
    box-shadow: 0 0 0 3px rgba(131, 238, 213, 0.1);
  }

  .btn-sm {
    font-size: var(--text-xs);
    padding: 4px 10px;
  }

  .tag-sm {
    font-size: 10px;
    padding: 1px 6px;
  }

  /* -- Phase 10: Health Weights ------------------------------------------- */

  .hw-desc {
    font-size: var(--text-sm);
    color: var(--text-secondary);
    margin-bottom: var(--space-4);
    line-height: 1.5;
  }

  .hw-sliders {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .hw-slider-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .hw-slider-label {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--text-secondary);
    width: 80px;
    flex-shrink: 0;
  }

  .hw-range {
    flex: 1;
    accent-color: var(--cyan);
    height: 4px;
  }

  .hw-slider-value {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--cyan);
    width: 48px;
    text-align: right;
    flex-shrink: 0;
  }

  .hw-summary {
    margin-top: var(--space-4);
    padding-top: var(--space-3);
    border-top: 1px solid var(--border-subtle);
  }

  .hw-sum-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .hw-sum-label {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .hw-sum-value {
    font-family: var(--font-mono);
    font-size: var(--text-lg);
    font-weight: 700;
  }

  .hw-sum-ok { color: var(--green); }
  .hw-sum-warn { color: var(--amber); }

  .hw-sum-hint {
    display: block;
    margin-top: var(--space-1);
    font-size: var(--text-xs);
    color: var(--amber);
  }

  .hw-actions {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    margin-top: var(--space-3);
  }

  .hw-save-ok {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--green);
    font-weight: 600;
  }

  .hw-save-err {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--red);
  }

  /* -- Phase 10: Data Management ------------------------------------------ */

  .dm-block {
    padding: var(--space-4) 0;
    border-bottom: 1px solid var(--border-subtle);
  }

  .dm-block:last-child {
    border-bottom: none;
  }

  .dm-block-title {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--cyan);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    display: block;
    margin-bottom: var(--space-2);
  }

  .dm-block-desc {
    font-size: var(--text-sm);
    color: var(--text-tertiary);
    margin-bottom: var(--space-3);
  }

  .dm-backup-action {
    margin-bottom: var(--space-3);
  }

  .dm-progress-bar {
    height: 6px;
    background: rgba(255, 255, 255, 0.06);
    border-radius: 3px;
    overflow: hidden;
    margin-top: var(--space-2);
  }

  .dm-progress-fill {
    height: 100%;
    background: var(--cyan);
    border-radius: 3px;
    transition: width 300ms var(--ease-smooth);
  }

  .dm-progress-label {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    display: block;
    margin-top: var(--space-1);
  }

  .dm-success {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--green);
    margin-top: var(--space-2);
    padding: var(--space-2) var(--space-3);
    background: rgba(16, 185, 129, 0.08);
    border: 1px solid rgba(16, 185, 129, 0.2);
    border-radius: var(--radius-md);
  }

  .dm-success code {
    color: var(--green);
    background: rgba(16, 185, 129, 0.1);
    padding: 1px 6px;
    border-radius: 3px;
  }

  .dm-error {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--red);
    margin-top: var(--space-2);
    padding: var(--space-2) var(--space-3);
    background: rgba(239, 68, 68, 0.08);
    border: 1px solid rgba(239, 68, 68, 0.2);
    border-radius: var(--radius-md);
  }

  .dm-restore-form {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .dm-form-group {
    margin-bottom: var(--space-2);
  }

  .dm-form-label {
    display: block;
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    margin-bottom: var(--space-1);
  }

  .dm-merge-selector {
    display: flex;
    gap: var(--space-1);
  }

  .dm-merge-btn {
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-secondary);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    cursor: pointer;
    transition: all 150ms var(--ease-smooth);
  }

  .dm-merge-btn.active {
    border-color: var(--cyan);
    background: rgba(131, 238, 213, 0.08);
    color: var(--cyan);
  }

  .dm-merge-btn:hover {
    border-color: rgba(131, 238, 213, 0.3);
  }

  .dm-restore-checks {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
  }

  .dm-check {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    font-size: var(--text-sm);
    color: var(--text-secondary);
    cursor: pointer;
  }

  .dm-check input[type="checkbox"] {
    accent-color: var(--cyan);
    width: 14px;
    height: 14px;
  }

  .dm-backup-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .dm-backup-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--space-2) var(--space-3);
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }

  .dm-backup-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }

  .dm-backup-name {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dm-backup-meta {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
  }

  .dm-stats-grid {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .dm-stat-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--space-1) 0;
    font-size: var(--text-sm);
  }

  .dm-stat-label {
    color: var(--text-secondary);
  }

  .dm-stat-value {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--text-primary);
    font-weight: 600;
  }
</style>
