import { writable } from 'svelte/store';
import type { GhostConfig, ApiStatus } from '$types/ghost';
import { getApiStatus, getConfig } from '$api/tauri';

export const config = writable<GhostConfig>({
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
  db_path: 'ghostops.db',
  compaction_threshold_days: 7,
  notification_prefs: {
    enabled: true,
    min_severity: 'Warning',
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
    max_concurrent_connections: 50,
    peer_offline_threshold_secs: 90,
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
});

export const apiStatus = writable<ApiStatus | null>(null);

export async function loadConfig(): Promise<GhostConfig | null> {
  try {
    const cfg = await getConfig();
    config.set(cfg);
    return cfg;
  } catch (err) {
    console.error('[GhostOps] Failed to load config:', err);
    return null;
  }
}

export async function loadApiStatus() {
  try {
    const status = await getApiStatus();
    apiStatus.set(status);
  } catch (err) {
    console.error('[GhostOps] Failed to load API status:', err);
  }
}
