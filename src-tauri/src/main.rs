#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ghostops::backup::BackupManager;
use ghostops::benchmarks::BenchmarkSuite;
use ghostops::config_watcher::ConfigWatcher;
use ghostops::export::ExportEngine;
use ghostops::health_score::HealthScoreEngine;
use ghostops::inventory::InventoryCollector;
use ghostops::notifications;
use ghostops::rate_limit::RateLimiter;
use ghostops::storage::retention::RetentionManager;
use ghostops::thermal::ThermalPredictor;
use ghostops::*;
use ghostops::build_process_tree;
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::Manager;
use tracing_subscriber::EnvFilter;

// ── Application State ──

struct AppState {
    engine: Arc<GhostEngine>,
    export_engine: Arc<ExportEngine>,
    benchmark_suite: Arc<BenchmarkSuite>,
    fleet_manager: Option<Arc<ghostops::fleet::FleetManager>>,
    webhook_dispatcher: Option<Arc<ghostops::webhooks::WebhookDispatcher>>,
    tls_provider: Option<Arc<parking_lot::RwLock<ghostops::tls::TlsProvider>>>,
    backup_manager: Arc<BackupManager>,
    rate_limiter: Arc<RateLimiter>,
    security_cache: Arc<parking_lot::RwLock<Option<(std::time::Instant, ghostops::security::SecurityPosture)>>>,
}

// ── IPC Commands ──

/// Return the full system snapshot as JSON.
#[tauri::command]
fn get_snapshot(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;
    serde_json::to_value(&snap).map_err(|e| e.to_string())
}

/// Return CPU static info and live metrics.
#[tauri::command]
fn get_cpu_info(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;
    Ok(json!({
        "info": snap.cpu_info,
        "metrics": snap.cpu_metrics,
    }))
}

/// Return GPU static info and live metrics for all GPUs.
#[tauri::command]
fn get_gpu_info(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;
    Ok(json!({
        "gpus": snap.gpu_info,
        "metrics": snap.gpu_metrics,
    }))
}

/// Return memory metrics.
#[tauri::command]
fn get_memory_info(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;
    serde_json::to_value(&snap.memory).map_err(|e| e.to_string())
}

/// Return disk info and disk I/O metrics.
#[tauri::command]
fn get_disk_info(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;
    Ok(json!({
        "disks": snap.disks,
        "metrics": snap.disk_metrics,
    }))
}

/// Return network interfaces and traffic metrics.
#[tauri::command]
fn get_network_info(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;
    Ok(json!({
        "interfaces": snap.networks,
        "metrics": snap.network_metrics,
    }))
}

/// Return all sensor readings from the latest snapshot.
#[tauri::command]
fn get_sensors(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;
    serde_json::to_value(&snap.sensors).map_err(|e| e.to_string())
}

/// Return the process list from the latest snapshot.
#[tauri::command]
fn get_processes(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;
    serde_json::to_value(&snap.processes).map_err(|e| e.to_string())
}

/// Return battery info (may be null on desktops without a battery).
#[tauri::command]
fn get_battery_info(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;
    serde_json::to_value(&snap.battery).map_err(|e| e.to_string())
}

/// Return the currently configured alert rules.
#[tauri::command]
fn get_alert_rules(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let rules = state.engine.alert_engine.get_rules();
    serde_json::to_value(&rules).map_err(|e| e.to_string())
}

/// Query the most recent alerts from the database.
#[tauri::command]
fn get_alerts(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let alerts = state
        .engine
        .store
        .query_alerts(None, None, None, 100)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&alerts).map_err(|e| e.to_string())
}

/// Query historical sensor readings for a given sensor over the last N hours.
#[tauri::command]
fn get_sensor_history(
    state: tauri::State<'_, AppState>,
    sensor_id: String,
    hours: f64,
) -> Result<Value, String> {
    let since = chrono::Utc::now()
        - chrono::Duration::seconds((hours * 3600.0) as i64);
    let readings = state
        .engine
        .store
        .query_sensor_history(&sensor_id, since)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&readings).map_err(|e| e.to_string())
}

/// Export a system report in the specified format (csv, xlsx, pdf, html, json).
#[tauri::command]
async fn export_report(
    state: tauri::State<'_, AppState>,
    format: String,
    title: String,
) -> Result<String, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;

    let export_format = match format.to_lowercase().as_str() {
        "csv" => ExportFormat::Csv,
        "xlsx" => ExportFormat::Xlsx,
        "pdf" => ExportFormat::Pdf,
        "html" => ExportFormat::Html,
        "json" => ExportFormat::Json,
        other => return Err(format!("Unsupported export format: {other}")),
    };

    let options = ExportOptions {
        format: export_format,
        title,
        ..ExportOptions::default()
    };

    let export_engine = state.export_engine.clone();
    let path = tokio::task::spawn_blocking(move || export_engine.export(&snap, &options))
        .await
        .map_err(|e| format!("Export task failed: {e}"))?
        .map_err(|e| e.to_string())?;

    Ok(path.to_string_lossy().to_string())
}

/// Run a benchmark test and store the result in the database.
#[tauri::command]
async fn run_benchmark(
    state: tauri::State<'_, AppState>,
    test_type: String,
    duration_secs: u64,
) -> Result<Value, String> {
    let duration = duration_secs.clamp(1, 60);
    let suite = state.benchmark_suite.clone();
    let result = tokio::task::spawn_blocking(move || suite.run(&test_type, duration))
        .await
        .map_err(|e| format!("Benchmark task failed: {e}"))?
        .map_err(|e| e.to_string())?;

    // Persist the benchmark result to the database
    state
        .engine
        .store
        .insert_benchmark_result(&result)
        .map_err(|e| e.to_string())?;

    serde_json::to_value(&result).map_err(|e| e.to_string())
}

/// Return the current API server status from config.
#[tauri::command]
fn get_api_status(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let config = state.engine.config.read();
    Ok(json!({
        "enabled": config.api_enabled,
        "port": config.api_port,
        "address": config.api_bind_address,
        "authenticated": config.api_auth_token.is_some(),
    }))
}

/// Return the full application config including all fields.
#[tauri::command]
fn get_config(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let config = state.engine.config.read().clone();
    serde_json::to_value(&config).map_err(|e| e.to_string())
}

// ── Phase 6: Alert CRUD ──

#[tauri::command]
fn create_alert_rule(
    state: tauri::State<'_, AppState>,
    name: String,
    sensor_category: String,
    condition: String,
    threshold: f64,
    severity: String,
    cooldown_secs: u64,
) -> Result<Value, String> {
    let sev = match severity.as_str() {
        "Critical" => AlertSeverity::Critical,
        "Warning" => AlertSeverity::Warning,
        "Emergency" => AlertSeverity::Emergency,
        _ => AlertSeverity::Info,
    };

    let cat = AlertCategory::parse_str(&sensor_category)
        .unwrap_or(AlertCategory::Custom);

    let cond = AlertCondition::parse_str(&condition)
        .unwrap_or(AlertCondition::GreaterThan);

    let rule = AlertRule {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        sensor_id: None,
        category: cat,
        condition: cond,
        threshold,
        severity: sev,
        enabled: true,
        cooldown_seconds: cooldown_secs,
        last_fired: None,
    };

    state.engine.alert_engine.add_rule(rule.clone());
    serde_json::to_value(&rule).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_alert_rule(
    state: tauri::State<'_, AppState>,
    rule_id: String,
) -> Result<bool, String> {
    state.engine.alert_engine.remove_rule(&rule_id);
    Ok(true)
}

#[tauri::command]
fn toggle_alert_rule(
    state: tauri::State<'_, AppState>,
    rule_id: String,
    enabled: bool,
) -> Result<bool, String> {
    state.engine.alert_engine.toggle_rule(&rule_id, enabled);
    Ok(true)
}

#[tauri::command]
fn acknowledge_alert(
    state: tauri::State<'_, AppState>,
    alert_id: String,
) -> Result<bool, String> {
    state.engine.store.acknowledge_alert(&alert_id)
        .map_err(|e| e.to_string())?;
    Ok(true)
}

#[tauri::command]
fn get_active_alerts(
    state: tauri::State<'_, AppState>,
) -> Result<Value, String> {
    let alerts = state.engine.store
        .query_alerts(None, Some(false), None, 100)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&alerts).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_alert_history(
    state: tauri::State<'_, AppState>,
    hours: u32,
) -> Result<Value, String> {
    let since = chrono::Utc::now() - chrono::Duration::hours(hours as i64);
    let alerts = state.engine.store
        .query_alerts(None, None, Some(since), 1000)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&alerts).map_err(|e| e.to_string())
}

// ── Phase 6: Benchmark History ──

#[tauri::command]
fn get_benchmark_history(
    state: tauri::State<'_, AppState>,
) -> Result<Value, String> {
    let results = state.engine.store
        .query_benchmark_results(None, 1000)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&results).map_err(|e| e.to_string())
}

// ── Phase 6: Config Update ──

#[tauri::command]
fn update_config(
    state: tauri::State<'_, AppState>,
    key: String,
    value: Value,
) -> Result<bool, String> {
    let updated_snapshot = {
        let mut config = state.engine.config.write();
        match key.as_str() {
            "polling_interval_ms" => {
                let v = value.as_u64().ok_or("Invalid polling_interval_ms")?;
                if !(250..=3_600_000).contains(&v) {
                    return Err("polling_interval_ms must be between 250 and 3600000".into());
                }
                config.polling_interval_ms = v;
            }
            "history_retention_days" => {
                let v = value.as_u64().ok_or("Invalid history_retention_days")?;
                if !(1..=3650).contains(&v) {
                    return Err("history_retention_days must be between 1 and 3650".into());
                }
                config.history_retention_days = v as u32;
            }
            "api_enabled" => {
                config.api_enabled = value.as_bool().ok_or("Invalid api_enabled")?;
            }
            "api_port" => {
                let port = value.as_u64().ok_or("Invalid api_port")?;
                if port == 0 || port > 65535 {
                    return Err("api_port must be between 1 and 65535".into());
                }
                config.api_port = port as u16;
            }
            "api_bind_address" => {
                let addr = value.as_str().ok_or("Invalid api_bind_address")?.trim();
                if addr.is_empty() {
                    return Err("api_bind_address cannot be empty".into());
                }
                config.api_bind_address = addr.to_string();
            }
            "api_auth_token" => {
                config.api_auth_token = value
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
            }
            "export_directory" => {
                config.export_directory = value.as_str().ok_or("Invalid export_directory")?.to_string();
            }
            "alerts_enabled" => {
                config.alerts_enabled = value.as_bool().ok_or("Invalid alerts_enabled")?;
            }
            "process_monitoring" => {
                config.process_monitoring = value.as_bool().ok_or("Invalid process_monitoring")?;
            }
            "max_processes_tracked" => {
                let v = value.as_u64().ok_or("Invalid max_processes_tracked")?;
                config.max_processes_tracked = (v as usize).clamp(10, 2000);
            }
            "sensor_log_interval_ms" => {
                let v = value.as_u64().ok_or("Invalid sensor_log_interval_ms")?;
                if v < 250 {
                    return Err("sensor_log_interval_ms must be >= 250".into());
                }
                config.sensor_log_interval_ms = v;
            }
            "compaction_threshold_days" => {
                let v = value.as_u64().ok_or("Invalid compaction_threshold_days")?;
                config.compaction_threshold_days = (v as u32).clamp(1, 3650);
            }
            "tray_enabled" => {
                config.tray_enabled = value.as_bool().ok_or("Invalid tray_enabled")?;
            }
            "tray_show_stats" => {
                config.tray_show_stats = value.as_bool().ok_or("Invalid tray_show_stats")?;
            }
            "minimize_to_tray" => {
                config.minimize_to_tray = value.as_bool().ok_or("Invalid minimize_to_tray")?;
            }
            "autostart_launch_minimized" => {
                config.autostart_launch_minimized = value.as_bool().ok_or("Invalid autostart_launch_minimized")?;
            }
            "notification_enabled" => {
                config.notification_prefs.enabled = value.as_bool().ok_or("Invalid notification_enabled")?;
            }
            "notification_min_severity" => {
                let s = value.as_str().ok_or("Invalid notification_min_severity")?;
                config.notification_prefs.min_severity = match s {
                    "Critical" => ghostops::AlertSeverity::Critical,
                    "Warning" => ghostops::AlertSeverity::Warning,
                    "Emergency" => ghostops::AlertSeverity::Emergency,
                    _ => ghostops::AlertSeverity::Info,
                };
            }
            "notification_sound" => {
                config.notification_prefs.sound_enabled = value.as_bool().ok_or("Invalid notification_sound")?;
            }
            "notification_dnd_start" => {
                config.notification_prefs.dnd_start_hour = match value.as_u64() {
                    Some(v) if v <= 23 => Some(v as u8),
                    Some(_) => return Err("notification_dnd_start must be 0..=23".into()),
                    None => None,
                };
            }
            "notification_dnd_end" => {
                config.notification_prefs.dnd_end_hour = match value.as_u64() {
                    Some(v) if v <= 23 => Some(v as u8),
                    Some(_) => return Err("notification_dnd_end must be 0..=23".into()),
                    None => None,
                };
            }
            _ => return Err(format!("Unknown config key: {key}")),
        }
        config.clone()
    };

    if let Ok(toml_str) = toml::to_string_pretty(&updated_snapshot) {
        let _ = std::fs::write("ghostops.toml", toml_str);
    }
    let _ = state.engine.event_tx.send(GhostEvent::ConfigReloaded);
    Ok(true)
}

// ── Phase 6: Export History ──

#[tauri::command]
fn get_export_history(
    state: tauri::State<'_, AppState>,
) -> Result<Value, String> {
    let history = state.engine.store
        .query_export_history(100)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&history).map_err(|e| e.to_string())
}

// ── Phase 6: Database Stats ──

#[tauri::command]
fn get_db_stats(
    state: tauri::State<'_, AppState>,
) -> Result<Value, String> {
    state.engine.store.get_stats()
        .map_err(|e| e.to_string())
}

// ── Phase 7: Process Tree ──

#[tauri::command]
fn get_process_tree(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;
    let tree = build_process_tree(&snap.processes);
    serde_json::to_value(&tree).map_err(|e| e.to_string())
}

// ── Phase 7: Autostart ──

#[tauri::command]
fn get_autostart_enabled(state: tauri::State<'_, AppState>) -> Result<bool, String> {
    Ok(state.engine.config.read().autostart_enabled)
}

#[tauri::command]
fn set_autostart_enabled(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;
    let autostart = app.autolaunch();
    if enabled {
        autostart.enable().map_err(|e| e.to_string())?;
    } else {
        autostart.disable().map_err(|e| e.to_string())?;
    }
    state.engine.config.write().autostart_enabled = enabled;
    Ok(true)
}

// ── Phase 7: Maintenance ──

#[tauri::command]
async fn run_maintenance(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let retention_days = state.engine.config.read().history_retention_days;
    let compaction_days = state.engine.config.read().compaction_threshold_days;
    let manager = RetentionManager::new(
        state.engine.store.clone(),
        retention_days,
        compaction_days,
    );
    let report = manager.run_maintenance().await.map_err(|e| e.to_string())?;
    serde_json::to_value(&report).map_err(|e| e.to_string())
}

// ── Phase 8: Fleet Commands ──

#[tauri::command]
async fn get_fleet_peers(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    match &state.fleet_manager {
        Some(fm) => {
            let peers = fm.get_peers();
            serde_json::to_value(&peers).map_err(|e| e.to_string())
        }
        None => Ok(json!([])),
    }
}

#[tauri::command]
async fn add_fleet_peer(
    state: tauri::State<'_, AppState>,
    address: String,
    auth_token: Option<String>,
    use_tls: bool,
) -> Result<Value, String> {
    match &state.fleet_manager {
        Some(fm) => {
            let peer = ghostops::FleetPeer {
                peer_id: uuid::Uuid::new_v4().to_string(),
                hostname: address.clone(),
                address,
                auth_required: auth_token.is_some(),
                auth_token,
                discovery_method: ghostops::DiscoveryMethod::Manual,
                status: ghostops::PeerStatus::Discovered,
                last_seen: None,
                latency_ms: None,
                version: None,
                os_info: None,
                use_tls,
                enabled: true,
                added_at: chrono::Utc::now(),
            };
            fm.add_peer(peer.clone()).await.map_err(|e| e.to_string())?;
            serde_json::to_value(&peer).map_err(|e| e.to_string())
        }
        None => Err("Fleet not enabled".to_string()),
    }
}

#[tauri::command]
async fn remove_fleet_peer(
    state: tauri::State<'_, AppState>,
    peer_id: String,
) -> Result<bool, String> {
    match &state.fleet_manager {
        Some(fm) => {
            fm.remove_peer(&peer_id).await.map_err(|e| e.to_string())?;
            Ok(true)
        }
        None => Err("Fleet not enabled".to_string()),
    }
}

#[tauri::command]
async fn toggle_fleet_peer(
    state: tauri::State<'_, AppState>,
    peer_id: String,
    enabled: bool,
) -> Result<bool, String> {
    match &state.fleet_manager {
        Some(fm) => fm.toggle_peer(&peer_id, enabled).await.map_err(|e| e.to_string()),
        None => Err("Fleet not enabled".to_string()),
    }
}

#[tauri::command]
async fn get_fleet_snapshot(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    match &state.fleet_manager {
        Some(fm) => {
            let snapshot = fm.get_fleet_snapshot().await;
            serde_json::to_value(&snapshot).map_err(|e| e.to_string())
        }
        None => Err("Fleet not enabled".to_string()),
    }
}

#[tauri::command]
async fn get_fleet_alerts(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    match &state.fleet_manager {
        Some(fm) => {
            let alerts = fm.get_fleet_alerts().await;
            serde_json::to_value(&alerts).map_err(|e| e.to_string())
        }
        None => Ok(json!([])),
    }
}

#[tauri::command]
async fn get_peer_snapshot(
    state: tauri::State<'_, AppState>,
    peer_id: String,
) -> Result<Value, String> {
    match &state.fleet_manager {
        Some(fm) => {
            let snapshot = fm.get_peer_snapshot(&peer_id).await.map_err(|e| e.to_string())?;
            serde_json::to_value(&snapshot).map_err(|e| e.to_string())
        }
        None => Err("Fleet not enabled".to_string()),
    }
}

// ── Phase 8: Webhook Commands ──

#[tauri::command]
async fn get_webhook_configs(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    state.engine.store.get_webhook_configs()
        .map(|configs| serde_json::to_value(&configs).unwrap_or_default())
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn save_webhook_config(
    state: tauri::State<'_, AppState>,
    config: ghostops::WebhookConfig,
) -> Result<bool, String> {
    ghostops::webhooks::validate_webhook_url(&config.url).map_err(|e| e.to_string())?;
    state.engine.store.insert_webhook_config(&config).map_err(|e| e.to_string())?;
    if let Some(ref wd) = state.webhook_dispatcher {
        if let Ok(all) = state.engine.store.get_webhook_configs() {
            wd.update_configs(all);
        }
    }
    Ok(true)
}

#[tauri::command]
async fn delete_webhook(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<bool, String> {
    state.engine.store.delete_webhook_config(&id).map_err(|e| e.to_string())?;
    if let Some(ref wd) = state.webhook_dispatcher {
        if let Ok(all) = state.engine.store.get_webhook_configs() {
            wd.update_configs(all);
        }
    }
    Ok(true)
}

#[tauri::command]
async fn test_webhook(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<Value, String> {
    match &state.webhook_dispatcher {
        Some(wd) => {
            let (status, body) = wd.test_webhook(&id).await.map_err(|e| e.to_string())?;
            Ok(json!({"status_code": status, "response": body}))
        }
        None => Err("Webhooks not configured".to_string()),
    }
}

#[tauri::command]
async fn get_webhook_log(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    state.engine.store.get_webhook_log(100)
        .map(|log| serde_json::to_value(&log).unwrap_or_default())
        .map_err(|e| e.to_string())
}

// ── Phase 8: TLS Commands ──

#[tauri::command]
async fn get_security_posture(
    state: tauri::State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<ghostops::security::SecurityPosture, String> {
    let force = force_refresh.unwrap_or(false);
    if !force {
        if let Some((ts, cached)) = state.security_cache.read().as_ref() {
            if ts.elapsed() < std::time::Duration::from_secs(60) {
                return Ok(cached.clone());
            }
        }
    }

    let processes = state
        .engine
        .latest_snapshot
        .read()
        .as_ref()
        .map(|s| s.processes.clone())
        .unwrap_or_default();

    let api_input = {
        let cfg = state.engine.config.read();
        let tls_enabled = state
            .tls_provider
            .as_ref()
            .is_some_and(|tp| tp.read().get_status()["enabled"].as_bool().unwrap_or(false));
        ghostops::security::ApiSecurityInput {
            api_enabled: cfg.api_enabled,
            api_bind_address: cfg.api_bind_address.clone(),
            api_port: cfg.api_port,
            api_authenticated: cfg
                .api_auth_token
                .as_deref()
                .map(str::trim)
                .is_some_and(|t| !t.is_empty()),
            tls_enabled,
        }
    };

    let posture = tokio::task::spawn_blocking(move || {
        ghostops::security::collect_security_posture(&processes, &api_input)
    })
    .await
    .map_err(|e| format!("Security posture scan task failed: {e}"))?;

    *state.security_cache.write() = Some((std::time::Instant::now(), posture.clone()));
    Ok(posture)
}

#[tauri::command]
fn get_tls_status(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    match &state.tls_provider {
        Some(tp) => Ok(tp.read().get_status()),
        None => Ok(json!({
            "enabled": false,
            "auto_generate": false,
            "cert_path": null,
            "key_path": null,
            "san_entries": [],
            "validity_days": 365,
            "mtls_enabled": false,
            "cert_expiry": null,
            "needs_renewal": false,
        })),
    }
}

#[tauri::command]
fn regenerate_tls_cert(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    match &state.tls_provider {
        Some(tp) => {
            let hostname = hostname::get()
                .map(|h| h.to_string_lossy().to_string())
                .unwrap_or_else(|_| "localhost".to_string());
            let tls_dir = dirs::data_local_dir()
                .unwrap_or_else(|| std::path::PathBuf::from("."))
                .join("GhostOps")
                .join("tls");
            let data_dir = tls_dir.to_string_lossy().to_string();
            let (cert, key) = tp.write().generate_self_signed(&hostname, &data_dir)
                .map_err(|e| e.to_string())?;
            Ok(json!({"cert_path": cert, "key_path": key}))
        }
        None => Err("TLS not configured".to_string()),
    }
}

#[tauri::command]
fn rotate_api_token(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let new_token = uuid::Uuid::new_v4().to_string();
    state.engine.config.write().api_auth_token = Some(new_token.clone());
    Ok(json!({"token": new_token}))
}

#[tauri::command]
async fn fleet_export(
    state: tauri::State<'_, AppState>,
    format: String,
) -> Result<Value, String> {
    match &state.fleet_manager {
        Some(fm) => {
            let snapshot = fm.get_fleet_snapshot().await;
            let result = match format.as_str() {
                "csv" => state.export_engine.fleet_export_csv(&snapshot),
                "html" => state.export_engine.fleet_export_html(&snapshot),
                _ => Err(anyhow::anyhow!("Unsupported format: {format}")),
            };
            match result {
                Ok(path) => Ok(json!({"path": path.to_string_lossy()})),
                Err(e) => Err(e.to_string()),
            }
        }
        None => Err("Fleet not enabled".to_string()),
    }
}

// ── Phase 10: Named Snapshots ──

fn is_sensitive_env_key(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.contains("SECRET")
        || upper.contains("TOKEN")
        || upper.contains("PASSWORD")
        || upper.contains("PASS")
        || upper.contains("KEY")
        || upper.starts_with("AWS_")
        || upper.starts_with("AZURE_")
        || upper.starts_with("GCP_")
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn capture_named_snapshot(
    state: tauri::State<'_, AppState>,
    name: String,
    description: Option<String>,
    tags: Vec<String>,
    include_software: bool,
    include_drivers: bool,
    include_services: bool,
    include_devices: bool,
    include_events: bool,
    event_log_hours: Option<u32>,
) -> Result<Value, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;

    let weights = state.engine.config.read().health_weights.clone();
    let store = state.engine.store.clone();
    let hours = event_log_hours.unwrap_or(24);

    let named = tokio::task::spawn_blocking(move || -> Result<NamedSnapshot, String> {
        let collector = InventoryCollector::new();

        let installed_software = if include_software {
            collector.collect_software()
        } else {
            Vec::new()
        };

        let loaded_drivers = if include_drivers {
            collector.collect_drivers()
        } else {
            Vec::new()
        };

        let system_services = if include_services {
            collector.collect_services()
        } else {
            Vec::new()
        };

        let startup_entries = collector.collect_startup();

        let usb_devices = if include_devices {
            collector.collect_usb_devices()
        } else {
            Vec::new()
        };

        let display_monitors = if include_devices {
            collector.collect_monitors()
        } else {
            Vec::new()
        };

        let audio_endpoints = if include_devices {
            collector.collect_audio_endpoints()
        } else {
            Vec::new()
        };

        let environment_variables = collector
            .collect_env_vars()
            .into_iter()
            .map(|mut ev| {
                if is_sensitive_env_key(&ev.key) {
                    ev.value = "[REDACTED]".to_string();
                }
                ev
            })
            .collect();

        let recent_system_events = if include_events {
            collector.collect_system_events(hours)
        } else {
            Vec::new()
        };

        let health_engine = HealthScoreEngine::new(weights);
        let health_score = health_engine.compute(&snap);

        let named = NamedSnapshot {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            description,
            tags,
            created_at: chrono::Utc::now(),
            created_by: hostname::get()
                .map(|h| h.to_string_lossy().to_string())
                .unwrap_or_else(|_| "unknown".to_string()),
            telemetry: snap,
            installed_software,
            loaded_drivers,
            startup_entries,
            system_services,
            usb_devices,
            display_monitors,
            audio_endpoints,
            environment_variables,
            recent_system_events,
            benchmark_scores: None,
            health_score,
        };

        store
            .insert_named_snapshot(&named)
            .map_err(|e| e.to_string())?;

        Ok(named)
    })
    .await
    .map_err(|e| format!("Snapshot capture task failed: {e}"))??;

    serde_json::to_value(&named).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_named_snapshots(
    state: tauri::State<'_, AppState>,
    tag_filter: Option<String>,
    since: Option<String>,
    until: Option<String>,
    limit: Option<i64>,
) -> Result<Value, String> {
    let snapshots = state
        .engine
        .store
        .list_named_snapshots(
            tag_filter.as_deref(),
            since.as_deref(),
            until.as_deref(),
            limit.unwrap_or(100),
        )
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&snapshots).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_named_snapshot(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<Value, String> {
    let snapshot = state
        .engine
        .store
        .get_named_snapshot(&id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Named snapshot not found: {id}"))?;
    serde_json::to_value(&snapshot).map_err(|e| e.to_string())
}

#[tauri::command]
fn update_named_snapshot(
    state: tauri::State<'_, AppState>,
    id: String,
    name: String,
    description: Option<String>,
    tags: Vec<String>,
) -> Result<(), String> {
    state
        .engine
        .store
        .update_named_snapshot(&id, &name, description.as_deref(), &tags)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_named_snapshot(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state
        .engine
        .store
        .delete_named_snapshot(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn compare_snapshots(
    state: tauri::State<'_, AppState>,
    snapshot_a: String,
    snapshot_b: String,
) -> Result<Value, String> {
    let a = state
        .engine
        .store
        .get_named_snapshot(&snapshot_a)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Snapshot A not found: {snapshot_a}"))?;
    let b = state
        .engine
        .store
        .get_named_snapshot(&snapshot_b)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Snapshot B not found: {snapshot_b}"))?;

    let comparison = compare_named_snapshots(&a, &b);
    serde_json::to_value(&comparison).map_err(|e| e.to_string())
}

#[tauri::command]
fn export_named_snapshot(
    state: tauri::State<'_, AppState>,
    id: String,
    format: String,
) -> Result<String, String> {
    let snapshot = state
        .engine
        .store
        .get_named_snapshot(&id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Named snapshot not found: {id}"))?;

    let safe_name: String = snapshot
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(64)
        .collect();
    let safe_name = if safe_name.is_empty() { "snapshot".to_string() } else { safe_name };

    let safe_ext = match format.to_ascii_lowercase().as_str() {
        "json" => "json",
        _ => return Err(format!("Unsupported named snapshot export format: {format} (only json is supported)")),
    };

    let export_dir = state.engine.config.read().export_directory.clone();
    std::fs::create_dir_all(&export_dir).map_err(|e| e.to_string())?;

    let filename = format!(
        "snapshot-{}-{}.{}",
        safe_name,
        snapshot.created_at.format("%Y%m%d_%H%M%S"),
        safe_ext
    );
    let path = std::path::Path::new(&export_dir).join(&filename);
    let content = serde_json::to_string_pretty(&snapshot).map_err(|e| e.to_string())?;
    std::fs::write(&path, content).map_err(|e| e.to_string())?;

    Ok(path.to_string_lossy().to_string())
}

// ── Phase 10: Health Score ──

#[tauri::command]
fn get_health_score(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;

    let weights = state.engine.config.read().health_weights.clone();
    let engine = HealthScoreEngine::new(weights);
    let score = engine.compute(&snap);
    serde_json::to_value(&score).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_health_history(
    state: tauri::State<'_, AppState>,
    since: Option<String>,
    limit: Option<i64>,
) -> Result<Value, String> {
    let scores = state
        .engine
        .store
        .query_health_scores(since.as_deref(), limit.unwrap_or(100))
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&scores).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_health_weights(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let weights = state.engine.config.read().health_weights.clone();
    serde_json::to_value(&weights).map_err(|e| e.to_string())
}

#[tauri::command]
fn update_health_weights(
    state: tauri::State<'_, AppState>,
    weights: SubsystemWeightConfig,
) -> Result<(), String> {
    state.engine.config.write().health_weights = weights;
    Ok(())
}

// ── Phase 10: Inventory ──

#[tauri::command]
fn get_installed_software(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let programs = state
        .engine
        .store
        .get_software_inventory()
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&programs).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_loaded_drivers(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let drivers = state
        .engine
        .store
        .get_driver_inventory()
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&drivers).map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_system_services(_state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let services = tokio::task::spawn_blocking(|| InventoryCollector::new().collect_services())
        .await
        .map_err(|e| format!("Service collection failed: {e}"))?;
    serde_json::to_value(&services).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_startup_entries(_state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let collector = InventoryCollector::new();
    let entries = collector.collect_startup();
    serde_json::to_value(&entries).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_usb_devices(_state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let collector = InventoryCollector::new();
    let devices = collector.collect_usb_devices();
    serde_json::to_value(&devices).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_monitors(_state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let collector = InventoryCollector::new();
    let monitors = collector.collect_monitors();
    serde_json::to_value(&monitors).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_audio_endpoints(_state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let collector = InventoryCollector::new();
    let endpoints = collector.collect_audio_endpoints();
    serde_json::to_value(&endpoints).map_err(|e| e.to_string())
}

#[tauri::command]
async fn refresh_inventory(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let store = state.engine.store.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let collector = InventoryCollector::new();
        let ts = chrono::Utc::now().to_rfc3339();

        let software = collector.collect_software();
        store
            .insert_software_inventory(&ts, &software)
            .map_err(|e| e.to_string())?;

        let drivers = collector.collect_drivers();
        store
            .insert_driver_inventory(&ts, &drivers)
            .map_err(|e| e.to_string())?;

        Ok(())
    })
    .await
    .map_err(|e| format!("Inventory refresh failed: {e}"))?
}

// ── Phase 10: Sensor Corrections ──

#[tauri::command]
fn get_sensor_corrections(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let corrections = state
        .engine
        .store
        .get_sensor_corrections()
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&corrections).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_sensor_correction(
    state: tauri::State<'_, AppState>,
    sensor_id: String,
    offset: f64,
    scale_factor: Option<f64>,
    label_override: Option<String>,
    notes: Option<String>,
) -> Result<(), String> {
    let correction = SensorCorrection {
        sensor_id,
        offset,
        scale_factor,
        label_override,
        notes,
        created_at: chrono::Utc::now(),
    };
    state
        .engine
        .store
        .upsert_sensor_correction(&correction)
        .map_err(|e| e.to_string())?;
    state.engine.correction_manager.write().set_correction(correction);
    Ok(())
}

#[tauri::command]
fn remove_sensor_correction(
    state: tauri::State<'_, AppState>,
    sensor_id: String,
) -> Result<(), String> {
    state
        .engine
        .store
        .delete_sensor_correction(&sensor_id)
        .map_err(|e| e.to_string())?;
    state.engine.correction_manager.write().remove_correction(&sensor_id);
    Ok(())
}

// ── Phase 10: Export Schedules ──

#[tauri::command]
fn get_export_schedules(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let schedules = state
        .engine
        .store
        .get_export_schedules()
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&schedules).map_err(|e| e.to_string())
}

#[tauri::command]
fn create_export_schedule(
    state: tauri::State<'_, AppState>,
    schedule: Value,
) -> Result<Value, String> {
    let mut sched: ExportSchedule =
        serde_json::from_value(schedule).map_err(|e| e.to_string())?;
    if sched.id.is_empty() {
        sched.id = uuid::Uuid::new_v4().to_string();
    }
    if sched.created_at.timestamp() <= 0 {
        sched.created_at = chrono::Utc::now();
    }
    state
        .engine
        .store
        .insert_export_schedule(&sched)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&sched).map_err(|e| e.to_string())
}

#[tauri::command]
fn update_export_schedule(
    state: tauri::State<'_, AppState>,
    id: String,
    schedule: Value,
) -> Result<(), String> {
    let mut sched: ExportSchedule =
        serde_json::from_value(schedule).map_err(|e| e.to_string())?;
    sched.id = id;
    state
        .engine
        .store
        .update_export_schedule(&sched)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_export_schedule(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state
        .engine
        .store
        .delete_export_schedule(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn run_export_schedule(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<String, String> {
    let schedules = state
        .engine
        .store
        .get_export_schedules()
        .map_err(|e| e.to_string())?;
    let schedule = schedules
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("Export schedule not found: {id}"))?;

    let snap = state
        .engine
        .get_latest_snapshot()
        .ok_or_else(|| "No snapshot available yet".to_string())?;

    let options = ExportOptions {
        format: schedule.format.clone(),
        include_cpu: schedule.scope.include_cpu,
        include_gpu: schedule.scope.include_gpu,
        include_memory: schedule.scope.include_memory,
        include_disk: schedule.scope.include_disks,
        include_network: schedule.scope.include_network,
        include_sensors: schedule.scope.include_sensors,
        include_processes: schedule.scope.include_processes,
        include_alerts: schedule.scope.include_alerts,
        time_range_hours: schedule.scope.time_range_hours.unwrap_or(24),
        title: schedule.name.clone(),
        description: None,
    };

    let path = state
        .export_engine
        .export(&snap, &options)
        .map_err(|e| e.to_string())?;

    Ok(path.to_string_lossy().to_string())
}

// ── Phase 10: System Events ──

#[tauri::command]
fn get_system_events(
    state: tauri::State<'_, AppState>,
    since: Option<String>,
    level: Option<String>,
    source: Option<String>,
    limit: Option<i64>,
) -> Result<Value, String> {
    let events = state
        .engine
        .store
        .query_system_events(
            since.as_deref(),
            level.as_deref(),
            source.as_deref(),
            limit.unwrap_or(200),
        )
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&events).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_event_summary(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let events = state
        .engine
        .store
        .query_system_events(None, None, None, 10000)
        .map_err(|e| e.to_string())?;
    let collector = InventoryCollector::new();
    let summary = collector.get_event_summary(&events);
    serde_json::to_value(&summary).map_err(|e| e.to_string())
}

// ── Phase 10: Thermal Predictions ──

#[tauri::command]
fn get_thermal_predictions(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let predictor = ThermalPredictor::default();
    let predictions = predictor.predict_all(&state.engine.sensor_history);
    serde_json::to_value(&predictions).map_err(|e| e.to_string())
}

// ── Phase 10: Benchmarks (Baselines + Reference Scores) ──

#[tauri::command]
fn get_benchmark_baselines(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let baselines = state
        .engine
        .store
        .get_benchmark_baselines()
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&baselines).map_err(|e| e.to_string())
}

#[tauri::command]
fn create_benchmark_baseline(
    state: tauri::State<'_, AppState>,
    name: String,
    scores_json: String,
    context_json: String,
) -> Result<Value, String> {
    let scores: BenchmarkScoreSet =
        serde_json::from_str(&scores_json).map_err(|e| e.to_string())?;
    let context: BaselineContext =
        serde_json::from_str(&context_json).map_err(|e| e.to_string())?;

    let baseline = BenchmarkBaseline {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        created_at: chrono::Utc::now(),
        is_active: false,
        scores,
        system_context: context,
    };

    state
        .engine
        .store
        .insert_benchmark_baseline(&baseline)
        .map_err(|e| e.to_string())?;

    serde_json::to_value(&baseline).map_err(|e| e.to_string())
}

#[tauri::command]
fn activate_baseline(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state
        .engine
        .store
        .activate_benchmark_baseline(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_baseline(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state
        .engine
        .store
        .delete_benchmark_baseline(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn compare_benchmark(
    state: tauri::State<'_, AppState>,
    result_id: String,
) -> Result<Value, String> {
    let baseline = state
        .engine
        .store
        .get_active_baseline()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "No active baseline set".to_string())?;

    let results = state
        .engine
        .store
        .query_benchmark_results(None, 1000)
        .map_err(|e| e.to_string())?;

    let result = results
        .iter()
        .find(|r| {
            serde_json::to_value(r)
                .ok()
                .and_then(|v| {
                    v.get("id").and_then(|id| {
                        id.as_i64()
                            .map(|n| n.to_string())
                            .or_else(|| id.as_str().map(String::from))
                    })
                })
                .map(|id| id == result_id)
                .unwrap_or(false)
        })
        .ok_or_else(|| "Benchmark result not found".to_string())?;

    let payload = serde_json::json!({
        "result_id": result_id,
        "baseline": baseline,
        "result": result,
    });
    serde_json::to_value(&payload).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_reference_scores() -> Result<Value, String> {
    let references = vec![
        ReferenceScore {
            hardware_name: "Intel Core i9-14900K".into(),
            category: "desktop_high_end".into(),
            scores: BenchmarkScoreSet {
                cpu_integer: Some(48500.0),
                cpu_float: Some(52000.0),
                memory_bandwidth_write: Some(55000.0),
                memory_bandwidth_read: Some(62000.0),
                memory_bandwidth_copy: Some(58000.0),
                stability_passed: Some(true),
                stability_peak_temp: Some(82.0),
                stability_throttle_events: Some(0),
            },
            source: "GhostOps reference database".into(),
        },
        ReferenceScore {
            hardware_name: "AMD Ryzen 9 7950X".into(),
            category: "desktop_high_end".into(),
            scores: BenchmarkScoreSet {
                cpu_integer: Some(46000.0),
                cpu_float: Some(50000.0),
                memory_bandwidth_write: Some(52000.0),
                memory_bandwidth_read: Some(59000.0),
                memory_bandwidth_copy: Some(55000.0),
                stability_passed: Some(true),
                stability_peak_temp: Some(78.0),
                stability_throttle_events: Some(0),
            },
            source: "GhostOps reference database".into(),
        },
        ReferenceScore {
            hardware_name: "Intel Core i7-13700K".into(),
            category: "desktop_mid_range".into(),
            scores: BenchmarkScoreSet {
                cpu_integer: Some(38000.0),
                cpu_float: Some(41000.0),
                memory_bandwidth_write: Some(48000.0),
                memory_bandwidth_read: Some(54000.0),
                memory_bandwidth_copy: Some(50000.0),
                stability_passed: Some(true),
                stability_peak_temp: Some(75.0),
                stability_throttle_events: Some(0),
            },
            source: "GhostOps reference database".into(),
        },
        ReferenceScore {
            hardware_name: "AMD Ryzen 7 7700X".into(),
            category: "desktop_mid_range".into(),
            scores: BenchmarkScoreSet {
                cpu_integer: Some(34000.0),
                cpu_float: Some(37000.0),
                memory_bandwidth_write: Some(45000.0),
                memory_bandwidth_read: Some(51000.0),
                memory_bandwidth_copy: Some(47000.0),
                stability_passed: Some(true),
                stability_peak_temp: Some(72.0),
                stability_throttle_events: Some(0),
            },
            source: "GhostOps reference database".into(),
        },
        ReferenceScore {
            hardware_name: "Apple M3 Pro (12-core)".into(),
            category: "laptop_high_end".into(),
            scores: BenchmarkScoreSet {
                cpu_integer: Some(32000.0),
                cpu_float: Some(35000.0),
                memory_bandwidth_write: Some(70000.0),
                memory_bandwidth_read: Some(80000.0),
                memory_bandwidth_copy: Some(75000.0),
                stability_passed: Some(true),
                stability_peak_temp: Some(58.0),
                stability_throttle_events: Some(0),
            },
            source: "GhostOps reference database".into(),
        },
    ];
    serde_json::to_value(&references).map_err(|e| e.to_string())
}

// ── Phase 10: Database Management ──

#[tauri::command]
async fn create_backup(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let db_path = state.engine.config.read().db_path.clone();
    let bm = state.backup_manager.clone();
    let manifest = tokio::task::spawn_blocking(move || bm.create_backup(&db_path))
        .await
        .map_err(|e| format!("Backup task failed: {e}"))?
        .map_err(|e| e.to_string())?;
    let _ = state.engine.store.insert_backup_record(&manifest);
    serde_json::to_value(&manifest).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_backups(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let backups = state
        .backup_manager
        .list_backups()
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&backups).map_err(|e| e.to_string())
}

#[tauri::command]
async fn restore_backup(
    state: tauri::State<'_, AppState>,
    source_path: String,
    merge_mode: String,
    restore_config: bool,
    restore_corrections: bool,
    restore_alert_rules: bool,
) -> Result<(), String> {
    let mode = match merge_mode.as_str() {
        "merge" | "Merge" => MergeMode::Merge,
        _ => MergeMode::Replace,
    };
    let options = RestoreOptions {
        source_path,
        merge_mode: mode,
        restore_config,
        restore_corrections,
        restore_alert_rules,
    };
    let db_path = state.engine.config.read().db_path.clone();
    let bm = state.backup_manager.clone();
    tokio::task::spawn_blocking(move || bm.restore_backup(&options, &db_path))
        .await
        .map_err(|e| format!("Restore task failed: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_backup_status(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let status = state.backup_manager.get_status();
    serde_json::to_value(&status).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_backup(
    state: tauri::State<'_, AppState>,
    filename: String,
) -> Result<(), String> {
    state
        .backup_manager
        .delete_backup(&filename)
        .map_err(|e| e.to_string())?;
    let record_id = filename.strip_suffix(".ghostpak").unwrap_or(&filename);
    let _ = state.engine.store.delete_backup_record(record_id);
    Ok(())
}

#[tauri::command]
fn get_database_stats_full(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let stats = state
        .engine
        .store
        .get_database_stats()
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&stats).map_err(|e| e.to_string())
}

// ── Phase 10: Rate Limiting ──

#[tauri::command]
fn get_rate_limit_config(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let config = state.rate_limiter.get_config();
    serde_json::to_value(&config).map_err(|e| e.to_string())
}

#[tauri::command]
fn update_rate_limit_config(
    state: tauri::State<'_, AppState>,
    config: Value,
) -> Result<(), String> {
    let rl_config: RateLimitConfig =
        serde_json::from_value(config).map_err(|e| e.to_string())?;
    state.rate_limiter.update_config(rl_config.clone());
    state.engine.config.write().rate_limit = rl_config;
    Ok(())
}

// ── Application Entry Point ──

fn main() {
    // Initialize structured logging with environment-based filtering
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("ghostops=debug,tower_http=info")),
        )
        .init();

    tracing::info!("GhostOps starting...");

    tauri::Builder::default()
        // ── Tauri 2.0 Plugins ──
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_process::init())
        // ── Application Setup ──
        .setup(|app| {
            let config = {
                let config_path = std::path::Path::new("ghostops.toml");
                if config_path.exists() {
                    match std::fs::read_to_string(config_path)
                        .map_err(anyhow::Error::from)
                        .and_then(|s| toml::from_str::<GhostConfig>(&s).map_err(anyhow::Error::from))
                    {
                        Ok(cfg) => {
                            tracing::info!("Loaded configuration from ghostops.toml");
                            cfg
                        }
                        Err(e) => {
                            tracing::warn!("Failed to load ghostops.toml, using defaults: {e}");
                            GhostConfig::default()
                        }
                    }
                } else {
                    GhostConfig::default()
                }
            };

            // Initialize the core engine on Tauri's managed async runtime
            let engine = tauri::async_runtime::block_on(async {
                GhostEngine::initialize(config).await
            })?;

            let engine = Arc::new(engine);

            // Create the export engine, pointed at the configured export directory
            let export_dir = engine.config.read().export_directory.clone();
            let export_engine = Arc::new(ExportEngine::new(
                engine.store.clone(),
                &export_dir,
                engine.event_tx.clone(),
            ));

            // Create the benchmark suite with the event broadcast channel
            let benchmark_suite = Arc::new(BenchmarkSuite::new(
                engine.event_tx.clone(),
            ));

            // Phase 8: Fleet Manager
            let fleet_manager = {
                let fleet_config = engine.config.read().fleet.clone();
                match ghostops::fleet::FleetManager::new(
                    fleet_config,
                    engine.event_tx.clone(),
                    engine.store.clone(),
                ) {
                    Ok(fm) => {
                        let fm = Arc::new(fm);
                        let fm_clone = fm.clone();
                        let api_port = engine.config.read().api_port;
                        let hostname_str = hostname::get()
                            .map(|h| h.to_string_lossy().to_string())
                            .unwrap_or_else(|_| "unknown".to_string());
                        let machine_id = engine.collector.machine_id().to_string();
                        let auth_required = engine
                            .config
                            .read()
                            .api_auth_token
                            .as_deref()
                            .is_some_and(|t| !t.trim().is_empty());
                        let use_tls = engine.config.read().tls.enabled;
                        tauri::async_runtime::block_on(async {
                            fm_clone.start(api_port, &machine_id, &hostname_str, auth_required, use_tls).await;
                        });
                        tracing::info!("FleetManager initialized");
                        Some(fm)
                    }
                    Err(e) => {
                        tracing::warn!("FleetManager initialization failed: {e}");
                        None
                    }
                }
            };

            // Phase 8: Webhook Dispatcher (load persisted webhooks from SQLite)
            let webhook_dispatcher = {
                let mut configs = engine.store.get_webhook_configs().unwrap_or_default();
                if configs.is_empty() {
                    configs = engine.config.read().webhooks.clone();
                }
                let wd = Arc::new(ghostops::webhooks::WebhookDispatcher::new(configs, engine.store.clone()));
                Some(wd)
            };

            // Phase 8: TLS Provider
            let tls_provider = {
                let tls_config = engine.config.read().tls.clone();
                let tp = ghostops::tls::TlsProvider::new(tls_config);
                Some(Arc::new(parking_lot::RwLock::new(tp)))
            };

            // Phase 10: Backup Manager
            let backup_dir = {
                let export_dir = engine.config.read().export_directory.clone();
                let dir = std::path::Path::new(&export_dir).join("backups");
                dir.to_string_lossy().to_string()
            };
            let backup_manager = Arc::new(BackupManager::new(backup_dir));

            // Phase 10: Rate Limiter
            let rate_limit_config = engine.config.read().rate_limit.clone();
            let rate_limiter = Arc::new(RateLimiter::new(rate_limit_config));

            // Start the background collection loop (polls system metrics)
            tauri::async_runtime::block_on(async {
                engine.start_collection_loop().await;
            });

            // Start the REST/WebSocket API server with all subsystems wired
            if let Err(e) = tauri::async_runtime::block_on(async {
                engine
                    .start_api_server(
                        export_engine.clone(),
                        benchmark_suite.clone(),
                        fleet_manager.clone(),
                        webhook_dispatcher.clone(),
                        tls_provider.clone(),
                        Some(backup_manager.clone()),
                        Some(rate_limiter.clone()),
                    )
                    .await
            }) {
                tracing::error!("Failed to start API server: {e}");
            }

            tracing::info!("GhostOps engine initialized — registering application state");

            let engine_for_tray = engine.clone();
            let engine_for_retention = engine.clone();
            let webhook_dispatcher_for_listener = webhook_dispatcher.clone();

            // Register shared state so IPC commands can access the engine
            app.manage(AppState {
                engine,
                export_engine,
                benchmark_suite,
                fleet_manager,
                webhook_dispatcher,
                tls_provider,
                backup_manager,
                rate_limiter,
                security_cache: Arc::new(parking_lot::RwLock::new(None)),
            });

            // System tray
            if engine_for_tray.config.read().tray_enabled {
                let app_handle = app.handle().clone();
                if let Err(e) = ghostops::tray::setup_tray(&app_handle, engine_for_tray) {
                    tracing::error!("Failed to setup system tray: {e}");
                }
            }

            // Config hot-reload watcher
            {
                let config_path = std::path::PathBuf::from("ghostops.toml");
                if config_path.exists() {
                    let (change_tx, mut change_rx) = tokio::sync::mpsc::unbounded_channel();
                    let config_for_watcher = engine_for_retention.config.clone();
                    let event_tx_for_config = engine_for_retention.event_tx.clone();

                    match ConfigWatcher::new(config_path, config_for_watcher.clone(), change_tx) {
                        Ok(watcher) => {
                            // Keep watcher alive in the background task
                            tracing::info!("Config hot-reload watcher active");

                            tauri::async_runtime::spawn(async move {
                                let _keep_watcher = watcher;
                                while let Some(new_config) = change_rx.recv().await {
                                    let mut current = config_for_watcher.write();
                                    current.polling_interval_ms = new_config.polling_interval_ms.max(250);
                                    current.history_retention_days = new_config.history_retention_days;
                                    current.alerts_enabled = new_config.alerts_enabled;
                                    current.process_monitoring = new_config.process_monitoring;
                                    current.max_processes_tracked = new_config.max_processes_tracked;
                                    current.sensor_log_interval_ms = new_config.sensor_log_interval_ms;
                                    current.api_auth_token = new_config.api_auth_token.clone();
                                    current.notification_prefs = new_config.notification_prefs.clone();
                                    current.compaction_threshold_days = new_config.compaction_threshold_days;
                                    drop(current);
                                    tracing::info!("Config hot-reloaded successfully");
                                    let _ = event_tx_for_config.send(ghostops::GhostEvent::ConfigReloaded);
                                }
                            });
                        }
                        Err(e) => {
                            tracing::warn!("Config watcher not started: {e}");
                        }
                    }
                } else {
                    tracing::info!("No ghostops.toml found — config hot-reload disabled");
                }
            }

            // Notification listener — dispatches OS notifications for triggered alerts
            {
                let app_handle = app.handle().clone();
                let mut alert_rx = engine_for_retention.event_tx.subscribe();
                let notif_config = engine_for_retention.config.clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        match alert_rx.recv().await {
                            Ok(ghostops::GhostEvent::AlertTriggered(ref alert)) => {
                                let prefs = notif_config.read().notification_prefs.clone();
                                notifications::dispatch_alert_notification(&app_handle, alert, &prefs);
                            }
                            Ok(_) => {}
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                                tracing::warn!("Notification listener lagged by {n} events");
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                });
            }

            // Webhook dispatch listener — dispatches webhooks for triggered alerts
            {
                let webhook_dispatcher = webhook_dispatcher_for_listener;
                let engine_for_wh = engine_for_retention.clone();
                let mut alert_rx = engine_for_retention.event_tx.subscribe();
                tauri::async_runtime::spawn(async move {
                    if let Some(wd) = webhook_dispatcher {
                        loop {
                            match alert_rx.recv().await {
                                Ok(ghostops::GhostEvent::AlertTriggered(ref alert)) => {
                                    let snap = engine_for_wh.get_latest_snapshot();
                                    wd.dispatch(alert, snap.as_ref()).await;
                                }
                                Ok(_) => {}
                                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                                    tracing::warn!("Webhook listener lagged by {n} events");
                                }
                                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                            }
                        }
                    }
                });
            }

            // Retention scheduler (runs once on startup, then every 24 hours)
            {
                let store = engine_for_retention.store.clone();
                let config = engine_for_retention.config.clone();
                let event_tx = engine_for_retention.event_tx.clone();
                tauri::async_runtime::spawn(async move {
                    let day = std::time::Duration::from_secs(86400);
                    let mut interval = tokio::time::interval_at(
                        tokio::time::Instant::now() + day,
                        day,
                    );

                    // Run immediately on startup per §8.5
                    {
                        let retention_days = config.read().history_retention_days;
                        let compaction_days = config.read().compaction_threshold_days;
                        let manager = RetentionManager::new(store.clone(), retention_days, compaction_days);
                        match manager.run_maintenance().await {
                            Ok(report) => {
                                tracing::info!("Startup maintenance complete: purged {} records", report.records_purged);
                                let _ = event_tx.send(ghostops::GhostEvent::MaintenanceComplete(report));
                            }
                            Err(e) => tracing::error!("Startup maintenance failed: {e}"),
                        }
                    }

                    loop {
                        interval.tick().await;
                        let retention_days = config.read().history_retention_days;
                        let compaction_days = config.read().compaction_threshold_days;
                        let manager = RetentionManager::new(store.clone(), retention_days, compaction_days);
                        match manager.run_maintenance().await {
                            Ok(report) => {
                                tracing::info!("Scheduled maintenance complete: purged {} records", report.records_purged);
                                let _ = event_tx.send(ghostops::GhostEvent::MaintenanceComplete(report));
                            }
                            Err(e) => tracing::error!("Scheduled maintenance failed: {e}"),
                        }
                    }
                });
            }

            Ok(())
        })
        // ── IPC Command Registration ──
        .invoke_handler(tauri::generate_handler![
            // Phase 5 (existing)
            get_snapshot,
            get_cpu_info,
            get_gpu_info,
            get_memory_info,
            get_disk_info,
            get_network_info,
            get_sensors,
            get_processes,
            get_battery_info,
            get_alert_rules,
            get_alerts,
            get_sensor_history,
            export_report,
            run_benchmark,
            get_api_status,
            get_config,
            // Phase 6 (new)
            create_alert_rule,
            delete_alert_rule,
            toggle_alert_rule,
            acknowledge_alert,
            get_active_alerts,
            get_alert_history,
            get_benchmark_history,
            update_config,
            get_export_history,
            get_db_stats,
            // Phase 7 (new)
            get_process_tree,
            get_autostart_enabled,
            set_autostart_enabled,
            run_maintenance,
            // Phase 8 (new)
            get_fleet_peers,
            add_fleet_peer,
            remove_fleet_peer,
            toggle_fleet_peer,
            get_fleet_snapshot,
            get_fleet_alerts,
            get_peer_snapshot,
            get_webhook_configs,
            save_webhook_config,
            delete_webhook,
            test_webhook,
            get_webhook_log,
            get_tls_status,
            get_security_posture,
            regenerate_tls_cert,
            rotate_api_token,
            fleet_export,
            // Phase 10: Named Snapshots
            capture_named_snapshot,
            list_named_snapshots,
            get_named_snapshot,
            update_named_snapshot,
            delete_named_snapshot,
            compare_snapshots,
            export_named_snapshot,
            // Phase 10: Health Score
            get_health_score,
            get_health_history,
            get_health_weights,
            update_health_weights,
            // Phase 10: Inventory
            get_installed_software,
            get_loaded_drivers,
            get_system_services,
            get_startup_entries,
            get_usb_devices,
            get_monitors,
            get_audio_endpoints,
            refresh_inventory,
            // Phase 10: Sensor Corrections
            get_sensor_corrections,
            set_sensor_correction,
            remove_sensor_correction,
            // Phase 10: Export Schedules
            get_export_schedules,
            create_export_schedule,
            update_export_schedule,
            delete_export_schedule,
            run_export_schedule,
            // Phase 10: System Events
            get_system_events,
            get_event_summary,
            // Phase 10: Thermal Predictions
            get_thermal_predictions,
            // Phase 10: Benchmarks (Baselines + Reference)
            get_benchmark_baselines,
            create_benchmark_baseline,
            activate_baseline,
            delete_baseline,
            compare_benchmark,
            get_reference_scores,
            // Phase 10: Database Management
            create_backup,
            list_backups,
            restore_backup,
            get_backup_status,
            delete_backup,
            get_database_stats_full,
            // Phase 10: Rate Limiting
            get_rate_limit_config,
            update_rate_limit_config,
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                let cfg = state.engine.config.read();
                if cfg.tray_enabled && cfg.minimize_to_tray {
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Failed to run GhostOps");
}
