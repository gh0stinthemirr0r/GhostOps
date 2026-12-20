// ── GhostOps REST API + WebSocket Server ──
// Axum 0.7 embedded server with auth middleware, CORS, and 26+ routes.

use crate::alerts::AlertEngine;
use crate::backup::BackupManager;
use crate::benchmarks::BenchmarkSuite;
use crate::export::ExportEngine;
use crate::health_score::HealthScoreEngine;
use crate::inventory::InventoryCollector;
use crate::storage::GhostStore;
use crate::thermal::ThermalPredictor;
use crate::*;

use axum::{
    extract::{
        ws::{self, WebSocket},
        Path, Query, State, WebSocketUpgrade,
    },
    http::StatusCode,
    middleware,
    response::IntoResponse,
    routing::{delete, get, patch, post, put},
    Json, Router,
};
use chrono::{DateTime, Utc};
use dashmap::DashMap;
use parking_lot::RwLock;
use serde::Deserialize;
use std::sync::Arc;
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use uuid::Uuid;

// ── Shared API State ──

#[derive(Clone)]
struct ApiState {
    store: Arc<GhostStore>,
    latest_snapshot: Arc<RwLock<Option<SystemSnapshot>>>,
    event_tx: broadcast::Sender<GhostEvent>,
    alert_engine: Arc<AlertEngine>,
    config: Arc<RwLock<GhostConfig>>,
    export_engine: Arc<ExportEngine>,
    benchmark_suite: Arc<BenchmarkSuite>,
    fleet_manager: Option<Arc<crate::fleet::FleetManager>>,
    webhook_dispatcher: Option<Arc<crate::webhooks::WebhookDispatcher>>,
    tls_provider: Option<Arc<parking_lot::RwLock<crate::tls::TlsProvider>>>,
    started_at: std::time::Instant,
    sensor_history: Arc<DashMap<String, Vec<SensorReading>>>,
    backup_manager: Option<Arc<BackupManager>>,
    rate_limiter: Option<Arc<crate::rate_limit::RateLimiter>>,
}

// ── Public Interface ──

pub struct ApiServer {
    state: ApiState,
}

impl ApiServer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        store: Arc<GhostStore>,
        latest_snapshot: Arc<RwLock<Option<SystemSnapshot>>>,
        event_tx: broadcast::Sender<GhostEvent>,
        alert_engine: Arc<AlertEngine>,
        config: Arc<RwLock<GhostConfig>>,
        export_engine: Arc<ExportEngine>,
        benchmark_suite: Arc<BenchmarkSuite>,
        fleet_manager: Option<Arc<crate::fleet::FleetManager>>,
        webhook_dispatcher: Option<Arc<crate::webhooks::WebhookDispatcher>>,
        tls_provider: Option<Arc<parking_lot::RwLock<crate::tls::TlsProvider>>>,
        sensor_history: Arc<DashMap<String, Vec<SensorReading>>>,
        backup_manager: Option<Arc<BackupManager>>,
        rate_limiter: Option<Arc<crate::rate_limit::RateLimiter>>,
    ) -> Self {
        Self {
            state: ApiState {
                store,
                latest_snapshot,
                event_tx,
                alert_engine,
                config,
                export_engine,
                benchmark_suite,
                fleet_manager,
                webhook_dispatcher,
                tls_provider,
                started_at: std::time::Instant::now(),
                sensor_history,
                backup_manager,
                rate_limiter,
            },
        }
    }

    pub async fn serve(&self, addr: &str) -> anyhow::Result<()> {
        let state = self.state.clone();

        let router = Router::new()
            // Health & Meta
            .route("/api/v1/health", get(health_check))
            .route("/api/v1/info", get(get_system_info))
            // Live Snapshot
            .route("/api/v1/snapshot", get(get_full_snapshot))
            .route("/api/v1/snapshot/cpu", get(get_cpu_snapshot))
            .route("/api/v1/snapshot/gpu", get(get_gpu_snapshot))
            .route("/api/v1/snapshot/memory", get(get_memory_snapshot))
            .route("/api/v1/snapshot/disks", get(get_disk_snapshot))
            .route("/api/v1/snapshot/network", get(get_network_snapshot))
            .route("/api/v1/snapshot/sensors", get(get_sensors_snapshot))
            .route("/api/v1/snapshot/processes", get(get_processes_snapshot))
            .route("/api/v1/snapshot/battery", get(get_battery_snapshot))
            // Historical Data
            .route("/api/v1/history/cpu", get(get_cpu_history))
            .route("/api/v1/history/sensors", get(get_sensor_history))
            .route("/api/v1/history/snapshots", get(get_snapshot_history))
            // Alerts
            .route("/api/v1/alerts", get(get_alerts))
            .route("/api/v1/alerts/rules", get(get_alert_rules).post(create_alert_rule))
            .route("/api/v1/alerts/rules/:id", delete(delete_alert_rule).put(update_alert_rule))
            .route("/api/v1/alerts/rules/:id/toggle", patch(toggle_alert_rule))
            .route("/api/v1/alerts/:id/acknowledge", post(acknowledge_alert))
            // Export (placeholders)
            .route("/api/v1/export/csv", post(export_csv))
            .route("/api/v1/export/xlsx", post(export_xlsx))
            .route("/api/v1/export/pdf", post(export_pdf))
            .route("/api/v1/export/html", post(export_html))
            // Benchmarks
            .route("/api/v1/benchmarks/results", get(get_benchmark_results))
            .route("/api/v1/benchmarks/run", post(run_benchmark))
            // Process Tree
            .route("/api/v1/snapshot/process-tree", get(get_process_tree))
            // Maintenance
            .route("/api/v1/maintenance/status", get(get_maintenance_status))
            .route("/api/v1/maintenance/run", post(run_maintenance_now))
            // Configuration
            .route("/api/v1/config", get(get_config).put(update_config))
            // System
            .route("/api/v1/system/autostart", get(get_autostart).put(set_autostart))
            // WebSocket
            .route("/api/v1/ws/stream", get(ws_stream))
            // ── Fleet (Phase 8) ──
            .route("/api/v1/fleet/peers", get(list_fleet_peers).post(add_fleet_peer))
            .route("/api/v1/fleet/peers/:peer_id", get(get_fleet_peer_detail).delete(remove_fleet_peer))
            .route("/api/v1/fleet/peers/:peer_id/toggle", post(toggle_fleet_peer))
            .route("/api/v1/fleet/snapshot", get(get_fleet_snapshot))
            .route("/api/v1/fleet/alerts", get(get_fleet_alerts))
            .route("/api/v1/fleet/peers/:peer_id/snapshot", get(get_peer_remote_snapshot))
            .route("/api/v1/fleet/peers/:peer_id/sensors", get(get_peer_remote_sensors))
            .route("/api/v1/fleet/export/:format", post(fleet_export))
            // ── Webhooks (Phase 8) ──
            .route("/api/v1/webhooks", get(list_webhooks).post(create_webhook))
            .route("/api/v1/webhooks/:id", put(update_webhook).delete(delete_webhook))
            .route("/api/v1/webhooks/:id/test", post(test_webhook))
            .route("/api/v1/webhooks/log", get(get_webhook_log))
            // ── Security (Phase 8) ──
            .route("/api/v1/security/tls", get(get_tls_status))
            .route("/api/v1/security/tls/regenerate", post(regenerate_tls_cert))
            .route("/api/v1/security/token/rotate", post(rotate_auth_token))
            .route("/api/v1/security/token/validate", get(validate_auth_token))
            // ── Named Snapshots (Phase 10) ──
            .route("/api/v1/snapshots/capture", post(capture_named_snapshot))
            .route("/api/v1/snapshots", get(list_named_snapshots))
            .route("/api/v1/snapshots/compare", post(compare_snapshots))
            .route("/api/v1/snapshots/:id", get(get_named_snapshot).put(update_named_snapshot).delete(delete_named_snapshot))
            .route("/api/v1/snapshots/:id/summary", get(get_named_snapshot_summary))
            .route("/api/v1/snapshots/:id/software", get(get_named_snapshot_software))
            .route("/api/v1/snapshots/:id/drivers", get(get_named_snapshot_drivers))
            .route("/api/v1/snapshots/:id/services", get(get_named_snapshot_services))
            .route("/api/v1/snapshots/:id/devices", get(get_named_snapshot_devices))
            .route("/api/v1/snapshots/:id/events", get(get_named_snapshot_events))
            .route("/api/v1/snapshots/:id/export", post(export_named_snapshot))
            // ── Export Schedules (Phase 10) ──
            .route("/api/v1/export/schedules", get(list_export_schedules).post(create_export_schedule))
            .route("/api/v1/export/schedules/:id", put(update_export_schedule).delete(delete_export_schedule))
            .route("/api/v1/export/schedules/:id/run", post(run_export_schedule))
            // ── Sensor Corrections (Phase 10) ──
            .route("/api/v1/sensors/corrections", get(list_sensor_corrections).post(add_sensor_correction))
            .route("/api/v1/sensors/corrections/:sensor_id", put(update_sensor_correction).delete(delete_sensor_correction))
            // ── Health Score (Phase 10) ──
            .route("/api/v1/health/score", get(get_health_score))
            .route("/api/v1/health/history", get(get_health_history))
            .route("/api/v1/health/weights", get(get_health_weights).put(update_health_weights))
            // ── Inventory (Phase 10) ──
            .route("/api/v1/inventory/software", get(get_inventory_software))
            .route("/api/v1/inventory/drivers", get(get_inventory_drivers))
            .route("/api/v1/inventory/services", get(get_inventory_services))
            .route("/api/v1/inventory/startup", get(get_inventory_startup))
            .route("/api/v1/inventory/refresh", post(refresh_inventory))
            // ── Live OS Security Posture ──
            .route("/api/v1/security/posture", get(get_security_posture_handler))
            // ── Devices (Phase 10) ──
            .route("/api/v1/devices/usb", get(get_devices_usb))
            .route("/api/v1/devices/monitors", get(get_devices_monitors))
            .route("/api/v1/devices/audio", get(get_devices_audio))
            .route("/api/v1/devices/refresh", post(refresh_devices))
            // ── Events (Phase 10) ──
            .route("/api/v1/events", get(get_events))
            .route("/api/v1/events/summary", get(get_events_summary))
            // ── Thermal Predictions (Phase 10) ──
            .route("/api/v1/thermal/predictions", get(get_thermal_predictions))
            .route("/api/v1/thermal/predictions/:sensor_id", get(get_thermal_prediction_for_sensor))
            // ── Backup/Restore (Phase 10) ──
            .route("/api/v1/backup/create", post(create_backup))
            .route("/api/v1/backup/list", get(list_backups))
            .route("/api/v1/backup/restore", post(restore_backup))
            .route("/api/v1/backup/status", get(get_backup_status))
            .route("/api/v1/backup/:filename", delete(delete_backup))
            // ── Rate Limiting (Phase 10) ──
            .route("/api/v1/ratelimit/config", get(get_ratelimit_config).put(update_ratelimit_config))
            .route("/api/v1/ratelimit/status", get(get_ratelimit_status))
            // Benchmark Baselines (Phase 10)
            .route("/api/v1/benchmarks/baselines", get(list_benchmark_baselines).post(create_benchmark_baseline))
            .route("/api/v1/benchmarks/baselines/:id/activate", put(activate_benchmark_baseline))
            .route("/api/v1/benchmarks/baselines/:id", delete(delete_benchmark_baseline))
            .route("/api/v1/benchmarks/compare/:result_id", get(compare_benchmark_against_baseline))
            .route("/api/v1/benchmarks/references", get(get_benchmark_references));

        let allowed_origins = [
            "http://localhost:1420".parse::<axum::http::HeaderValue>().unwrap(),
            "http://127.0.0.1:1420".parse::<axum::http::HeaderValue>().unwrap(),
            "tauri://localhost".parse::<axum::http::HeaderValue>().unwrap(),
            "https://tauri.localhost".parse::<axum::http::HeaderValue>().unwrap(),
            "http://tauri.localhost".parse::<axum::http::HeaderValue>().unwrap(),
        ];

        let cors = CorsLayer::new()
            .allow_origin(allowed_origins)
            .allow_methods([
                axum::http::Method::GET,
                axum::http::Method::POST,
                axum::http::Method::PUT,
                axum::http::Method::DELETE,
                axum::http::Method::PATCH,
                axum::http::Method::OPTIONS,
            ])
            .allow_headers([
                axum::http::header::AUTHORIZATION,
                axum::http::header::CONTENT_TYPE,
            ]);

        let router = if let Some(ref limiter) = state.rate_limiter {
            router.layer(middleware::from_fn_with_state(
                limiter.clone(),
                crate::rate_limit::rate_limit_middleware,
            ))
        } else {
            router
        };

        let router = router
            .layer(middleware::from_fn_with_state(
                state.clone(),
                auth_middleware,
            ))
            .layer(TraceLayer::new_for_http())
            .layer(cors)
            .with_state(state);

        let listener = tokio::net::TcpListener::bind(addr).await?;
        tracing::info!("API server bound to {addr}");
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await?;

        Ok(())
    }
}

// ── Response Envelope Helpers ──

fn success_response<T: serde::Serialize>(data: T) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "success": true,
        "data": data,
        "error": null,
        "timestamp": Utc::now().to_rfc3339()
    }))
}

fn error_response(status: StatusCode, msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        status,
        Json(serde_json::json!({
            "success": false,
            "data": null,
            "error": msg,
            "timestamp": Utc::now().to_rfc3339()
        })),
    )
}

fn parse_alert_severity(s: &str) -> crate::AlertSeverity {
    match s {
        "Info" => crate::AlertSeverity::Info,
        "Critical" => crate::AlertSeverity::Critical,
        "Emergency" => crate::AlertSeverity::Emergency,
        _ => crate::AlertSeverity::Warning,
    }
}

// ── Query Parameter Structs ──

#[derive(Deserialize)]
#[allow(dead_code)]
struct TimeRangeQuery {
    since: Option<String>,
    until: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct SensorHistoryQuery {
    sensor_id: Option<String>,
    category: Option<String>,
    since: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize)]
struct AlertQuery {
    severity: Option<String>,
    acknowledged: Option<bool>,
    since: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize)]
struct BenchmarkQuery {
    test_name: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize)]
struct CreateAlertRuleBody {
    name: String,
    sensor_id: Option<String>,
    category: String,
    condition: String,
    threshold: f64,
    severity: Option<String>,
    cooldown_seconds: Option<u64>,
}

#[derive(Deserialize)]
struct RunBenchmarkBody {
    test: String,
    duration_seconds: Option<u64>,
}

#[derive(Deserialize)]
struct UpdateAlertRuleBody {
    name: Option<String>,
    condition: Option<String>,
    threshold: Option<f64>,
    severity: Option<String>,
    cooldown_seconds: Option<u64>,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
struct ToggleAlertRuleBody {
    enabled: bool,
}

// ── Auth Middleware ──

fn constant_time_eq(a: &str, b: &str) -> bool {
    use sha2::{Digest, Sha256};
    let da = Sha256::digest(a.as_bytes());
    let db = Sha256::digest(b.as_bytes());
    let mut diff: u8 = 0;
    for (x, y) in da.iter().zip(db.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

async fn auth_middleware(
    State(state): State<ApiState>,
    request: axum::extract::Request,
    next: middleware::Next,
) -> axum::response::Response {
    // Read dynamically in a scoped block so the lock guard drops before any `.await`.
    let token = {
        let cfg = state.config.read();
        cfg.api_auth_token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
    };
    let Some(token) = token else {
        return next.run(request).await;
    };

    let authorized = {
        let path = request.uri().path();
        if path == "/api/v1/health" {
            true
        } else {
            // Check Authorization: Bearer <token> header
            let auth_header = request
                .headers()
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.strip_prefix("Bearer "))
                .map(str::trim)
                .filter(|s| !s.is_empty());

            // Only allow ?token= query parameter on WebSocket stream upgrades
            let query_token = if path == "/api/v1/ws/stream" {
                request
                    .uri()
                    .query()
                    .and_then(|q| q.split('&').find_map(|p| p.strip_prefix("token=")))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            } else {
                None
            };

            auth_header
                .or(query_token)
                .is_some_and(|t| constant_time_eq(t, &token))
        }
    };

    if authorized {
        next.run(request).await
    } else {
        let body = serde_json::json!({
            "success": false,
            "data": null,
            "error": "Missing or invalid authentication token",
            "timestamp": Utc::now().to_rfc3339()
        });
        (StatusCode::UNAUTHORIZED, Json(body)).into_response()
    }
}

// ── Health & Meta Handlers ──

async fn health_check(State(state): State<ApiState>) -> impl IntoResponse {
    let uptime = state.started_at.elapsed().as_secs();
    Json(serde_json::json!({
        "status": "operational",
        "service": "GhostOps API",
        "version": "1.0.0",
        "uptime_seconds": uptime,
        "timestamp": Utc::now().to_rfc3339()
    }))
}

async fn get_system_info(State(state): State<ApiState>) -> impl IntoResponse {
    match state.latest_snapshot.read().as_ref() {
        Some(snap) => {
            let data = serde_json::json!({
                "identity": snap.identity,
                "cpu_info": snap.cpu_info,
                "gpu_info": snap.gpu_info,
                "disks": snap.disks,
                "networks": snap.networks,
                "motherboard": snap.motherboard,
            });
            (StatusCode::OK, success_response(data)).into_response()
        }
        None => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "No data collected yet",
        )
        .into_response(),
    }
}

// ── Live Snapshot Handlers ──

async fn get_full_snapshot(State(state): State<ApiState>) -> impl IntoResponse {
    match state.latest_snapshot.read().as_ref() {
        Some(snap) => (StatusCode::OK, success_response(snap)).into_response(),
        None => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "No data collected yet",
        )
        .into_response(),
    }
}

async fn get_cpu_snapshot(State(state): State<ApiState>) -> impl IntoResponse {
    match state.latest_snapshot.read().as_ref() {
        Some(snap) => {
            let data = serde_json::json!({
                "info": snap.cpu_info,
                "metrics": snap.cpu_metrics,
            });
            (StatusCode::OK, success_response(data)).into_response()
        }
        None => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "No data collected yet",
        )
        .into_response(),
    }
}

async fn get_gpu_snapshot(State(state): State<ApiState>) -> impl IntoResponse {
    match state.latest_snapshot.read().as_ref() {
        Some(snap) => {
            let data = serde_json::json!({
                "gpus": snap.gpu_info,
                "metrics": snap.gpu_metrics,
            });
            (StatusCode::OK, success_response(data)).into_response()
        }
        None => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "No data collected yet",
        )
        .into_response(),
    }
}

async fn get_memory_snapshot(State(state): State<ApiState>) -> impl IntoResponse {
    match state.latest_snapshot.read().as_ref() {
        Some(snap) => (StatusCode::OK, success_response(&snap.memory)).into_response(),
        None => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "No data collected yet",
        )
        .into_response(),
    }
}

async fn get_disk_snapshot(State(state): State<ApiState>) -> impl IntoResponse {
    match state.latest_snapshot.read().as_ref() {
        Some(snap) => {
            let data = serde_json::json!({
                "disks": snap.disks,
                "metrics": snap.disk_metrics,
            });
            (StatusCode::OK, success_response(data)).into_response()
        }
        None => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "No data collected yet",
        )
        .into_response(),
    }
}

async fn get_network_snapshot(State(state): State<ApiState>) -> impl IntoResponse {
    match state.latest_snapshot.read().as_ref() {
        Some(snap) => {
            let data = serde_json::json!({
                "interfaces": snap.networks,
                "metrics": snap.network_metrics,
            });
            (StatusCode::OK, success_response(data)).into_response()
        }
        None => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "No data collected yet",
        )
        .into_response(),
    }
}

async fn get_sensors_snapshot(State(state): State<ApiState>) -> impl IntoResponse {
    match state.latest_snapshot.read().as_ref() {
        Some(snap) => (StatusCode::OK, success_response(&snap.sensors)).into_response(),
        None => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "No data collected yet",
        )
        .into_response(),
    }
}

async fn get_processes_snapshot(State(state): State<ApiState>) -> impl IntoResponse {
    match state.latest_snapshot.read().as_ref() {
        Some(snap) => {
            (StatusCode::OK, success_response(&snap.processes)).into_response()
        }
        None => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "No data collected yet",
        )
        .into_response(),
    }
}

async fn get_battery_snapshot(State(state): State<ApiState>) -> impl IntoResponse {
    match state.latest_snapshot.read().as_ref() {
        Some(snap) => (StatusCode::OK, success_response(&snap.battery)).into_response(),
        None => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "No data collected yet",
        )
        .into_response(),
    }
}

// ── Historical Data Handlers ──

async fn get_cpu_history(
    State(state): State<ApiState>,
    Query(params): Query<TimeRangeQuery>,
) -> impl IntoResponse {
    let since = params
        .since
        .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|| Utc::now() - chrono::Duration::hours(1));
    let limit = params.limit.unwrap_or(1000);

    match state.store.query_cpu_history(since, limit) {
        Ok(data) => {
            let payload = serde_json::json!({ "data": data, "count": data.len() });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response()
        }
    }
}

async fn get_sensor_history(
    State(state): State<ApiState>,
    Query(params): Query<SensorHistoryQuery>,
) -> impl IntoResponse {
    let sensor_id = match params.sensor_id {
        Some(id) => id,
        None => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "Missing required query parameter: sensor_id",
            )
            .into_response()
        }
    };

    let since = params
        .since
        .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|| Utc::now() - chrono::Duration::hours(1));

    match state.store.query_sensor_history(&sensor_id, since) {
        Ok(data) => {
            let payload = serde_json::json!({
                "sensor_id": sensor_id,
                "records": data,
                "count": data.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response()
        }
    }
}

async fn get_snapshot_history(
    State(state): State<ApiState>,
    Query(params): Query<TimeRangeQuery>,
) -> impl IntoResponse {
    let limit = params.limit.unwrap_or(10);

    match state.store.get_recent_snapshots(limit) {
        Ok(raw_snapshots) => {
            let parsed: Vec<serde_json::Value> = raw_snapshots
                .iter()
                .filter_map(|s| serde_json::from_str(s).ok())
                .collect();
            let payload = serde_json::json!({
                "snapshots": parsed,
                "count": parsed.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response()
        }
    }
}

// ── Alert Handlers ──

async fn get_alerts(
    State(state): State<ApiState>,
    Query(params): Query<AlertQuery>,
) -> impl IntoResponse {
    let since = params
        .since
        .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
        .map(|dt| dt.with_timezone(&Utc));
    let limit = params.limit.unwrap_or(100);

    match state.store.query_alerts(
        params.severity.as_deref(),
        params.acknowledged,
        since,
        limit,
    ) {
        Ok(alerts) => {
            let payload = serde_json::json!({
                "alerts": alerts,
                "total": alerts.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response()
        }
    }
}

async fn get_alert_rules(State(state): State<ApiState>) -> impl IntoResponse {
    let rules = state.alert_engine.get_rules();
    let payload = serde_json::json!({
        "rules": rules,
        "count": rules.len(),
    });
    (StatusCode::OK, success_response(payload))
}

async fn create_alert_rule(
    State(state): State<ApiState>,
    Json(body): Json<CreateAlertRuleBody>,
) -> impl IntoResponse {
    let category = match AlertCategory::parse_str(&body.category) {
        Some(c) => c,
        None => {
            return error_response(
                StatusCode::BAD_REQUEST,
                &format!("Invalid alert category: {}", body.category),
            )
            .into_response()
        }
    };

    let condition = match AlertCondition::parse_str(&body.condition) {
        Some(c) => c,
        None => {
            return error_response(
                StatusCode::BAD_REQUEST,
                &format!("Invalid alert condition: {}", body.condition),
            )
            .into_response()
        }
    };

    let severity = body
        .severity
        .as_deref()
        .map(|s| match s {
            "Info" => AlertSeverity::Info,
            "Warning" => AlertSeverity::Warning,
            "Critical" => AlertSeverity::Critical,
            "Emergency" => AlertSeverity::Emergency,
            _ => AlertSeverity::Warning,
        })
        .unwrap_or(AlertSeverity::Warning);

    let rule = AlertRule {
        id: Uuid::new_v4().to_string(),
        name: body.name.clone(),
        sensor_id: body.sensor_id,
        category,
        condition,
        threshold: body.threshold,
        severity,
        enabled: true,
        cooldown_seconds: body.cooldown_seconds.unwrap_or(300),
        last_fired: None,
    };

    let rule_id = rule.id.clone();
    state.alert_engine.add_rule(rule);

    let payload = serde_json::json!({
        "id": rule_id,
        "name": body.name,
        "status": "created",
    });
    (StatusCode::CREATED, success_response(payload)).into_response()
}

async fn delete_alert_rule(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    state.alert_engine.remove_rule(&id);
    let payload = serde_json::json!({
        "id": id,
        "status": "deleted",
    });
    (StatusCode::OK, success_response(payload))
}

async fn update_alert_rule(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateAlertRuleBody>,
) -> impl IntoResponse {
    let condition = body
        .condition
        .as_deref()
        .and_then(AlertCondition::parse_str);
    if body.condition.is_some() && condition.is_none() {
        return error_response(
            StatusCode::BAD_REQUEST,
            &format!("Invalid alert condition: {}", body.condition.as_deref().unwrap_or("")),
        )
        .into_response();
    }

    let severity = body.severity.as_deref().map(|s| match s {
        "Info" => AlertSeverity::Info,
        "Warning" => AlertSeverity::Warning,
        "Critical" => AlertSeverity::Critical,
        "Emergency" => AlertSeverity::Emergency,
        _ => AlertSeverity::Warning,
    });

    state.alert_engine.update_rule(
        &id,
        body.name,
        body.threshold,
        severity,
        body.cooldown_seconds,
        condition,
        body.enabled,
    );

    let payload = serde_json::json!({
        "id": id,
        "status": "updated",
    });
    (StatusCode::OK, success_response(payload)).into_response()
}

async fn toggle_alert_rule(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(body): Json<ToggleAlertRuleBody>,
) -> impl IntoResponse {
    state.alert_engine.toggle_rule(&id, body.enabled);
    let payload = serde_json::json!({
        "id": id,
        "enabled": body.enabled,
        "status": "toggled",
    });
    (StatusCode::OK, success_response(payload))
}

async fn acknowledge_alert(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.acknowledge_alert(&id) {
        Ok(()) => {
            let payload = serde_json::json!({
                "id": id,
                "status": "acknowledged",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response()
        }
    }
}

// ── Export Handlers ──

#[derive(Deserialize)]
struct ExportRequestBody {
    title: Option<String>,
}

async fn export_csv(
    State(state): State<ApiState>,
    body: Option<Json<ExportRequestBody>>,
) -> impl IntoResponse {
    run_export(state, ExportFormat::Csv, body).await
}

async fn export_xlsx(
    State(state): State<ApiState>,
    body: Option<Json<ExportRequestBody>>,
) -> impl IntoResponse {
    run_export(state, ExportFormat::Xlsx, body).await
}

async fn export_pdf(
    State(state): State<ApiState>,
    body: Option<Json<ExportRequestBody>>,
) -> impl IntoResponse {
    run_export(state, ExportFormat::Pdf, body).await
}

async fn export_html(
    State(state): State<ApiState>,
    body: Option<Json<ExportRequestBody>>,
) -> impl IntoResponse {
    run_export(state, ExportFormat::Html, body).await
}

async fn run_export(
    state: ApiState,
    format: ExportFormat,
    body: Option<Json<ExportRequestBody>>,
) -> axum::response::Response {
    let snap = match state.latest_snapshot.read().clone() {
        Some(s) => s,
        None => {
            return error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "No data collected yet",
            )
            .into_response()
        }
    };

    let format_str = match &format {
        ExportFormat::Csv => "csv",
        ExportFormat::Xlsx => "xlsx",
        ExportFormat::Pdf => "pdf",
        ExportFormat::Html => "html",
        ExportFormat::Json => "json",
    };

    let title = body
        .and_then(|b| b.0.title)
        .unwrap_or_else(|| "GhostOps System Report".to_string());

    let options = ExportOptions {
        format,
        title,
        ..ExportOptions::default()
    };

    let export_engine = state.export_engine.clone();
    match tokio::task::spawn_blocking(move || export_engine.export(&snap, &options)).await {
        Ok(Ok(path)) => {
            let payload = serde_json::json!({
                "status": "export_complete",
                "format": format_str,
                "path": path.to_string_lossy(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Ok(Err(e)) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response()
        }
        Err(e) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, &format!("Export task error: {e}")).into_response()
        }
    }
}

// ── Benchmark Handlers ──

async fn get_benchmark_results(
    State(state): State<ApiState>,
    Query(params): Query<BenchmarkQuery>,
) -> impl IntoResponse {
    let limit = params.limit.unwrap_or(50);

    match state
        .store
        .query_benchmark_results(params.test_name.as_deref(), limit)
    {
        Ok(results) => {
            let payload = serde_json::json!({
                "results": results,
                "count": results.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response()
        }
    }
}

async fn run_benchmark(
    State(state): State<ApiState>,
    Json(body): Json<RunBenchmarkBody>,
) -> impl IntoResponse {
    let duration = body.duration_seconds.unwrap_or(10).clamp(1, 60);
    let suite = state.benchmark_suite.clone();
    let test_name = body.test.clone();

    match tokio::task::spawn_blocking(move || suite.run(&test_name, duration)).await {
        Ok(Ok(result)) => {
            // Persist to database
            if let Err(e) = state.store.insert_benchmark_result(&result) {
                tracing::error!("Failed to persist benchmark result: {e}");
            }
            (StatusCode::OK, success_response(&result)).into_response()
        }
        Ok(Err(e)) => {
            error_response(StatusCode::BAD_REQUEST, &e.to_string()).into_response()
        }
        Err(e) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, &format!("Benchmark task error: {e}")).into_response()
        }
    }
}

// ── Configuration Handler ──

async fn get_config(State(state): State<ApiState>) -> impl IntoResponse {
    let config = state.config.read().clone();
    // Redact auth token before returning
    let payload = serde_json::json!({
        "polling_interval_ms": config.polling_interval_ms,
        "history_retention_days": config.history_retention_days,
        "api_enabled": config.api_enabled,
        "api_port": config.api_port,
        "api_bind_address": config.api_bind_address,
        "export_directory": config.export_directory,
        "alerts_enabled": config.alerts_enabled,
        "process_monitoring": config.process_monitoring,
        "max_processes_tracked": config.max_processes_tracked,
        "sensor_log_interval_ms": config.sensor_log_interval_ms,
        "db_path": config.db_path,
        "compaction_threshold_days": config.compaction_threshold_days,
        "tray_enabled": config.tray_enabled,
        "tray_show_stats": config.tray_show_stats,
        "minimize_to_tray": config.minimize_to_tray,
        "autostart_enabled": config.autostart_enabled,
        "autostart_launch_minimized": config.autostart_launch_minimized,
        "notification_prefs": {
            "enabled": config.notification_prefs.enabled,
            "min_severity": config.notification_prefs.min_severity,
            "sound_enabled": config.notification_prefs.sound_enabled,
            "dnd_start_hour": config.notification_prefs.dnd_start_hour,
            "dnd_end_hour": config.notification_prefs.dnd_end_hour,
        },
    });
    (StatusCode::OK, success_response(payload))
}

// ── Process Tree Handler ──

async fn get_process_tree(State(state): State<ApiState>) -> impl IntoResponse {
    match state.latest_snapshot.read().as_ref() {
        Some(snap) => {
            let tree = crate::build_process_tree(&snap.processes);
            let payload = serde_json::json!({
                "tree": tree,
                "total_processes": snap.processes.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        None => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "No data collected yet",
        )
        .into_response(),
    }
}

// ── Maintenance Handlers ──

async fn get_maintenance_status(State(state): State<ApiState>) -> impl IntoResponse {
    let config = state.config.read();
    let payload = serde_json::json!({
        "retention_days": config.history_retention_days,
        "compaction_threshold_days": config.compaction_threshold_days,
        "schedule": "every 24 hours",
    });
    (StatusCode::OK, success_response(payload))
}

async fn run_maintenance_now(State(state): State<ApiState>) -> impl IntoResponse {
    let retention_days = state.config.read().history_retention_days;
    let compaction_days = state.config.read().compaction_threshold_days;
    let manager = crate::storage::retention::RetentionManager::new(
        state.store.clone(),
        retention_days,
        compaction_days,
    );
    match manager.run_maintenance().await {
        Ok(report) => {
            let _ = state.event_tx.send(GhostEvent::MaintenanceComplete(report.clone()));
            (StatusCode::OK, success_response(&report)).into_response()
        }
        Err(e) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response()
        }
    }
}

// ── Config Update Handler (PUT) ──

#[derive(Deserialize)]
struct UpdateConfigBody {
    polling_interval_ms: Option<u64>,
    history_retention_days: Option<u32>,
    alerts_enabled: Option<bool>,
    process_monitoring: Option<bool>,
    max_processes_tracked: Option<usize>,
    sensor_log_interval_ms: Option<u64>,
    compaction_threshold_days: Option<u32>,
    notification_enabled: Option<bool>,
    notification_min_severity: Option<String>,
    notification_sound: Option<bool>,
}

async fn update_config(
    State(state): State<ApiState>,
    Json(body): Json<UpdateConfigBody>,
) -> impl IntoResponse {
    let mut config = state.config.write();

    if let Some(v) = body.polling_interval_ms { config.polling_interval_ms = v; }
    if let Some(v) = body.history_retention_days { config.history_retention_days = v; }
    if let Some(v) = body.alerts_enabled { config.alerts_enabled = v; }
    if let Some(v) = body.process_monitoring { config.process_monitoring = v; }
    if let Some(v) = body.max_processes_tracked { config.max_processes_tracked = v; }
    if let Some(v) = body.sensor_log_interval_ms { config.sensor_log_interval_ms = v; }
    if let Some(v) = body.compaction_threshold_days { config.compaction_threshold_days = v; }
    if let Some(v) = body.notification_enabled { config.notification_prefs.enabled = v; }
    if let Some(ref v) = body.notification_min_severity {
        config.notification_prefs.min_severity = match v.as_str() {
            "Info" => AlertSeverity::Info,
            "Warning" => AlertSeverity::Warning,
            "Critical" => AlertSeverity::Critical,
            "Emergency" => AlertSeverity::Emergency,
            _ => AlertSeverity::Warning,
        };
    }
    if let Some(v) = body.notification_sound { config.notification_prefs.sound_enabled = v; }

    drop(config);

    let _ = state.event_tx.send(GhostEvent::ConfigReloaded);

    let payload = serde_json::json!({ "status": "updated" });
    (StatusCode::OK, success_response(payload))
}

// ── Autostart Handlers ──

async fn get_autostart(State(state): State<ApiState>) -> impl IntoResponse {
    let enabled = state.config.read().autostart_enabled;
    let launch_minimized = state.config.read().autostart_launch_minimized;
    let payload = serde_json::json!({
        "enabled": enabled,
        "launch_minimized": launch_minimized,
    });
    (StatusCode::OK, success_response(payload))
}

#[derive(Deserialize)]
struct SetAutostartBody {
    enabled: bool,
}

async fn set_autostart(
    State(state): State<ApiState>,
    Json(body): Json<SetAutostartBody>,
) -> impl IntoResponse {
    state.config.write().autostart_enabled = body.enabled;
    let payload = serde_json::json!({
        "enabled": body.enabled,
        "status": if body.enabled { "enabled" } else { "disabled" },
    });
    (StatusCode::OK, success_response(payload))
}

// ── Fleet Handlers (Phase 8) ──

async fn list_fleet_peers(State(state): State<ApiState>) -> impl IntoResponse {
    match &state.fleet_manager {
        Some(fm) => {
            let mut peers = fm.get_peers();
            for p in &mut peers {
                if p.auth_token.as_ref().is_some_and(|t| !t.is_empty()) {
                    p.auth_token = Some("***".to_string());
                }
            }
            (StatusCode::OK, success_response(&peers)).into_response()
        }
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Fleet not enabled").into_response(),
    }
}

#[derive(Deserialize)]
struct AddPeerBody {
    address: String,
    auth_token: Option<String>,
    use_tls: Option<bool>,
}

async fn add_fleet_peer(
    State(state): State<ApiState>,
    Json(body): Json<AddPeerBody>,
) -> impl IntoResponse {
    match &state.fleet_manager {
        Some(fm) => {
            let peer = crate::FleetPeer {
                peer_id: uuid::Uuid::new_v4().to_string(),
                hostname: body.address.clone(),
                address: body.address,
                auth_required: body.auth_token.is_some(),
                auth_token: body.auth_token,
                discovery_method: crate::DiscoveryMethod::Manual,
                status: crate::PeerStatus::Discovered,
                last_seen: None,
                latency_ms: None,
                version: None,
                os_info: None,
                use_tls: body.use_tls.unwrap_or(false),
                enabled: true,
                added_at: Utc::now(),
            };
            match fm.add_peer(peer.clone()).await {
                Ok(()) => (StatusCode::CREATED, success_response(&peer)).into_response(),
                Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
            }
        }
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Fleet not enabled").into_response(),
    }
}

async fn get_fleet_peer_detail(
    State(state): State<ApiState>,
    Path(peer_id): Path<String>,
) -> impl IntoResponse {
    match &state.fleet_manager {
        Some(fm) => match fm.get_peer(&peer_id) {
            Some(mut peer) => {
                if peer.auth_token.as_ref().is_some_and(|t| !t.is_empty()) {
                    peer.auth_token = Some("***".to_string());
                }
                (StatusCode::OK, success_response(&peer)).into_response()
            }
            None => error_response(StatusCode::NOT_FOUND, "Peer not found").into_response(),
        },
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Fleet not enabled").into_response(),
    }
}

async fn remove_fleet_peer(
    State(state): State<ApiState>,
    Path(peer_id): Path<String>,
) -> impl IntoResponse {
    match &state.fleet_manager {
        Some(fm) => match fm.remove_peer(&peer_id).await {
            Ok(()) => {
                let payload = serde_json::json!({"peer_id": peer_id, "status": "removed"});
                (StatusCode::OK, success_response(payload)).into_response()
            }
            Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
        },
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Fleet not enabled").into_response(),
    }
}

#[derive(Deserialize)]
struct TogglePeerBody {
    enabled: bool,
}

async fn toggle_fleet_peer(
    State(state): State<ApiState>,
    Path(peer_id): Path<String>,
    Json(body): Json<TogglePeerBody>,
) -> impl IntoResponse {
    match &state.fleet_manager {
        Some(fm) => match fm.toggle_peer(&peer_id, body.enabled).await {
            Ok(found) => {
                if found {
                    let payload = serde_json::json!({"peer_id": peer_id, "enabled": body.enabled});
                    (StatusCode::OK, success_response(payload)).into_response()
                } else {
                    error_response(StatusCode::NOT_FOUND, "Peer not found").into_response()
                }
            }
            Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
        },
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Fleet not enabled").into_response(),
    }
}

async fn get_fleet_snapshot(State(state): State<ApiState>) -> impl IntoResponse {
    match &state.fleet_manager {
        Some(fm) => {
            let snapshot = fm.get_fleet_snapshot().await;
            (StatusCode::OK, success_response(&snapshot)).into_response()
        }
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Fleet not enabled").into_response(),
    }
}

async fn get_fleet_alerts(State(state): State<ApiState>) -> impl IntoResponse {
    match &state.fleet_manager {
        Some(fm) => {
            let alerts = fm.get_fleet_alerts().await;
            (StatusCode::OK, success_response(&alerts)).into_response()
        }
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Fleet not enabled").into_response(),
    }
}

async fn get_peer_remote_snapshot(
    State(state): State<ApiState>,
    Path(peer_id): Path<String>,
) -> impl IntoResponse {
    match &state.fleet_manager {
        Some(fm) => match fm.get_peer_snapshot(&peer_id).await {
            Ok(snapshot) => (StatusCode::OK, success_response(&snapshot)).into_response(),
            Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
        },
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Fleet not enabled").into_response(),
    }
}

// ── Webhook Handlers (Phase 8) ──

async fn list_webhooks(State(state): State<ApiState>) -> impl IntoResponse {
    match state.store.get_webhook_configs() {
        Ok(mut configs) => {
            for c in &mut configs {
                if c.secret.as_ref().is_some_and(|s| !s.is_empty()) {
                    c.secret = Some("***".to_string());
                }
            }
            (StatusCode::OK, success_response(&configs)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct CreateWebhookBody {
    name: String,
    url: String,
    webhook_type: String,
    enabled: Option<bool>,
    secret: Option<String>,
    min_severity: Option<String>,
    cooldown_seconds: Option<u64>,
    headers: Option<Vec<(String, String)>>,
    include_snapshot: Option<bool>,
    max_retries: Option<u32>,
    retry_delay_ms: Option<u64>,
}

async fn create_webhook(
    State(state): State<ApiState>,
    Json(body): Json<CreateWebhookBody>,
) -> impl IntoResponse {
    if let Err(e) = crate::webhooks::validate_webhook_url(&body.url) {
        return error_response(StatusCode::BAD_REQUEST, &e.to_string()).into_response();
    }
    let webhook_type = crate::WebhookType::parse_str(&body.webhook_type);
    let min_severity = parse_alert_severity(body.min_severity.as_deref().unwrap_or("Warning"));

    let config = crate::WebhookConfig {
        id: Uuid::new_v4().to_string(),
        name: body.name,
        url: body.url,
        webhook_type,
        enabled: body.enabled.unwrap_or(true),
        secret: body.secret,
        min_severity,
        headers: body.headers.unwrap_or_default(),
        cooldown_seconds: body.cooldown_seconds.unwrap_or(300),
        last_fired: None,
        include_snapshot: body.include_snapshot.unwrap_or(false),
        max_retries: body.max_retries.unwrap_or(3).min(10),
        retry_delay_ms: body.retry_delay_ms.unwrap_or(2000),
    };

    match state.store.insert_webhook_config(&config) {
        Ok(()) => {
            if let Some(ref wd) = state.webhook_dispatcher {
                if let Ok(all) = state.store.get_webhook_configs() {
                    wd.update_configs(all);
                }
            }
            (StatusCode::CREATED, success_response(&config)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn update_webhook(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(body): Json<CreateWebhookBody>,
) -> impl IntoResponse {
    if let Err(e) = crate::webhooks::validate_webhook_url(&body.url) {
        return error_response(StatusCode::BAD_REQUEST, &e.to_string()).into_response();
    }
    let webhook_type = crate::WebhookType::parse_str(&body.webhook_type);
    let min_severity = parse_alert_severity(body.min_severity.as_deref().unwrap_or("Warning"));

    let config = crate::WebhookConfig {
        id,
        name: body.name,
        url: body.url,
        webhook_type,
        enabled: body.enabled.unwrap_or(true),
        secret: body.secret,
        min_severity,
        headers: body.headers.unwrap_or_default(),
        cooldown_seconds: body.cooldown_seconds.unwrap_or(300),
        last_fired: None,
        include_snapshot: body.include_snapshot.unwrap_or(false),
        max_retries: body.max_retries.unwrap_or(3).min(10),
        retry_delay_ms: body.retry_delay_ms.unwrap_or(2000),
    };

    match state.store.update_webhook_config(&config) {
        Ok(()) => {
            if let Some(ref wd) = state.webhook_dispatcher {
                if let Ok(all) = state.store.get_webhook_configs() {
                    wd.update_configs(all);
                }
            }
            (StatusCode::OK, success_response(&config)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn delete_webhook(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.delete_webhook_config(&id) {
        Ok(()) => {
            if let Some(ref wd) = state.webhook_dispatcher {
                if let Ok(all) = state.store.get_webhook_configs() {
                    wd.update_configs(all);
                }
            }
            let payload = serde_json::json!({"id": id, "status": "deleted"});
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn test_webhook(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match &state.webhook_dispatcher {
        Some(wd) => match wd.test_webhook(&id).await {
            Ok((status_code, body)) => {
                let payload = serde_json::json!({"status_code": status_code, "response": body});
                (StatusCode::OK, success_response(payload)).into_response()
            }
            Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
        },
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Webhooks not configured").into_response(),
    }
}

async fn get_webhook_log(State(state): State<ApiState>) -> impl IntoResponse {
    match state.store.get_webhook_log(100) {
        Ok(log) => (StatusCode::OK, success_response(&log)).into_response(),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

// ── Security Handlers (Phase 8) ──

async fn get_tls_status(State(state): State<ApiState>) -> impl IntoResponse {
    match &state.tls_provider {
        Some(tp) => {
            let status = tp.read().get_status();
            (StatusCode::OK, success_response(status)).into_response()
        }
        None => {
            let payload = serde_json::json!({"enabled": false, "message": "TLS not configured"});
            (StatusCode::OK, success_response(payload)).into_response()
        }
    }
}

async fn regenerate_tls_cert(State(state): State<ApiState>) -> impl IntoResponse {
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
            match tp.write().generate_self_signed(&hostname, &data_dir) {
                Ok((cert_path, key_path)) => {
                    let payload = serde_json::json!({
                        "status": "regenerated",
                        "cert_path": cert_path,
                        "key_path": key_path,
                    });
                    (StatusCode::OK, success_response(payload)).into_response()
                }
                Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
            }
        }
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "TLS not configured").into_response(),
    }
}

async fn rotate_auth_token(State(state): State<ApiState>) -> impl IntoResponse {
    let new_token = Uuid::new_v4().to_string();
    state.config.write().api_auth_token = Some(new_token.clone());
    let payload = serde_json::json!({
        "status": "rotated",
        "token": new_token,
    });
    (StatusCode::OK, success_response(payload))
}

// ── Fleet Export & Peer Sensors Handlers (Phase 8) ──

async fn get_peer_remote_sensors(
    State(state): State<ApiState>,
    Path(peer_id): Path<String>,
) -> impl IntoResponse {
    match &state.fleet_manager {
        Some(fm) => match fm.get_peer(&peer_id) {
            Some(peer) => {
                let client = crate::fleet::client::FleetClient::new_insecure(5000)
                    .map_err(|e| e.to_string());
                match client {
                    Ok(c) => {
                        match c.get_subsystem(&peer, "sensors").await {
                            Ok(data) => (StatusCode::OK, success_response(data)).into_response(),
                            Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
                        }
                    }
                    Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e).into_response(),
                }
            }
            None => error_response(StatusCode::NOT_FOUND, "Peer not found").into_response(),
        },
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Fleet not enabled").into_response(),
    }
}

async fn fleet_export(
    State(state): State<ApiState>,
    Path(format): Path<String>,
) -> impl IntoResponse {
    match &state.fleet_manager {
        Some(fm) => {
            let snapshot = fm.get_fleet_snapshot().await;
            let result = match format.as_str() {
                "csv" => state.export_engine.fleet_export_csv(&snapshot),
                "html" => state.export_engine.fleet_export_html(&snapshot),
                _ => Err(anyhow::anyhow!("Unsupported format: {format}. Use csv or html.")),
            };
            match result {
                Ok(path) => {
                    let payload = serde_json::json!({
                        "status": "export_complete",
                        "format": format,
                        "path": path.to_string_lossy(),
                    });
                    (StatusCode::OK, success_response(payload)).into_response()
                }
                Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
            }
        }
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Fleet not enabled").into_response(),
    }
}

async fn validate_auth_token(State(state): State<ApiState>) -> impl IntoResponse {
    let has_token = state.config.read().api_auth_token.is_some();
    let payload = serde_json::json!({
        "valid": true,
        "authenticated": has_token,
    });
    (StatusCode::OK, success_response(payload))
}

// ── WebSocket Handler ──

async fn ws_stream(
    ws: WebSocketUpgrade,
    State(state): State<ApiState>,
) -> impl IntoResponse {
    ws.on_upgrade(|socket| handle_ws(socket, state))
}

async fn handle_ws(mut socket: WebSocket, state: ApiState) {
    let mut rx = state.event_tx.subscribe();

    loop {
        tokio::select! {
            recv_res = rx.recv() => {
                match recv_res {
                    Ok(event) => {
                        if let Ok(json) = serde_json::to_string(&event) {
                            if socket.send(ws::Message::Text(json)).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        tracing::debug!("WebSocket subscriber lagged by {n} events");
                        continue;
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            ws_msg = socket.recv() => {
                match ws_msg {
                    Some(Ok(ws::Message::Close(_))) | None => break,
                    Some(Ok(ws::Message::Ping(data))) => {
                        if socket.send(ws::Message::Pong(data)).await.is_err() {
                            break;
                        }
                    }
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

// ══════════════════════════════════════════════════════════════════════════
// Phase 10 Handlers
// ══════════════════════════════════════════════════════════════════════════

// ── Named Snapshot Query / Body Structs ──

#[derive(Deserialize)]
struct NamedSnapshotListQuery {
    tag: Option<String>,
    since: Option<String>,
    until: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize)]
struct CaptureSnapshotBody {
    name: String,
    description: Option<String>,
    tags: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct UpdateNamedSnapshotBody {
    name: String,
    description: Option<String>,
    tags: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct CompareSnapshotsBody {
    snapshot_a: String,
    snapshot_b: String,
}

#[derive(Deserialize)]
struct ExportSnapshotBody {
    format: String,
}

// ── Named Snapshot Handlers ──

async fn capture_named_snapshot(
    State(state): State<ApiState>,
    Json(body): Json<CaptureSnapshotBody>,
) -> impl IntoResponse {
    let snap = match state.latest_snapshot.read().clone() {
        Some(s) => s,
        None => {
            return error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "No telemetry data collected yet",
            )
            .into_response()
        }
    };

    let collector = InventoryCollector::new();

    let config = state.config.read().clone();
    let weights = config.health_weights.clone();
    let health_engine = HealthScoreEngine::new(weights);
    let health_score = health_engine.compute(&snap);

    let named = NamedSnapshot {
        id: Uuid::new_v4().to_string(),
        name: body.name,
        description: body.description,
        tags: body.tags.unwrap_or_default(),
        created_at: Utc::now(),
        created_by: "api".to_string(),
        telemetry: snap.clone(),
        installed_software: collector.collect_software(),
        loaded_drivers: collector.collect_drivers(),
        startup_entries: collector.collect_startup(),
        system_services: collector.collect_services(),
        usb_devices: collector.collect_usb_devices(),
        display_monitors: collector.collect_monitors(),
        audio_endpoints: collector.collect_audio_endpoints(),
        environment_variables: collector.collect_env_vars(),
        recent_system_events: collector.collect_system_events(24),
        benchmark_scores: None,
        health_score,
    };

    let id = named.id.clone();
    match state.store.insert_named_snapshot(&named) {
        Ok(()) => {
            let payload = serde_json::json!({
                "id": id,
                "name": named.name,
                "status": "captured",
            });
            (StatusCode::CREATED, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn list_named_snapshots(
    State(state): State<ApiState>,
    Query(params): Query<NamedSnapshotListQuery>,
) -> impl IntoResponse {
    let limit = params.limit.unwrap_or(50);

    match state.store.list_named_snapshots(
        params.tag.as_deref(),
        params.since.as_deref(),
        params.until.as_deref(),
        limit,
    ) {
        Ok(summaries) => {
            let payload = serde_json::json!({
                "snapshots": summaries,
                "count": summaries.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn get_named_snapshot(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.get_named_snapshot(&id) {
        Ok(Some(snapshot)) => (StatusCode::OK, success_response(&snapshot)).into_response(),
        Ok(None) => error_response(StatusCode::NOT_FOUND, "Named snapshot not found").into_response(),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn get_named_snapshot_summary(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.get_named_snapshot(&id) {
        Ok(Some(snapshot)) => {
            let summary = NamedSnapshotSummary {
                id: snapshot.id,
                name: snapshot.name,
                description: snapshot.description,
                tags: snapshot.tags,
                created_at: snapshot.created_at,
                created_by: snapshot.created_by,
                health_score: snapshot.health_score.overall,
                software_count: snapshot.installed_software.len(),
                driver_count: snapshot.loaded_drivers.len(),
                service_count: snapshot.system_services.len(),
            };
            (StatusCode::OK, success_response(&summary)).into_response()
        }
        Ok(None) => error_response(StatusCode::NOT_FOUND, "Named snapshot not found").into_response(),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn get_named_snapshot_software(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.get_named_snapshot(&id) {
        Ok(Some(snapshot)) => {
            let payload = serde_json::json!({
                "software": snapshot.installed_software,
                "count": snapshot.installed_software.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Ok(None) => error_response(StatusCode::NOT_FOUND, "Named snapshot not found").into_response(),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn get_named_snapshot_drivers(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.get_named_snapshot(&id) {
        Ok(Some(snapshot)) => {
            let payload = serde_json::json!({
                "drivers": snapshot.loaded_drivers,
                "count": snapshot.loaded_drivers.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Ok(None) => error_response(StatusCode::NOT_FOUND, "Named snapshot not found").into_response(),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn get_named_snapshot_services(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.get_named_snapshot(&id) {
        Ok(Some(snapshot)) => {
            let payload = serde_json::json!({
                "services": snapshot.system_services,
                "count": snapshot.system_services.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Ok(None) => error_response(StatusCode::NOT_FOUND, "Named snapshot not found").into_response(),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn get_named_snapshot_devices(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.get_named_snapshot(&id) {
        Ok(Some(snapshot)) => {
            let payload = serde_json::json!({
                "usb_devices": snapshot.usb_devices,
                "monitors": snapshot.display_monitors,
                "audio_endpoints": snapshot.audio_endpoints,
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Ok(None) => error_response(StatusCode::NOT_FOUND, "Named snapshot not found").into_response(),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn get_named_snapshot_events(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.get_named_snapshot(&id) {
        Ok(Some(snapshot)) => {
            let payload = serde_json::json!({
                "events": snapshot.recent_system_events,
                "count": snapshot.recent_system_events.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Ok(None) => error_response(StatusCode::NOT_FOUND, "Named snapshot not found").into_response(),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn update_named_snapshot(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateNamedSnapshotBody>,
) -> impl IntoResponse {
    let tags = body.tags.unwrap_or_default();
    match state.store.update_named_snapshot(&id, &body.name, body.description.as_deref(), &tags) {
        Ok(()) => {
            let payload = serde_json::json!({
                "id": id,
                "status": "updated",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn delete_named_snapshot(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.delete_named_snapshot(&id) {
        Ok(()) => {
            let payload = serde_json::json!({
                "id": id,
                "status": "deleted",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn compare_snapshots(
    State(state): State<ApiState>,
    Json(body): Json<CompareSnapshotsBody>,
) -> impl IntoResponse {
    let snap_a = match state.store.get_named_snapshot(&body.snapshot_a) {
        Ok(Some(s)) => s,
        Ok(None) => {
            return error_response(
                StatusCode::NOT_FOUND,
                &format!("Snapshot not found: {}", body.snapshot_a),
            )
            .into_response()
        }
        Err(e) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    };

    let snap_b = match state.store.get_named_snapshot(&body.snapshot_b) {
        Ok(Some(s)) => s,
        Ok(None) => {
            return error_response(
                StatusCode::NOT_FOUND,
                &format!("Snapshot not found: {}", body.snapshot_b),
            )
            .into_response()
        }
        Err(e) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    };

    let comparison = compare_named_snapshots(&snap_a, &snap_b);
    (StatusCode::OK, success_response(&comparison)).into_response()
}

async fn export_named_snapshot(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(body): Json<ExportSnapshotBody>,
) -> impl IntoResponse {
    let snapshot = match state.store.get_named_snapshot(&id) {
        Ok(Some(s)) => s,
        Ok(None) => return error_response(StatusCode::NOT_FOUND, "Named snapshot not found").into_response(),
        Err(e) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    };

    let format = match body.format.to_lowercase().as_str() {
        "csv" => ExportFormat::Csv,
        "xlsx" => ExportFormat::Xlsx,
        "pdf" => ExportFormat::Pdf,
        "html" => ExportFormat::Html,
        _ => {
            return error_response(
                StatusCode::BAD_REQUEST,
                &format!("Unsupported export format: {}", body.format),
            )
            .into_response()
        }
    };

    let options = ExportOptions {
        format,
        title: format!("Named Snapshot: {}", snapshot.name),
        ..ExportOptions::default()
    };

    match state.export_engine.export(&snapshot.telemetry, &options) {
        Ok(path) => {
            let payload = serde_json::json!({
                "status": "export_complete",
                "snapshot_id": id,
                "format": body.format,
                "path": path.to_string_lossy(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

// ── Export Schedule Handlers (Phase 10) ──

async fn list_export_schedules(State(state): State<ApiState>) -> impl IntoResponse {
    match state.store.get_export_schedules() {
        Ok(schedules) => {
            let payload = serde_json::json!({
                "schedules": schedules,
                "count": schedules.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn create_export_schedule(
    State(state): State<ApiState>,
    Json(schedule): Json<ExportSchedule>,
) -> impl IntoResponse {
    match state.store.insert_export_schedule(&schedule) {
        Ok(()) => {
            let payload = serde_json::json!({
                "id": schedule.id,
                "name": schedule.name,
                "status": "created",
            });
            (StatusCode::CREATED, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn update_export_schedule(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(mut schedule): Json<ExportSchedule>,
) -> impl IntoResponse {
    schedule.id = id.clone();
    match state.store.update_export_schedule(&schedule) {
        Ok(()) => {
            let payload = serde_json::json!({
                "id": id,
                "status": "updated",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn delete_export_schedule(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.delete_export_schedule(&id) {
        Ok(()) => {
            let payload = serde_json::json!({
                "id": id,
                "status": "deleted",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn run_export_schedule(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    // Load the schedule to get its format/options
    let schedules = match state.store.get_export_schedules() {
        Ok(s) => s,
        Err(e) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    };

    let schedule = match schedules.iter().find(|s| s.id == id) {
        Some(s) => s.clone(),
        None => return error_response(StatusCode::NOT_FOUND, "Export schedule not found").into_response(),
    };

    let snap = match state.latest_snapshot.read().clone() {
        Some(s) => s,
        None => {
            return error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "No telemetry data collected yet",
            )
            .into_response()
        }
    };

    let options = ExportOptions {
        format: schedule.format.clone(),
        title: format!("Scheduled Export: {}", schedule.name),
        ..ExportOptions::default()
    };

    match state.export_engine.export(&snap, &options) {
        Ok(path) => {
            let payload = serde_json::json!({
                "status": "export_complete",
                "schedule_id": id,
                "path": path.to_string_lossy(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

// ── Sensor Correction Handlers (Phase 10) ──

async fn list_sensor_corrections(State(state): State<ApiState>) -> impl IntoResponse {
    match state.store.get_sensor_corrections() {
        Ok(corrections) => {
            let payload = serde_json::json!({
                "corrections": corrections,
                "count": corrections.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn add_sensor_correction(
    State(state): State<ApiState>,
    Json(correction): Json<SensorCorrection>,
) -> impl IntoResponse {
    match state.store.upsert_sensor_correction(&correction) {
        Ok(()) => {
            let payload = serde_json::json!({
                "sensor_id": correction.sensor_id,
                "status": "created",
            });
            (StatusCode::CREATED, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn update_sensor_correction(
    State(state): State<ApiState>,
    Path(sensor_id): Path<String>,
    Json(mut correction): Json<SensorCorrection>,
) -> impl IntoResponse {
    correction.sensor_id = sensor_id.clone();
    match state.store.upsert_sensor_correction(&correction) {
        Ok(()) => {
            let payload = serde_json::json!({
                "sensor_id": sensor_id,
                "status": "updated",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn delete_sensor_correction(
    State(state): State<ApiState>,
    Path(sensor_id): Path<String>,
) -> impl IntoResponse {
    match state.store.delete_sensor_correction(&sensor_id) {
        Ok(()) => {
            let payload = serde_json::json!({
                "sensor_id": sensor_id,
                "status": "deleted",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

// ── Health Score Handlers (Phase 10) ──

async fn get_health_score(State(state): State<ApiState>) -> impl IntoResponse {
    let snap = match state.latest_snapshot.read().clone() {
        Some(s) => s,
        None => {
            return error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "No telemetry data collected yet",
            )
            .into_response()
        }
    };

    let config = state.config.read().clone();
    let weights = config.health_weights.clone();
    let engine = HealthScoreEngine::new(weights);
    let score = engine.compute(&snap);

    // Persist the score
    if let Err(e) = state.store.insert_health_score(&score) {
        tracing::error!("Failed to persist health score: {e}");
    }

    (StatusCode::OK, success_response(&score)).into_response()
}

#[derive(Deserialize)]
struct HealthHistoryQuery {
    since: Option<String>,
    limit: Option<i64>,
}

async fn get_health_history(
    State(state): State<ApiState>,
    Query(params): Query<HealthHistoryQuery>,
) -> impl IntoResponse {
    let limit = params.limit.unwrap_or(100);

    match state.store.query_health_scores(params.since.as_deref(), limit) {
        Ok(scores) => {
            let payload = serde_json::json!({
                "scores": scores,
                "count": scores.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn get_health_weights(State(state): State<ApiState>) -> impl IntoResponse {
    let config = state.config.read().clone();
    let weights = config.health_weights.clone();
    (StatusCode::OK, success_response(&weights))
}

async fn update_health_weights(
    State(state): State<ApiState>,
    Json(weights): Json<SubsystemWeightConfig>,
) -> impl IntoResponse {
    state.config.write().health_weights = weights.clone();
    let _ = state.event_tx.send(GhostEvent::ConfigReloaded);
    let payload = serde_json::json!({
        "status": "updated",
        "weights": weights,
    });
    (StatusCode::OK, success_response(payload))
}

// ── Inventory Handlers (Phase 10) ──

async fn get_inventory_software(State(state): State<ApiState>) -> impl IntoResponse {
    // Try persisted inventory first, fall back to live collection
    match state.store.get_software_inventory() {
        Ok(software) if !software.is_empty() => {
            let payload = serde_json::json!({
                "software": software,
                "count": software.len(),
                "source": "database",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        _ => {
            let collector = InventoryCollector::new();
            let software = collector.collect_software();
            let payload = serde_json::json!({
                "software": software,
                "count": software.len(),
                "source": "live",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
    }
}

async fn get_inventory_drivers(State(state): State<ApiState>) -> impl IntoResponse {
    match state.store.get_driver_inventory() {
        Ok(drivers) if !drivers.is_empty() => {
            let payload = serde_json::json!({
                "drivers": drivers,
                "count": drivers.len(),
                "source": "database",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        _ => {
            let collector = InventoryCollector::new();
            let drivers = collector.collect_drivers();
            let payload = serde_json::json!({
                "drivers": drivers,
                "count": drivers.len(),
                "source": "live",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
    }
}

async fn get_inventory_services(State(_state): State<ApiState>) -> impl IntoResponse {
    let collector = InventoryCollector::new();
    let services = collector.collect_services();
    let payload = serde_json::json!({
        "services": services,
        "count": services.len(),
    });
    (StatusCode::OK, success_response(payload))
}

async fn get_inventory_startup(State(_state): State<ApiState>) -> impl IntoResponse {
    let collector = InventoryCollector::new();
    let startup = collector.collect_startup();
    let payload = serde_json::json!({
        "startup_entries": startup,
        "count": startup.len(),
    });
    (StatusCode::OK, success_response(payload))
}

async fn refresh_inventory(State(state): State<ApiState>) -> impl IntoResponse {
    let store = state.store.clone();
    match tokio::task::spawn_blocking(move || {
        let collector = InventoryCollector::new();
        let software = collector.collect_software();
        let drivers = collector.collect_drivers();
        let services = collector.collect_services();
        let startup = collector.collect_startup();
        let scan_ts = Utc::now().to_rfc3339();
        if let Err(e) = store.insert_software_inventory(&scan_ts, &software) {
            tracing::warn!("Failed to persist software inventory: {e}");
        }
        if let Err(e) = store.insert_driver_inventory(&scan_ts, &drivers) {
            tracing::warn!("Failed to persist driver inventory: {e}");
        }
        (software.len(), drivers.len(), services.len(), startup.len())
    })
    .await
    {
        Ok((software_count, driver_count, service_count, startup_count)) => {
            let payload = serde_json::json!({
                "status": "refreshed",
                "software_count": software_count,
                "driver_count": driver_count,
                "service_count": service_count,
                "startup_count": startup_count,
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

// ── Device Handlers (Phase 10) ──

async fn get_devices_usb(State(_state): State<ApiState>) -> impl IntoResponse {
    let collector = InventoryCollector::new();
    let devices = collector.collect_usb_devices();
    let payload = serde_json::json!({
        "usb_devices": devices,
        "count": devices.len(),
    });
    (StatusCode::OK, success_response(payload))
}

async fn get_devices_monitors(State(_state): State<ApiState>) -> impl IntoResponse {
    let collector = InventoryCollector::new();
    let monitors = collector.collect_monitors();
    let payload = serde_json::json!({
        "monitors": monitors,
        "count": monitors.len(),
    });
    (StatusCode::OK, success_response(payload))
}

async fn get_devices_audio(State(_state): State<ApiState>) -> impl IntoResponse {
    let collector = InventoryCollector::new();
    let endpoints = collector.collect_audio_endpoints();
    let payload = serde_json::json!({
        "audio_endpoints": endpoints,
        "count": endpoints.len(),
    });
    (StatusCode::OK, success_response(payload))
}

async fn refresh_devices(State(_state): State<ApiState>) -> impl IntoResponse {
    let collector = InventoryCollector::new();
    let usb = collector.collect_usb_devices();
    let monitors = collector.collect_monitors();
    let audio = collector.collect_audio_endpoints();

    let payload = serde_json::json!({
        "status": "refreshed",
        "usb_count": usb.len(),
        "monitor_count": monitors.len(),
        "audio_count": audio.len(),
    });
    (StatusCode::OK, success_response(payload))
}

// ── Event Handlers (Phase 10) ──

#[derive(Deserialize)]
struct EventQuery {
    since: Option<String>,
    level: Option<String>,
    source: Option<String>,
    limit: Option<i64>,
}

async fn get_events(
    State(state): State<ApiState>,
    Query(params): Query<EventQuery>,
) -> impl IntoResponse {
    let limit = params.limit.unwrap_or(100);

    match state.store.query_system_events(
        params.since.as_deref(),
        params.level.as_deref(),
        params.source.as_deref(),
        limit,
    ) {
        Ok(events) => {
            let payload = serde_json::json!({
                "events": events,
                "count": events.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn get_events_summary(State(state): State<ApiState>) -> impl IntoResponse {
    match state.store.query_system_events(None, None, None, 1000) {
        Ok(events) => {
            let collector = InventoryCollector::new();
            let summary = collector.get_event_summary(&events);
            (StatusCode::OK, success_response(&summary)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

// ── Thermal Prediction Handlers (Phase 10) ──

async fn get_thermal_predictions(State(state): State<ApiState>) -> impl IntoResponse {
    let predictor = ThermalPredictor::default();
    let predictions = predictor.predict_all(&state.sensor_history);
    let payload = serde_json::json!({
        "predictions": predictions,
        "count": predictions.len(),
    });
    (StatusCode::OK, success_response(payload))
}

async fn get_thermal_prediction_for_sensor(
    State(state): State<ApiState>,
    Path(sensor_id): Path<String>,
) -> impl IntoResponse {
    let predictor = ThermalPredictor::default();

    let readings = match state.sensor_history.get(&sensor_id) {
        Some(entry) => entry.value().clone(),
        None => {
            return error_response(
                StatusCode::NOT_FOUND,
                &format!("No sensor history found for: {}", sensor_id),
            )
            .into_response()
        }
    };

    let sensor_label = readings
        .last()
        .map(|r| r.label.clone())
        .unwrap_or_default();

    let critical_threshold = readings
        .last()
        .and_then(|r| r.critical_threshold)
        .unwrap_or(95.0);
    let warning_threshold = critical_threshold - 10.0;

    let prediction = predictor.predict(
        &sensor_id,
        &sensor_label,
        &readings,
        warning_threshold,
        critical_threshold,
    );

    match prediction {
        Some(pred) => (StatusCode::OK, success_response(&pred)).into_response(),
        None => {
            let payload = serde_json::json!({
                "sensor_id": sensor_id,
                "prediction": null,
                "message": "Insufficient data or no clear trend for prediction",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
    }
}

// ── Backup/Restore Handlers (Phase 10) ──

#[derive(Deserialize)]
struct CreateBackupBody {}

async fn create_backup(
    State(state): State<ApiState>,
    _body: Option<Json<CreateBackupBody>>,
) -> impl IntoResponse {
    let bm = match &state.backup_manager {
        Some(bm) => bm.clone(),
        None => return error_response(StatusCode::SERVICE_UNAVAILABLE, "Backup manager not configured").into_response(),
    };

    let db_path = state.config.read().db_path.clone();
    let store = state.store.clone();
    match tokio::task::spawn_blocking(move || bm.create_backup(&db_path)).await {
        Ok(Ok(manifest)) => {
            // Persist backup record
            if let Err(e) = store.insert_backup_record(&manifest) {
                tracing::error!("Failed to persist backup record: {e}");
            }
            (StatusCode::CREATED, success_response(&manifest)).into_response()
        }
        Ok(Err(e)) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn list_backups(State(state): State<ApiState>) -> impl IntoResponse {
    let bm = match &state.backup_manager {
        Some(bm) => bm.clone(),
        None => return error_response(StatusCode::SERVICE_UNAVAILABLE, "Backup manager not configured").into_response(),
    };

    match bm.list_backups() {
        Ok(backups) => {
            let payload = serde_json::json!({
                "backups": backups,
                "count": backups.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct RestoreBackupBody {
    source_path: String,
    merge_mode: Option<String>,
    restore_config: Option<bool>,
    restore_corrections: Option<bool>,
    restore_alert_rules: Option<bool>,
}

async fn restore_backup(
    State(state): State<ApiState>,
    Json(body): Json<RestoreBackupBody>,
) -> impl IntoResponse {
    let bm = match &state.backup_manager {
        Some(bm) => bm.clone(),
        None => return error_response(StatusCode::SERVICE_UNAVAILABLE, "Backup manager not configured").into_response(),
    };

    let merge_mode = match body.merge_mode.as_deref() {
        Some("merge") | Some("Merge") => MergeMode::Merge,
        _ => MergeMode::Replace,
    };

    let options = RestoreOptions {
        source_path: body.source_path,
        merge_mode,
        restore_config: body.restore_config.unwrap_or(true),
        restore_corrections: body.restore_corrections.unwrap_or(true),
        restore_alert_rules: body.restore_alert_rules.unwrap_or(true),
    };

    let db_path = state.config.read().db_path.clone();
    let source_display = options.source_path.clone();
    match tokio::task::spawn_blocking(move || bm.restore_backup(&options, &db_path)).await {
        Ok(Ok(())) => {
            let payload = serde_json::json!({
                "status": "restored",
                "source": source_display,
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Ok(Err(e)) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn get_backup_status(State(state): State<ApiState>) -> impl IntoResponse {
    match &state.backup_manager {
        Some(bm) => {
            let status = bm.get_status();
            (StatusCode::OK, success_response(&status)).into_response()
        }
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Backup manager not configured").into_response(),
    }
}

async fn delete_backup(
    State(state): State<ApiState>,
    Path(filename): Path<String>,
) -> impl IntoResponse {
    let bm = match &state.backup_manager {
        Some(bm) => bm.clone(),
        None => return error_response(StatusCode::SERVICE_UNAVAILABLE, "Backup manager not configured").into_response(),
    };

    match bm.delete_backup(&filename) {
        Ok(()) => {
            // Strip .ghostpak suffix to match backup_history.id
            let record_id = filename.strip_suffix(".ghostpak").unwrap_or(&filename);
            let _ = state.store.delete_backup_record(record_id);
            let payload = serde_json::json!({
                "filename": filename,
                "status": "deleted",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

// ── Rate Limiting Handlers (Phase 10) ──

async fn get_ratelimit_config(State(state): State<ApiState>) -> impl IntoResponse {
    match &state.rate_limiter {
        Some(rl) => {
            let config = rl.get_config();
            (StatusCode::OK, success_response(&config)).into_response()
        }
        None => {
            let payload = serde_json::json!({
                "enabled": false,
                "message": "Rate limiter not configured",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
    }
}

async fn update_ratelimit_config(
    State(state): State<ApiState>,
    Json(config): Json<RateLimitConfig>,
) -> impl IntoResponse {
    match &state.rate_limiter {
        Some(rl) => {
            rl.update_config(config.clone());
            let payload = serde_json::json!({
                "status": "updated",
                "config": config,
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        None => error_response(StatusCode::SERVICE_UNAVAILABLE, "Rate limiter not configured").into_response(),
    }
}

async fn get_ratelimit_status(State(state): State<ApiState>) -> impl IntoResponse {
    match &state.rate_limiter {
        Some(rl) => {
            let config = rl.get_config();
            let bucket_count = rl.buckets.len();
            let payload = serde_json::json!({
                "enabled": config.enabled,
                "requests_per_minute": config.requests_per_minute,
                "burst_size": config.burst_size,
                "active_buckets": bucket_count,
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        None => {
            let payload = serde_json::json!({
                "enabled": false,
                "message": "Rate limiter not configured",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
    }
}

// ── Benchmark Baseline Handlers (Phase 10) ──

async fn list_benchmark_baselines(State(state): State<ApiState>) -> impl IntoResponse {
    match state.store.get_benchmark_baselines() {
        Ok(baselines) => {
            let payload = serde_json::json!({
                "baselines": baselines,
                "count": baselines.len(),
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn create_benchmark_baseline(
    State(state): State<ApiState>,
    Json(baseline): Json<BenchmarkBaseline>,
) -> impl IntoResponse {
    match state.store.insert_benchmark_baseline(&baseline) {
        Ok(()) => {
            let payload = serde_json::json!({
                "id": baseline.id,
                "name": baseline.name,
                "status": "created",
            });
            (StatusCode::CREATED, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn activate_benchmark_baseline(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.activate_benchmark_baseline(&id) {
        Ok(()) => {
            let payload = serde_json::json!({
                "id": id,
                "status": "activated",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn delete_benchmark_baseline(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.store.delete_benchmark_baseline(&id) {
        Ok(()) => {
            let payload = serde_json::json!({
                "id": id,
                "status": "deleted",
            });
            (StatusCode::OK, success_response(payload)).into_response()
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn compare_benchmark_against_baseline(
    State(state): State<ApiState>,
    Path(result_id): Path<String>,
) -> impl IntoResponse {
    // Get the active baseline
    let baseline = match state.store.get_active_baseline() {
        Ok(Some(b)) => b,
        Ok(None) => {
            return error_response(
                StatusCode::NOT_FOUND,
                "No active baseline set. Create and activate a baseline first.",
            )
            .into_response()
        }
        Err(e) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    };

    // Get the benchmark result
    match state.store.query_benchmark_results(None, 1000) {
        Ok(results) => {
            match results.iter().find(|r| {
                // Match by the result ID field (integer or string)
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
            }) {
                Some(result) => {
                    let payload = serde_json::json!({
                        "result_id": result_id,
                        "baseline": baseline,
                        "result": result,
                        "comparison": "See baseline.scores vs result scores for delta analysis",
                    });
                    (StatusCode::OK, success_response(payload)).into_response()
                }
                None => error_response(StatusCode::NOT_FOUND, "Benchmark result not found").into_response(),
            }
        }
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

async fn get_benchmark_references(State(_state): State<ApiState>) -> impl IntoResponse {
    // Reference scores are static/hardcoded comparison data
    let references: Vec<ReferenceScore> = vec![
        ReferenceScore {
            hardware_name: "Intel Core i9-13900K".to_string(),
            category: "desktop_high_end".to_string(),
            scores: BenchmarkScoreSet {
                cpu_integer: Some(95000.0),
                cpu_float: Some(88000.0),
                memory_bandwidth_write: Some(45000.0),
                memory_bandwidth_read: Some(52000.0),
                memory_bandwidth_copy: Some(48000.0),
                stability_passed: Some(true),
                stability_peak_temp: Some(85.0),
                stability_throttle_events: Some(0),
            },
            source: "reference_database".to_string(),
        },
        ReferenceScore {
            hardware_name: "AMD Ryzen 9 7950X".to_string(),
            category: "desktop_high_end".to_string(),
            scores: BenchmarkScoreSet {
                cpu_integer: Some(92000.0),
                cpu_float: Some(90000.0),
                memory_bandwidth_write: Some(44000.0),
                memory_bandwidth_read: Some(51000.0),
                memory_bandwidth_copy: Some(47000.0),
                stability_passed: Some(true),
                stability_peak_temp: Some(82.0),
                stability_throttle_events: Some(0),
            },
            source: "reference_database".to_string(),
        },
        ReferenceScore {
            hardware_name: "Intel Core i7-13700K".to_string(),
            category: "desktop_mid_range".to_string(),
            scores: BenchmarkScoreSet {
                cpu_integer: Some(78000.0),
                cpu_float: Some(72000.0),
                memory_bandwidth_write: Some(42000.0),
                memory_bandwidth_read: Some(49000.0),
                memory_bandwidth_copy: Some(45000.0),
                stability_passed: Some(true),
                stability_peak_temp: Some(80.0),
                stability_throttle_events: Some(0),
            },
            source: "reference_database".to_string(),
        },
    ];

    let payload = serde_json::json!({
        "references": references,
        "count": references.len(),
    });
    (StatusCode::OK, success_response(payload))
}

async fn get_security_posture_handler(State(state): State<ApiState>) -> impl IntoResponse {
    let processes = state
        .latest_snapshot
        .read()
        .as_ref()
        .map(|s| s.processes.clone())
        .unwrap_or_default();

    let api_input = {
        let cfg = state.config.read();
        let tls_enabled = state
            .tls_provider
            .as_ref()
            .is_some_and(|tp| tp.read().get_status()["enabled"].as_bool().unwrap_or(false));
        crate::security::ApiSecurityInput {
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

    match tokio::task::spawn_blocking(move || {
        crate::security::collect_security_posture(&processes, &api_input)
    })
    .await
    {
        Ok(posture) => (StatusCode::OK, success_response(posture)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Security scan failed: {e}"),
        )
        .into_response(),
    }
}
