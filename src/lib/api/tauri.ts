import { invoke } from '@tauri-apps/api/core';
import type {
  SystemSnapshot, CpuInfo, CpuMetrics, GpuInfo, GpuMetrics,
  MemoryMetrics, DiskInfo, DiskMetrics, NetworkInterface,
  NetworkMetrics, SensorReading, ProcessInfo, BatteryInfo,
  AlertRule, Alert, ApiStatus, BenchmarkResult, GhostConfig,
  ExportRecord, DbStats, ProcessNode, MaintenanceReport,
  FleetPeer, FleetSnapshot, FleetAlert, WebhookConfig, WebhookLogEntry, TlsStatus,
  // Phase 10 types
  NamedSnapshot, NamedSnapshotSummary, SnapshotComparison,
  EndpointHealthScore, SubsystemWeightConfig,
  InstalledProgram, DriverInfo, ServiceInfo, StartupEntry,
  UsbDevice, MonitorInfo, AudioEndpoint,
  SensorCorrection, ExportSchedule,
  SystemEvent, EventSummary, ThermalPrediction,
  BenchmarkBaseline, ReferenceScore,
  BackupManifest, BackupJobStatus, DatabaseStats,
  RateLimitConfig, SecurityPosture
} from '$types/ghost';

export class GhostApiError extends Error {
  constructor(public command: string, public detail: string) {
    super(`[GhostOps] ${command}: ${detail}`);
    this.name = 'GhostApiError';
  }
}

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

async function ghost<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    throw new GhostApiError(command, 'Open the GhostOps desktop app to use this feature.');
  }
  try {
    return await invoke<T>(command, args);
  } catch (err) {
    throw new GhostApiError(command, String(err));
  }
}

// A browser can read telemetry over the local API. Native builds always use IPC.
async function readTelemetry<T>(path: string, timeout = 4000): Promise<T> {
  const response = await fetch(`http://127.0.0.1:7700/api/v1/${path}`, {
    cache: 'no-store',
    signal: AbortSignal.timeout(timeout)
  });
  if (!response.ok) throw new GhostApiError(path, `HTTP ${response.status}`);
  const json = await response.json();
  if (!json.success || json.data == null) {
    throw new GhostApiError(path, json.error ?? 'No telemetry data');
  }
  return json.data as T;
}

// Telemetry Queries
export const getSnapshot = async (): Promise<SystemSnapshot> => {
  if (isTauri()) return ghost<SystemSnapshot>('get_snapshot');
  const data = await readTelemetry<SystemSnapshot>('snapshot', 1200);
  const lists = [data.gpu_info, data.gpu_metrics, data.disks, data.disk_metrics,
    data.networks, data.network_metrics, data.sensors, data.processes];
  if (!Number.isFinite(Date.parse(data.timestamp)) || !data.identity || !data.cpu_info ||
      !data.cpu_metrics || !data.memory || !lists.every(Array.isArray)) {
    throw new GhostApiError('get_snapshot', 'Incomplete telemetry data');
  }
  return data;
};
export const getCpuInfo = () => ghost<{ info: CpuInfo; metrics: CpuMetrics }>('get_cpu_info');
export const getGpuInfo = () => ghost<{ gpus: GpuInfo[]; metrics: GpuMetrics[] }>('get_gpu_info');
export const getMemoryInfo = () => ghost<MemoryMetrics>('get_memory_info');
export const getDiskInfo = () => ghost<{ disks: DiskInfo[]; metrics: DiskMetrics[] }>('get_disk_info');
export const getNetworkInfo = () => ghost<{ interfaces: NetworkInterface[]; metrics: NetworkMetrics[] }>('get_network_info');
export const getSensors = () => ghost<SensorReading[]>('get_sensors');
export const getProcesses = () => ghost<ProcessInfo[]>('get_processes');
export const getBatteryInfo = () => ghost<BatteryInfo | null>('get_battery_info');

// Alert Queries
export const getAlertRules = () => ghost<AlertRule[]>('get_alert_rules');
export const getAlerts = () => ghost<import('$types/ghost').Alert[]>('get_alerts');

// Sensor History
export const getSensorHistory = async (sensorId: string, hours: number) => {
  if (isTauri()) return ghost<SensorReading[]>('get_sensor_history', { sensorId, hours });
  const query = new URLSearchParams({
    sensor_id: sensorId, since: new Date(Date.now() - hours * 3_600_000).toISOString()
  });
  const data = await readTelemetry<{ records: SensorReading[] }>(`history/sensors?${query}`);
  return data.records;
};

// Export
export const exportReport = (format: string, title: string) =>
  ghost<string>('export_report', { format, title });

// Benchmarks
export const runBenchmark = (testType: string, durationSecs: number) =>
  ghost<BenchmarkResult>('run_benchmark', { testType, durationSecs });

// API Status
export const getApiStatus = () => ghost<ApiStatus>('get_api_status');

// Config
export const getConfig = () => ghost<GhostConfig>('get_config');
export const updateConfig = (key: string, value: unknown) =>
  ghost<boolean>('update_config', { key, value });

// Alert CRUD
export const createAlertRule = (
  name: string, sensorCategory: string, condition: string,
  threshold: number, severity: string, cooldownSecs: number
) => ghost<AlertRule>('create_alert_rule', {
  name, sensorCategory, condition, threshold, severity, cooldownSecs
});

export const deleteAlertRule = (ruleId: string) =>
  ghost<boolean>('delete_alert_rule', { ruleId });

export const toggleAlertRule = (ruleId: string, enabled: boolean) =>
  ghost<boolean>('toggle_alert_rule', { ruleId, enabled });

export const acknowledgeAlert = (alertId: string) =>
  ghost<boolean>('acknowledge_alert', { alertId });

export const getActiveAlerts = () => ghost<Alert[]>('get_active_alerts');
export const getAlertHistory = (hours: number) =>
  ghost<Alert[]>('get_alert_history', { hours });

// Benchmarks
export const getBenchmarkHistory = () =>
  ghost<BenchmarkResult[]>('get_benchmark_history');

// Export History
export const getExportHistory = () =>
  ghost<ExportRecord[]>('get_export_history');

// DB Stats
export const getDbStats = () => ghost<DbStats>('get_db_stats');

// Phase 7: Process Tree
export const getProcessTree = () =>
  ghost<ProcessNode[]>('get_process_tree');

// Phase 7: Autostart
export const getAutostartEnabled = () =>
  ghost<boolean>('get_autostart_enabled');

export const setAutostartEnabled = (enabled: boolean) =>
  ghost<boolean>('set_autostart_enabled', { enabled });

// Phase 7: Maintenance
export const runMaintenance = () =>
  ghost<MaintenanceReport>('run_maintenance');

// Phase 8: Fleet
export const getFleetPeers = () =>
  ghost<FleetPeer[]>('get_fleet_peers');

export const addFleetPeer = (address: string, authToken: string | null, useTls: boolean) =>
  ghost<FleetPeer>('add_fleet_peer', { address, authToken, useTls });

export const removeFleetPeer = (peerId: string) =>
  ghost<boolean>('remove_fleet_peer', { peerId });

export const toggleFleetPeer = (peerId: string, enabled: boolean) =>
  ghost<boolean>('toggle_fleet_peer', { peerId, enabled });

export const getFleetSnapshot = () =>
  ghost<FleetSnapshot>('get_fleet_snapshot');

export const getFleetAlerts = () =>
  ghost<FleetAlert[]>('get_fleet_alerts');

export const getPeerSnapshot = (peerId: string) =>
  ghost<SystemSnapshot>('get_peer_snapshot', { peerId });

// Phase 8: Webhooks
export const getWebhookConfigs = () =>
  ghost<WebhookConfig[]>('get_webhook_configs');

export const saveWebhookConfig = (config: WebhookConfig) =>
  ghost<boolean>('save_webhook_config', { config });

export const deleteWebhook = (id: string) =>
  ghost<boolean>('delete_webhook', { id });

export const testWebhook = (id: string) =>
  ghost<{ status_code: number; response: string }>('test_webhook', { id });

export const getWebhookLog = () =>
  ghost<WebhookLogEntry[]>('get_webhook_log');

// Phase 8: TLS / Security
export const getTlsStatus = () =>
  ghost<TlsStatus>('get_tls_status');

export const getSecurityPosture = async (forceRefresh = false): Promise<SecurityPosture> => {
  if (!isTauri()) {
    const resp = await fetch('http://127.0.0.1:7700/api/v1/security/posture');
    if (!resp.ok) {
      throw new GhostApiError('get_security_posture', `HTTP ${resp.status} (dev REST fallback)`);
    }
    const json = await resp.json();
    if (!json.success || !json.data) {
      throw new GhostApiError('get_security_posture', json.error ?? 'No security posture data');
    }
    return json.data as SecurityPosture;
  }
  return ghost<SecurityPosture>('get_security_posture', { forceRefresh });
};

export const regenerateTlsCert = () =>
  ghost<{ cert_path: string; key_path: string }>('regenerate_tls_cert');

export const rotateApiToken = () =>
  ghost<{ token: string }>('rotate_api_token');

// ── Phase 10: Named Snapshots ──

export const captureNamedSnapshot = (
  name: string,
  description: string | null,
  tags: string[],
  includeSoftware: boolean,
  includeDrivers: boolean,
  includeServices: boolean,
  includeDevices: boolean,
  includeEvents: boolean,
  eventLogHours: number | null
) => ghost<NamedSnapshot>('capture_named_snapshot', {
  name, description, tags,
  includeSoftware, includeDrivers, includeServices,
  includeDevices, includeEvents, eventLogHours
});

export const listNamedSnapshots = (
  tagFilter?: string | null,
  since?: string | null,
  until?: string | null,
  limit?: number | null
) => ghost<NamedSnapshotSummary[]>('list_named_snapshots', {
  tagFilter: tagFilter ?? null,
  since: since ?? null,
  until: until ?? null,
  limit: limit ?? null
});

export const getNamedSnapshot = (id: string) =>
  ghost<NamedSnapshot>('get_named_snapshot', { id });

export const updateNamedSnapshot = (
  id: string, name: string, description: string | null, tags: string[]
) => ghost<void>('update_named_snapshot', { id, name, description, tags });

export const deleteNamedSnapshot = (id: string) =>
  ghost<void>('delete_named_snapshot', { id });

export const compareSnapshots = (snapshotA: string, snapshotB: string) =>
  ghost<SnapshotComparison>('compare_snapshots', { snapshotA, snapshotB });

export const exportNamedSnapshot = (id: string, format: string) =>
  ghost<string>('export_named_snapshot', { id, format });

// ── Phase 10: Health Score ──

export const getHealthScore = () =>
  ghost<EndpointHealthScore>('get_health_score');

export const getHealthHistory = (since?: string | null, limit?: number | null) =>
  ghost<EndpointHealthScore[]>('get_health_history', {
    since: since ?? null, limit: limit ?? null
  });

export const getHealthWeights = () =>
  ghost<SubsystemWeightConfig>('get_health_weights');

export const updateHealthWeights = (weights: SubsystemWeightConfig) =>
  ghost<void>('update_health_weights', { weights });

// ── Phase 10: Software & Device Inventory ──

export const getInstalledSoftware = () =>
  ghost<InstalledProgram[]>('get_installed_software');

export const getLoadedDrivers = () =>
  ghost<DriverInfo[]>('get_loaded_drivers');

export const getSystemServices = () =>
  ghost<ServiceInfo[]>('get_system_services');

export const getStartupEntries = () =>
  ghost<StartupEntry[]>('get_startup_entries');

export const getUsbDevices = () =>
  ghost<UsbDevice[]>('get_usb_devices');

export const getMonitors = () =>
  ghost<MonitorInfo[]>('get_monitors');

export const getAudioEndpoints = () =>
  ghost<AudioEndpoint[]>('get_audio_endpoints');

export const refreshInventory = () =>
  ghost<void>('refresh_inventory');

// ── Phase 10: Sensor Corrections ──

export const getSensorCorrections = () =>
  ghost<SensorCorrection[]>('get_sensor_corrections');

export const setSensorCorrection = (
  sensorId: string, offset: number, scaleFactor: number | null,
  labelOverride: string | null, notes: string | null
) => ghost<void>('set_sensor_correction', {
  sensorId, offset, scaleFactor, labelOverride, notes
});

export const removeSensorCorrection = (sensorId: string) =>
  ghost<void>('remove_sensor_correction', { sensorId });

// ── Phase 10: Export Schedules ──

export const getExportSchedules = () =>
  ghost<ExportSchedule[]>('get_export_schedules');

export const createExportSchedule = (schedule: Partial<ExportSchedule>) =>
  ghost<ExportSchedule>('create_export_schedule', { schedule });

export const updateExportSchedule = (id: string, schedule: Partial<ExportSchedule>) =>
  ghost<void>('update_export_schedule', { id, schedule });

export const deleteExportSchedule = (id: string) =>
  ghost<void>('delete_export_schedule', { id });

export const runExportSchedule = (id: string) =>
  ghost<string>('run_export_schedule', { id });

// ── Phase 10: System Events ──

export const getSystemEvents = (
  since?: string | null, level?: string | null,
  source?: string | null, limit?: number | null
) => ghost<SystemEvent[]>('get_system_events', {
  since: since ?? null, level: level ?? null,
  source: source ?? null, limit: limit ?? null
});

export const getEventSummary = () =>
  ghost<EventSummary>('get_event_summary');

// ── Phase 10: Thermal Predictions ──

export const getThermalPredictions = () =>
  ghost<ThermalPrediction[]>('get_thermal_predictions');

// ── Phase 10: Benchmark Baselines ──

export const getBenchmarkBaselines = () =>
  ghost<BenchmarkBaseline[]>('get_benchmark_baselines');

export const createBenchmarkBaseline = (
  name: string, scoresJson: string, contextJson: string
) => ghost<BenchmarkBaseline>('create_benchmark_baseline', {
  name, scoresJson, contextJson
});

export const activateBaseline = (id: string) =>
  ghost<void>('activate_baseline', { id });

export const deleteBaseline = (id: string) =>
  ghost<void>('delete_baseline', { id });

export const getReferenceScores = () =>
  ghost<ReferenceScore[]>('get_reference_scores');

// ── Phase 10: Database Management ──

export const createBackup = () =>
  ghost<BackupManifest>('create_backup');

export const listBackups = () =>
  ghost<BackupManifest[]>('list_backups');

export const restoreBackup = (
  sourcePath: string, mergeMode: string,
  restoreConfig: boolean, restoreCorrections: boolean, restoreAlertRules: boolean
) => ghost<void>('restore_backup', {
  sourcePath, mergeMode, restoreConfig, restoreCorrections, restoreAlertRules
});

export const getBackupStatus = () =>
  ghost<BackupJobStatus>('get_backup_status');

export const deleteBackup = (filename: string) =>
  ghost<void>('delete_backup', { filename });

export const getDatabaseStatsFull = () =>
  ghost<DatabaseStats>('get_database_stats_full');

// ── Phase 10: Rate Limiting ──

export const getRateLimitConfig = () =>
  ghost<RateLimitConfig>('get_rate_limit_config');

export const updateRateLimitConfig = (config: RateLimitConfig) =>
  ghost<void>('update_rate_limit_config', { config });
