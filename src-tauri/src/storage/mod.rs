pub mod retention;

use crate::*;
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::params;
use chrono::{DateTime, Utc};

// ── GhostStore ──

pub struct GhostStore {
    pool: Pool<SqliteConnectionManager>,
}

impl GhostStore {
    /// Create a new GhostStore backed by a SQLite database at `db_path`.
    /// The connection pool is configured with a max size of 8 and several
    /// performance-oriented PRAGMAs are applied to every connection.
    pub fn new(db_path: &str) -> anyhow::Result<Self> {
        let manager = SqliteConnectionManager::file(db_path).with_init(|conn| {
            conn.execute_batch(
                "PRAGMA busy_timeout = 5000;
                 PRAGMA synchronous  = NORMAL;
                 PRAGMA foreign_keys = ON;
                 PRAGMA cache_size   = -64000;
                 PRAGMA temp_store   = MEMORY;
                 PRAGMA mmap_size    = 268435456;",
            )
        });
        let pool = r2d2::Pool::builder()
            .max_size(8)
            .build(manager)?;

        {
            let conn = pool.get()?;
            conn.execute_batch("PRAGMA journal_mode = WAL;")?;
        }

        Ok(Self { pool })
    }

    pub fn get_config_value(&self, key: &str) -> anyhow::Result<Option<String>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare("SELECT value FROM config WHERE key = ?1")?;
        let mut rows = stmt.query_map(params![key], |row| row.get::<_, String>(0))?;
        match rows.next() {
            Some(Ok(val)) => Ok(Some(val)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    pub fn set_config_value(&self, key: &str, value: &str) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        conn.execute(
            "INSERT OR REPLACE INTO config (key, value, updated_at) VALUES (?1, ?2, ?3)",
            params![key, value, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    // ── Migrations ──

    /// Create all tables and indexes if they do not already exist.
    pub fn run_migrations(&self) -> anyhow::Result<()> {
        let conn = self.pool.get()?;

        conn.execute_batch(
            "
            -- Apply PRAGMAs (idempotent, fast)
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous  = NORMAL;
            PRAGMA cache_size   = -64000;
            PRAGMA temp_store   = MEMORY;
            PRAGMA mmap_size    = 268435456;

            -- 1. snapshots
            CREATE TABLE IF NOT EXISTS snapshots (
                id         INTEGER PRIMARY KEY,
                timestamp  TEXT NOT NULL,
                hostname   TEXT NOT NULL,
                data       TEXT NOT NULL,
                created_at TEXT DEFAULT (datetime('now'))
            );

            -- 2. sensor_log
            CREATE TABLE IF NOT EXISTS sensor_log (
                id        INTEGER PRIMARY KEY,
                timestamp TEXT NOT NULL,
                sensor_id TEXT NOT NULL,
                label     TEXT NOT NULL,
                category  TEXT NOT NULL,
                value     REAL NOT NULL,
                unit      TEXT NOT NULL,
                status    TEXT NOT NULL
            );

            -- 3. cpu_metrics
            CREATE TABLE IF NOT EXISTS cpu_metrics (
                id           INTEGER PRIMARY KEY,
                timestamp    TEXT NOT NULL,
                global_usage REAL NOT NULL,
                temperature  REAL,
                voltage      REAL,
                power_watts  REAL,
                core_data    TEXT
            );

            -- 4. gpu_metrics
            CREATE TABLE IF NOT EXISTS gpu_metrics (
                id            INTEGER PRIMARY KEY,
                timestamp     TEXT NOT NULL,
                gpu_index     INTEGER DEFAULT 0,
                usage_percent REAL NOT NULL,
                vram_used_mb  INTEGER NOT NULL,
                temperature   REAL NOT NULL,
                fan_speed     INTEGER,
                power_watts   REAL,
                clock_core    INTEGER NOT NULL,
                clock_memory  INTEGER NOT NULL
            );

            -- 5. memory_metrics
            CREATE TABLE IF NOT EXISTS memory_metrics (
                id            INTEGER PRIMARY KEY,
                timestamp     TEXT NOT NULL,
                used_bytes    INTEGER NOT NULL,
                total_bytes   INTEGER NOT NULL,
                usage_percent REAL NOT NULL,
                swap_used     INTEGER NOT NULL,
                swap_total    INTEGER NOT NULL
            );

            -- 6. network_metrics
            CREATE TABLE IF NOT EXISTS network_metrics (
                id              INTEGER PRIMARY KEY,
                timestamp       TEXT NOT NULL,
                interface_name  TEXT NOT NULL,
                bytes_sent      INTEGER NOT NULL,
                bytes_received  INTEGER NOT NULL,
                packets_sent    INTEGER NOT NULL,
                packets_received INTEGER NOT NULL
            );

            -- 7. alerts
            CREATE TABLE IF NOT EXISTS alerts (
                id           INTEGER PRIMARY KEY,
                alert_id     TEXT NOT NULL,
                rule_id      TEXT NOT NULL,
                rule_name    TEXT NOT NULL,
                timestamp    TEXT NOT NULL,
                severity     TEXT NOT NULL,
                category     TEXT NOT NULL,
                title        TEXT NOT NULL,
                message      TEXT NOT NULL,
                sensor_id    TEXT,
                value        REAL,
                threshold    REAL,
                acknowledged INTEGER DEFAULT 0,
                created_at   TEXT DEFAULT (datetime('now'))
            );

            -- 8. alert_rules
            CREATE TABLE IF NOT EXISTS alert_rules (
                id         INTEGER PRIMARY KEY,
                name       TEXT NOT NULL,
                sensor_id  TEXT,
                category   TEXT NOT NULL,
                condition  TEXT NOT NULL,
                threshold  REAL NOT NULL,
                severity   TEXT DEFAULT 'Warning',
                enabled    INTEGER DEFAULT 1,
                cooldown_s INTEGER DEFAULT 300,
                last_fired TEXT,
                created_at TEXT DEFAULT (datetime('now'))
            );

            -- 9. benchmark_results
            CREATE TABLE IF NOT EXISTS benchmark_results (
                id            INTEGER PRIMARY KEY,
                timestamp     TEXT NOT NULL,
                test_name     TEXT NOT NULL,
                score         REAL NOT NULL,
                details       TEXT,
                duration_secs REAL NOT NULL
            );

            -- 10. export_history
            CREATE TABLE IF NOT EXISTS export_history (
                id           INTEGER PRIMARY KEY,
                timestamp    TEXT NOT NULL,
                format       TEXT NOT NULL,
                path         TEXT NOT NULL,
                size_bytes   INTEGER NOT NULL,
                record_count INTEGER NOT NULL
            );

            -- 11. config
            CREATE TABLE IF NOT EXISTS config (
                key        TEXT PRIMARY KEY,
                value      TEXT NOT NULL,
                updated_at TEXT
            );

            -- 12. fleet_peers (Phase 8)
            CREATE TABLE IF NOT EXISTS fleet_peers (
                id         INTEGER PRIMARY KEY,
                peer_id    TEXT NOT NULL UNIQUE,
                hostname   TEXT NOT NULL,
                address    TEXT NOT NULL,
                auth_required INTEGER DEFAULT 0,
                auth_token TEXT,
                discovery_method TEXT DEFAULT 'Manual',
                status     TEXT DEFAULT 'Discovered',
                last_seen  TEXT,
                latency_ms INTEGER,
                version    TEXT,
                os_info    TEXT,
                use_tls    INTEGER DEFAULT 0,
                enabled    INTEGER DEFAULT 1,
                added_at   TEXT NOT NULL,
                updated_at TEXT DEFAULT (datetime('now'))
            );

            -- 13. webhook_configs (Phase 8)
            CREATE TABLE IF NOT EXISTS webhook_configs (
                id         INTEGER PRIMARY KEY,
                webhook_id TEXT NOT NULL UNIQUE,
                name       TEXT NOT NULL,
                url        TEXT NOT NULL,
                webhook_type TEXT NOT NULL DEFAULT 'Generic',
                enabled    INTEGER DEFAULT 1,
                secret     TEXT,
                headers_json TEXT,
                min_severity TEXT DEFAULT 'Warning',
                cooldown_seconds INTEGER DEFAULT 60,
                last_fired TEXT,
                include_snapshot INTEGER DEFAULT 0,
                max_retries INTEGER DEFAULT 3,
                retry_delay_ms INTEGER DEFAULT 2000,
                created_at TEXT DEFAULT (datetime('now')),
                updated_at TEXT DEFAULT (datetime('now'))
            );

            -- 14. webhook_log (Phase 8)
            CREATE TABLE IF NOT EXISTS webhook_log (
                id          INTEGER PRIMARY KEY,
                webhook_id  TEXT NOT NULL,
                alert_id    TEXT,
                timestamp   TEXT NOT NULL,
                status_code INTEGER,
                success     INTEGER NOT NULL,
                error_message TEXT,
                attempts    INTEGER DEFAULT 1,
                payload_size INTEGER
            );

            -- Indexes
            CREATE INDEX IF NOT EXISTS idx_snapshots_timestamp     ON snapshots(timestamp);
            CREATE INDEX IF NOT EXISTS idx_snapshots_hostname      ON snapshots(hostname);
            CREATE INDEX IF NOT EXISTS idx_sensor_log_timestamp    ON sensor_log(timestamp);
            CREATE INDEX IF NOT EXISTS idx_sensor_log_sensor_id    ON sensor_log(sensor_id);
            CREATE INDEX IF NOT EXISTS idx_sensor_log_category     ON sensor_log(category);
            CREATE INDEX IF NOT EXISTS idx_cpu_metrics_timestamp   ON cpu_metrics(timestamp);
            CREATE INDEX IF NOT EXISTS idx_gpu_metrics_timestamp   ON gpu_metrics(timestamp);
            CREATE INDEX IF NOT EXISTS idx_memory_metrics_timestamp ON memory_metrics(timestamp);
            CREATE INDEX IF NOT EXISTS idx_network_metrics_timestamp ON network_metrics(timestamp);
            CREATE INDEX IF NOT EXISTS idx_alerts_timestamp        ON alerts(timestamp);
            CREATE INDEX IF NOT EXISTS idx_alerts_severity         ON alerts(severity);
            CREATE INDEX IF NOT EXISTS idx_benchmark_results_timestamp ON benchmark_results(timestamp);
            CREATE INDEX IF NOT EXISTS idx_fleet_peers_peer_id ON fleet_peers(peer_id);
            CREATE INDEX IF NOT EXISTS idx_fleet_peers_status ON fleet_peers(status);
            CREATE INDEX IF NOT EXISTS idx_fleet_peers_enabled ON fleet_peers(enabled);
            CREATE INDEX IF NOT EXISTS idx_webhook_log_timestamp ON webhook_log(timestamp);
            CREATE INDEX IF NOT EXISTS idx_webhook_log_webhook_id ON webhook_log(webhook_id);

            -- Phase 10: Named Snapshots
            CREATE TABLE IF NOT EXISTS named_snapshots (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT,
                tags TEXT,
                created_at TEXT NOT NULL,
                created_by TEXT NOT NULL,
                telemetry_json TEXT NOT NULL,
                software_json TEXT,
                drivers_json TEXT,
                startup_json TEXT,
                services_json TEXT,
                devices_json TEXT,
                events_json TEXT,
                benchmarks_json TEXT,
                health_score REAL NOT NULL,
                size_bytes INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_ns_created ON named_snapshots(created_at);
            CREATE INDEX IF NOT EXISTS idx_ns_name ON named_snapshots(name);

            -- Phase 10: Export Schedules
            CREATE TABLE IF NOT EXISTS export_schedules (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                schedule_type TEXT NOT NULL,
                format TEXT NOT NULL,
                scope_json TEXT NOT NULL,
                output_directory TEXT NOT NULL,
                filename_template TEXT NOT NULL,
                post_actions_json TEXT,
                last_run TEXT,
                next_run TEXT,
                run_count INTEGER NOT NULL DEFAULT 0,
                last_error TEXT,
                created_at TEXT NOT NULL
            );

            -- Phase 10: Sensor Corrections
            CREATE TABLE IF NOT EXISTS sensor_corrections (
                sensor_id TEXT PRIMARY KEY,
                offset_val REAL NOT NULL DEFAULT 0.0,
                scale_factor REAL NOT NULL DEFAULT 1.0,
                label_override TEXT,
                notes TEXT,
                created_at TEXT NOT NULL
            );

            -- Phase 10: Health Score History
            CREATE TABLE IF NOT EXISTS health_scores (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp TEXT NOT NULL,
                overall REAL NOT NULL,
                grade TEXT NOT NULL,
                subsystems_json TEXT NOT NULL,
                factors_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_hs_timestamp ON health_scores(timestamp);

            -- Phase 10: Software Inventory
            CREATE TABLE IF NOT EXISTS software_inventory (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scan_timestamp TEXT NOT NULL,
                name TEXT NOT NULL,
                version TEXT,
                publisher TEXT,
                install_date TEXT,
                size_bytes INTEGER,
                architecture TEXT,
                source TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_sw_scan ON software_inventory(scan_timestamp);
            CREATE INDEX IF NOT EXISTS idx_sw_name ON software_inventory(name);

            -- Phase 10: Driver Inventory
            CREATE TABLE IF NOT EXISTS driver_inventory (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scan_timestamp TEXT NOT NULL,
                name TEXT NOT NULL,
                provider TEXT,
                version TEXT,
                device_class TEXT,
                device_name TEXT,
                is_signed INTEGER,
                signer TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_drv_scan ON driver_inventory(scan_timestamp);

            -- Phase 10: System Events
            CREATE TABLE IF NOT EXISTS system_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp TEXT NOT NULL,
                source TEXT NOT NULL,
                event_id INTEGER,
                level TEXT NOT NULL,
                category TEXT NOT NULL,
                message TEXT NOT NULL,
                provider TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_evt_timestamp ON system_events(timestamp);
            CREATE INDEX IF NOT EXISTS idx_evt_level ON system_events(level);

            -- Phase 10: Benchmark Baselines
            CREATE TABLE IF NOT EXISTS benchmark_baselines (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                created_at TEXT NOT NULL,
                is_active INTEGER NOT NULL DEFAULT 0,
                scores_json TEXT NOT NULL,
                context_json TEXT NOT NULL
            );

            -- Phase 10: Backup History
            CREATE TABLE IF NOT EXISTS backup_history (
                id TEXT PRIMARY KEY,
                created_at TEXT NOT NULL,
                archive_path TEXT NOT NULL,
                db_size_bytes INTEGER NOT NULL,
                snapshot_count INTEGER NOT NULL,
                named_snapshot_count INTEGER NOT NULL,
                checksum TEXT NOT NULL
            );
            ",
        )?;

        Ok(())
    }

    // ── Snapshot Dual-Write ──

    /// Persist a full system snapshot.  This performs a dual-write:
    ///   1. The entire snapshot is serialized to JSON and stored in `snapshots`.
    ///   2. Metric-specific tables are populated for efficient querying.
    pub fn insert_snapshot(&self, snapshot: &SystemSnapshot) -> anyhow::Result<()> {
        let mut conn = self.pool.get()?;
        let ts = snapshot.timestamp.to_rfc3339();
        let hostname = &snapshot.identity.hostname;
        let data = serde_json::to_string(snapshot)?;

        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO snapshots (timestamp, hostname, data) VALUES (?1, ?2, ?3)",
            params![ts, hostname, data],
        )?;

        // Dual-write into metric-specific tables within the same transaction
        self.insert_cpu_metrics_inner(&tx, snapshot);
        self.insert_gpu_metrics_inner(&tx, snapshot);
        self.insert_memory_metrics_inner(&tx, snapshot);
        self.insert_network_metrics_inner(&tx, snapshot);
        self.insert_sensor_readings_inner(&tx, snapshot);
        tx.commit()?;

        Ok(())
    }

    // ── CPU Metrics ──

    pub fn insert_cpu_metrics(&self, snap: &SystemSnapshot) {
        if let Ok(conn) = self.pool.get() {
            self.insert_cpu_metrics_inner(&conn, snap);
        }
    }

    fn insert_cpu_metrics_inner(
        &self,
        conn: &rusqlite::Connection,
        snap: &SystemSnapshot,
    ) {
        let ts = snap.cpu_metrics.timestamp.to_rfc3339();
        let global_usage = snap.cpu_metrics.global_usage_percent as f64;
        let temperature = snap.cpu_metrics.temperature_celsius.map(|v| v as f64);
        let voltage = snap.cpu_metrics.voltage.map(|v| v as f64);
        let power_watts = snap.cpu_metrics.power_draw_watts.map(|v| v as f64);

        // Encode per-core data as a compact JSON object
        let core_data = serde_json::json!({
            "usage": snap.cpu_metrics.per_core_usage,
            "frequency_mhz": snap.cpu_metrics.per_core_frequency_mhz,
            "temperature": snap.cpu_metrics.per_core_temperature,
            "throttle_detected": snap.cpu_metrics.throttle_detected,
        });
        let core_data_str = core_data.to_string();

        if let Err(e) = conn.execute(
            "INSERT INTO cpu_metrics (timestamp, global_usage, temperature, voltage, power_watts, core_data)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![ts, global_usage, temperature, voltage, power_watts, core_data_str],
        ) {
            tracing::error!("Failed to insert cpu_metrics: {e}");
        }
    }

    // ── GPU Metrics ──

    pub fn insert_gpu_metrics(&self, snap: &SystemSnapshot) {
        if let Ok(conn) = self.pool.get() {
            self.insert_gpu_metrics_inner(&conn, snap);
        }
    }

    fn insert_gpu_metrics_inner(
        &self,
        conn: &rusqlite::Connection,
        snap: &SystemSnapshot,
    ) {
        for (idx, gpu) in snap.gpu_metrics.iter().enumerate() {
            let ts = gpu.timestamp.to_rfc3339();
            let usage = gpu.gpu_usage_percent as f64;
            let vram = gpu.vram_used_mb as i64;
            let temp = gpu.temperature_celsius as f64;
            let fan = gpu.fan_speed_percent.map(|v| v as i64);
            let power = gpu.power_draw_watts.map(|v| v as f64);
            let clock_core = gpu.clock_core_mhz as i64;
            let clock_mem = gpu.clock_memory_mhz as i64;

            if let Err(e) = conn.execute(
                "INSERT INTO gpu_metrics (timestamp, gpu_index, usage_percent, vram_used_mb, temperature, fan_speed, power_watts, clock_core, clock_memory)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![ts, idx as i64, usage, vram, temp, fan, power, clock_core, clock_mem],
            ) {
                tracing::error!("Failed to insert gpu_metrics[{idx}]: {e}");
            }
        }
    }

    // ── Memory Metrics ──

    pub fn insert_memory_metrics(&self, snap: &SystemSnapshot) {
        if let Ok(conn) = self.pool.get() {
            self.insert_memory_metrics_inner(&conn, snap);
        }
    }

    fn insert_memory_metrics_inner(
        &self,
        conn: &rusqlite::Connection,
        snap: &SystemSnapshot,
    ) {
        let m = &snap.memory;
        let ts = m.timestamp.to_rfc3339();
        let used = m.used_bytes as i64;
        let total = m.total_bytes as i64;
        let pct = m.usage_percent as f64;
        let swap_used = m.swap_used_bytes as i64;
        let swap_total = m.swap_total_bytes as i64;

        if let Err(e) = conn.execute(
            "INSERT INTO memory_metrics (timestamp, used_bytes, total_bytes, usage_percent, swap_used, swap_total)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![ts, used, total, pct, swap_used, swap_total],
        ) {
            tracing::error!("Failed to insert memory_metrics: {e}");
        }
    }

    // ── Network Metrics ──

    pub fn insert_network_metrics(&self, snap: &SystemSnapshot) {
        if let Ok(conn) = self.pool.get() {
            self.insert_network_metrics_inner(&conn, snap);
        }
    }

    fn insert_network_metrics_inner(
        &self,
        conn: &rusqlite::Connection,
        snap: &SystemSnapshot,
    ) {
        for net in &snap.network_metrics {
            let ts = net.timestamp.to_rfc3339();
            let iface = &net.interface_name;
            let sent = net.bytes_sent as i64;
            let recv = net.bytes_received as i64;
            let psent = net.packets_sent as i64;
            let precv = net.packets_received as i64;

            if let Err(e) = conn.execute(
                "INSERT INTO network_metrics (timestamp, interface_name, bytes_sent, bytes_received, packets_sent, packets_received)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![ts, iface, sent, recv, psent, precv],
            ) {
                tracing::error!("Failed to insert network_metrics for {iface}: {e}");
            }
        }
    }

    // ── Sensor Readings (batch) ──

    pub fn insert_sensor_readings(&self, snap: &SystemSnapshot) {
        if let Ok(conn) = self.pool.get() {
            self.insert_sensor_readings_inner(&conn, snap);
        }
    }

    fn insert_sensor_readings_inner(
        &self,
        conn: &rusqlite::Connection,
        snap: &SystemSnapshot,
    ) {
        let sql = "INSERT INTO sensor_log (timestamp, sensor_id, label, category, value, unit, status)
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";

        let mut stmt = match conn.prepare_cached(sql) {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("Failed to prepare sensor_log insert: {e}");
                return;
            }
        };

        for sensor in &snap.sensors {
            let ts = sensor.timestamp.to_rfc3339();
            let cat = sensor.category.to_string();
            let status = sensor.status.to_string();

            if let Err(e) = stmt.execute(params![
                ts,
                sensor.sensor_id,
                sensor.label,
                cat,
                sensor.value,
                sensor.unit,
                status,
            ]) {
                tracing::error!("Failed to insert sensor_log {}: {e}", sensor.sensor_id);
            }
        }
    }

    // ── Alerts ──

    /// Insert a triggered alert into the alerts table.
    pub fn insert_alert(&self, alert: &Alert) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let ts = alert.timestamp.to_rfc3339();
        let severity = alert.severity.to_string();
        let ack: i64 = if alert.acknowledged { 1 } else { 0 };

        conn.execute(
            "INSERT INTO alerts (alert_id, rule_id, rule_name, timestamp, severity, category, title, message, sensor_id, value, threshold, acknowledged)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                alert.id,
                alert.rule_id,
                alert.rule_name,
                ts,
                severity,
                alert.category,
                alert.title,
                alert.message,
                alert.sensor_id,
                alert.current_value,
                alert.threshold,
                ack,
            ],
        )?;

        Ok(())
    }

    /// Acknowledge an alert by its row id.
    pub fn acknowledge_alert(&self, alert_id: &str) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        conn.execute(
            "UPDATE alerts SET acknowledged = 1 WHERE alert_id = ?1",
            params![alert_id],
        )?;
        Ok(())
    }

    /// Query alerts with optional filters on severity, acknowledged state, and
    /// a time floor.  Results are ordered newest-first up to `limit`.
    pub fn query_alerts(
        &self,
        severity: Option<&str>,
        acknowledged: Option<bool>,
        since: Option<DateTime<Utc>>,
        limit: i64,
    ) -> anyhow::Result<Vec<Alert>> {
        let conn = self.pool.get()?;

        let mut sql = String::from("SELECT alert_id, rule_id, rule_name, timestamp, severity, category, title, message, sensor_id, value, threshold, acknowledged FROM alerts WHERE 1=1");
        let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();
        let mut idx = 1u32;

        if let Some(sev) = severity {
            sql.push_str(&format!(" AND severity = ?{idx}"));
            param_values.push(Box::new(sev.to_string()));
            idx += 1;
        }

        if let Some(ack) = acknowledged {
            let v: i64 = if ack { 1 } else { 0 };
            sql.push_str(&format!(" AND acknowledged = ?{idx}"));
            param_values.push(Box::new(v));
            idx += 1;
        }

        if let Some(since_dt) = since {
            let ts = since_dt.to_rfc3339();
            sql.push_str(&format!(" AND timestamp >= ?{idx}"));
            param_values.push(Box::new(ts));
            idx += 1;
        }

        sql.push_str(&format!(" ORDER BY timestamp DESC LIMIT ?{idx}"));
        param_values.push(Box::new(limit));

        let params_refs: Vec<&dyn rusqlite::types::ToSql> =
            param_values.iter().map(|b| b.as_ref()).collect();

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_refs.as_slice(), |row| {
            let alert_id: String = row.get(0)?;
            let rule_id: String = row.get(1)?;
            let rule_name: String = row.get(2)?;
            let ts_str: String = row.get(3)?;
            let severity_str: String = row.get(4)?;
            let category: String = row.get(5)?;
            let title: String = row.get(6)?;
            let message: String = row.get(7)?;
            let sensor_id: Option<String> = row.get(8)?;
            let value: Option<f64> = row.get(9)?;
            let threshold: Option<f64> = row.get(10)?;
            let ack_int: i64 = row.get(11)?;

            Ok((alert_id, rule_id, rule_name, ts_str, severity_str, category, title, message, sensor_id, value, threshold, ack_int))
        })?;

        let mut alerts = Vec::new();
        for row in rows {
            let (alert_id, rule_id, rule_name, ts_str, severity_str, category, title, message, sensor_id, value, threshold, ack_int) = row?;

            let timestamp = DateTime::parse_from_rfc3339(&ts_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            let severity = match severity_str.as_str() {
                "Info" => AlertSeverity::Info,
                "Warning" => AlertSeverity::Warning,
                "Critical" => AlertSeverity::Critical,
                "Emergency" => AlertSeverity::Emergency,
                _ => AlertSeverity::Info,
            };

            alerts.push(Alert {
                id: alert_id,
                rule_id,
                rule_name,
                timestamp,
                severity,
                category,
                title,
                message,
                sensor_id,
                current_value: value,
                threshold,
                acknowledged: ack_int != 0,
            });
        }

        Ok(alerts)
    }

    // ── Sensor History ──

    /// Query sensor_log rows for a specific sensor since a given time.
    pub fn query_sensor_history(
        &self,
        sensor_id: &str,
        since: DateTime<Utc>,
    ) -> anyhow::Result<Vec<SensorReading>> {
        let conn = self.pool.get()?;
        let since_str = since.to_rfc3339();

        let mut stmt = conn.prepare(
            "SELECT timestamp, sensor_id, label, category, value, unit, status
             FROM sensor_log
             WHERE sensor_id = ?1 AND timestamp >= ?2
             ORDER BY timestamp ASC
             LIMIT 10000",
        )?;

        let rows = stmt.query_map(params![sensor_id, since_str], |row| {
            let ts_str: String = row.get(0)?;
            let sid: String = row.get(1)?;
            let label: String = row.get(2)?;
            let cat_str: String = row.get(3)?;
            let value: f64 = row.get(4)?;
            let unit: String = row.get(5)?;
            let status_str: String = row.get(6)?;
            Ok((ts_str, sid, label, cat_str, value, unit, status_str))
        })?;

        let mut readings = Vec::new();
        for row in rows {
            let (ts_str, sid, label, cat_str, value, unit, status_str) = row?;

            let timestamp = DateTime::parse_from_rfc3339(&ts_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            let category = match cat_str.as_str() {
                "Temperature" => SensorCategory::Temperature,
                "Voltage" => SensorCategory::Voltage,
                "FanSpeed" => SensorCategory::FanSpeed,
                "Power" => SensorCategory::Power,
                "Clock" => SensorCategory::Clock,
                "Utilization" => SensorCategory::Utilization,
                "Current" => SensorCategory::Current,
                "Frequency" => SensorCategory::Frequency,
                _ => SensorCategory::Temperature,
            };

            let status = match status_str.as_str() {
                "Normal" => SensorStatus::Normal,
                "Warning" => SensorStatus::Warning,
                "Critical" => SensorStatus::Critical,
                _ => SensorStatus::Unknown,
            };

            readings.push(SensorReading {
                timestamp,
                sensor_id: sid,
                label,
                category,
                value,
                unit,
                min_value: None,
                max_value: None,
                critical_threshold: None,
                status,
            });
        }

        Ok(readings)
    }

    // ── CPU History ──

    /// Query cpu_metrics rows as JSON values since a given time.
    pub fn query_cpu_history(
        &self,
        since: DateTime<Utc>,
        limit: i64,
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        let conn = self.pool.get()?;
        let since_str = since.to_rfc3339();

        let mut stmt = conn.prepare(
            "SELECT timestamp, global_usage, temperature, voltage, power_watts, core_data
             FROM cpu_metrics
             WHERE timestamp >= ?1
             ORDER BY timestamp DESC
             LIMIT ?2",
        )?;

        let rows = stmt.query_map(params![since_str, limit], |row| {
            let ts: String = row.get(0)?;
            let global_usage: f64 = row.get(1)?;
            let temperature: Option<f64> = row.get(2)?;
            let voltage: Option<f64> = row.get(3)?;
            let power_watts: Option<f64> = row.get(4)?;
            let core_data: Option<String> = row.get(5)?;
            Ok((ts, global_usage, temperature, voltage, power_watts, core_data))
        })?;

        let mut results = Vec::new();
        for row in rows {
            let (ts, global_usage, temperature, voltage, power_watts, core_data) = row?;

            let core_json: serde_json::Value = core_data
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or(serde_json::Value::Null);

            results.push(serde_json::json!({
                "timestamp": ts,
                "global_usage": global_usage,
                "temperature": temperature,
                "voltage": voltage,
                "power_watts": power_watts,
                "core_data": core_json,
            }));
        }

        Ok(results)
    }

    // ── Recent Snapshots ──

    /// Return the `count` most recent full snapshot JSON strings.
    pub fn get_recent_snapshots(&self, count: i64) -> anyhow::Result<Vec<String>> {
        let conn = self.pool.get()?;

        let mut stmt = conn.prepare(
            "SELECT data FROM snapshots ORDER BY timestamp DESC LIMIT ?1",
        )?;

        let rows = stmt.query_map(params![count], |row| {
            let data: String = row.get(0)?;
            Ok(data)
        })?;

        let mut snapshots = Vec::new();
        for row in rows {
            snapshots.push(row?);
        }

        Ok(snapshots)
    }

    // ── Benchmarks ──

    /// Insert a benchmark result.
    pub fn insert_benchmark_result(&self, result: &BenchmarkResult) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let details = serde_json::to_string(&result.details)?;

        conn.execute(
            "INSERT INTO benchmark_results (timestamp, test_name, score, details, duration_secs)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                result.timestamp,
                result.test_name,
                result.score,
                details,
                result.duration_secs,
            ],
        )?;

        Ok(())
    }

    /// Query benchmark results, optionally filtered by test name, ordered
    /// newest-first up to `limit`.
    pub fn query_benchmark_results(
        &self,
        test_name: Option<&str>,
        limit: i64,
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        let conn = self.pool.get()?;

        let (sql, param_values): (String, Vec<Box<dyn rusqlite::types::ToSql>>) = if let Some(name) = test_name {
            (
                "SELECT id, timestamp, test_name, score, details, duration_secs
                 FROM benchmark_results
                 WHERE test_name = ?1
                 ORDER BY timestamp DESC
                 LIMIT ?2".to_string(),
                vec![
                    Box::new(name.to_string()) as Box<dyn rusqlite::types::ToSql>,
                    Box::new(limit),
                ],
            )
        } else {
            (
                "SELECT id, timestamp, test_name, score, details, duration_secs
                 FROM benchmark_results
                 ORDER BY timestamp DESC
                 LIMIT ?1".to_string(),
                vec![Box::new(limit) as Box<dyn rusqlite::types::ToSql>],
            )
        };

        let params_refs: Vec<&dyn rusqlite::types::ToSql> =
            param_values.iter().map(|b| b.as_ref()).collect();

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_refs.as_slice(), |row| {
            let id: i64 = row.get(0)?;
            let ts: String = row.get(1)?;
            let name: String = row.get(2)?;
            let score: f64 = row.get(3)?;
            let details_str: Option<String> = row.get(4)?;
            let duration_secs: f64 = row.get(5)?;
            Ok((id, ts, name, score, details_str, duration_secs))
        })?;

        let mut results = Vec::new();
        for row in rows {
            let (id, ts, name, score, details_str, duration_secs) = row?;

            let details: serde_json::Value = details_str
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or(serde_json::Value::Null);

            results.push(serde_json::json!({
                "id": id,
                "timestamp": ts,
                "test_name": name,
                "score": score,
                "details": details,
                "duration_secs": duration_secs,
            }));
        }

        Ok(results)
    }

    // ── Export History ──

    /// Insert an export history record.
    pub fn insert_export_record(
        &self,
        timestamp: &str,
        format: &str,
        path: &str,
        size_bytes: i64,
        record_count: i64,
    ) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        conn.execute(
            "INSERT INTO export_history (timestamp, format, path, size_bytes, record_count)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![timestamp, format, path, size_bytes, record_count],
        )?;
        Ok(())
    }

    /// Query all export history records, newest first, up to `limit`.
    pub fn query_export_history(&self, limit: i64) -> anyhow::Result<Vec<serde_json::Value>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT id, timestamp, format, path, size_bytes, record_count
             FROM export_history
             ORDER BY timestamp DESC
             LIMIT ?1",
        )?;

        let rows = stmt.query_map(params![limit], |row| {
            let id: i64 = row.get(0)?;
            let ts: String = row.get(1)?;
            let format: String = row.get(2)?;
            let path: String = row.get(3)?;
            let size: i64 = row.get(4)?;
            let count: i64 = row.get(5)?;
            Ok((id, ts, format, path, size, count))
        })?;

        let mut results = Vec::new();
        for row in rows {
            let (id, ts, format, path, size, count) = row?;
            results.push(serde_json::json!({
                "id": id.to_string(),
                "timestamp": ts,
                "format": format,
                "file_path": path,
                "file_size_bytes": size,
                "record_count": count,
                "title": format!("{} Report", format.to_uppercase()),
            }));
        }

        Ok(results)
    }

    // ── Database Stats ──

    /// Return aggregate statistics about the database.
    pub fn get_stats(&self) -> anyhow::Result<serde_json::Value> {
        let conn = self.pool.get()?;

        let snapshot_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM snapshots", [], |r| r.get(0),
        )?;

        let sensor_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sensor_log", [], |r| r.get(0),
        )?;

        let alert_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM alerts", [], |r| r.get(0),
        )?;

        let benchmark_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM benchmark_results", [], |r| r.get(0),
        )?;

        let oldest: Option<String> = conn.query_row(
            "SELECT MIN(timestamp) FROM snapshots", [], |r| r.get(0),
        ).ok().flatten();

        let newest: Option<String> = conn.query_row(
            "SELECT MAX(timestamp) FROM snapshots", [], |r| r.get(0),
        ).ok().flatten();

        // Get file size (page_count * page_size)
        let page_count: i64 = conn.query_row("PRAGMA page_count", [], |r| r.get(0))?;
        let page_size: i64 = conn.query_row("PRAGMA page_size", [], |r| r.get(0))?;
        let file_size = page_count * page_size;

        Ok(serde_json::json!({
            "file_size_bytes": file_size,
            "snapshot_count": snapshot_count,
            "sensor_reading_count": sensor_count,
            "alert_count": alert_count,
            "benchmark_count": benchmark_count,
            "oldest_record": oldest,
            "newest_record": newest,
        }))
    }

    /// Delete all records across all tables before the given timestamp
    pub fn purge_before(&self, cutoff: &chrono::DateTime<chrono::Utc>) -> anyhow::Result<u64> {
        let conn = self.pool.get()?;
        let cutoff_str = cutoff.to_rfc3339();
        let mut total = 0u64;

        let tables = [
            "snapshots", "sensor_log", "cpu_metrics", "gpu_metrics",
            "memory_metrics", "network_metrics", "alerts",
            "health_scores", "system_events", "webhook_log",
        ];

        for table in &tables {
            let deleted = conn.execute(
                &format!("DELETE FROM {table} WHERE timestamp < ?1"),
                params![cutoff_str],
            )?;
            total += deleted as u64;
        }

        Ok(total)
    }

    /// Downsample snapshots: keep one per minute for records older than cutoff
    pub fn compact_snapshots(&self, cutoff: &chrono::DateTime<chrono::Utc>) -> anyhow::Result<u64> {
        let conn = self.pool.get()?;
        let cutoff_str = cutoff.to_rfc3339();

        let deleted = conn.execute(
            r#"
            DELETE FROM snapshots
            WHERE timestamp < ?1
              AND id NOT IN (
                SELECT MIN(id) FROM snapshots
                WHERE timestamp < ?1
                GROUP BY strftime('%Y-%m-%d %H:%M', timestamp)
              )
            "#,
            params![cutoff_str],
        )?;

        Ok(deleted as u64)
    }

    /// Get the current database file size in bytes
    pub fn database_size_bytes(&self) -> anyhow::Result<u64> {
        let conn = self.pool.get()?;
        let page_count: u64 = conn.query_row("PRAGMA page_count", [], |r| r.get(0))?;
        let page_size: u64 = conn.query_row("PRAGMA page_size", [], |r| r.get(0))?;
        Ok(page_count * page_size)
    }

    /// Run SQLite VACUUM to reclaim disk space.
    pub fn vacuum(&self) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        conn.execute_batch("VACUUM;")?;
        Ok(())
    }

    // ── Data Retention ──

    /// Delete records older than `retention_days` from all metric tables.
    pub fn purge_old_records(&self, retention_days: u32) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let cutoff = Utc::now() - chrono::Duration::days(retention_days as i64);
        let cutoff_str = cutoff.to_rfc3339();

        let tables = [
            "snapshots",
            "sensor_log",
            "cpu_metrics",
            "gpu_metrics",
            "memory_metrics",
            "network_metrics",
            "alerts",
            "benchmark_results",
            "export_history",
        ];

        for table in &tables {
            let sql = format!("DELETE FROM {table} WHERE timestamp < ?1");
            match conn.execute(&sql, params![cutoff_str]) {
                Ok(deleted) => {
                    if deleted > 0 {
                        tracing::info!("Purged {deleted} rows from {table} (older than {retention_days} days)");
                    }
                }
                Err(e) => {
                    tracing::error!("Failed to purge {table}: {e}");
                }
            }
        }

        // Optimize query planner statistics and reclaim disk space
        if let Err(e) = conn.execute_batch("PRAGMA optimize;") {
            tracing::warn!("PRAGMA optimize failed: {e}");
        }
        if let Err(e) = conn.execute_batch("VACUUM;") {
            tracing::warn!("VACUUM failed: {e}");
        }

        Ok(())
    }

    // ── Fleet Peers (Phase 8) ──

    /// Insert or replace a fleet peer record.
    pub fn insert_fleet_peer(&self, peer: &FleetPeer) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let last_seen = peer.last_seen.map(|dt| dt.to_rfc3339());
        let added_at = peer.added_at.to_rfc3339();
        let auth_required: i64 = if peer.auth_required { 1 } else { 0 };
        let use_tls: i64 = if peer.use_tls { 1 } else { 0 };
        let enabled: i64 = if peer.enabled { 1 } else { 0 };
        let discovery_method = peer.discovery_method.to_string();
        let status = peer.status.to_string();
        let latency_ms = peer.latency_ms.map(|v| v as i64);

        conn.execute(
            "INSERT OR REPLACE INTO fleet_peers (peer_id, hostname, address, auth_required, auth_token, discovery_method, status, last_seen, latency_ms, version, os_info, use_tls, enabled, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                peer.peer_id,
                peer.hostname,
                peer.address,
                auth_required,
                peer.auth_token,
                discovery_method,
                status,
                last_seen,
                latency_ms,
                peer.version,
                peer.os_info,
                use_tls,
                enabled,
                added_at,
            ],
        )?;

        Ok(())
    }

    /// Update an existing fleet peer record.
    pub fn update_fleet_peer(&self, peer: &FleetPeer) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let last_seen = peer.last_seen.map(|dt| dt.to_rfc3339());
        let status = peer.status.to_string();
        let use_tls: i64 = if peer.use_tls { 1 } else { 0 };
        let enabled: i64 = if peer.enabled { 1 } else { 0 };
        let latency_ms = peer.latency_ms.map(|v| v as i64);

        conn.execute(
            "UPDATE fleet_peers SET hostname = ?1, address = ?2, status = ?3, last_seen = ?4, latency_ms = ?5, version = ?6, os_info = ?7, enabled = ?8, auth_token = ?9, use_tls = ?10, updated_at = datetime('now') WHERE peer_id = ?11",
            params![
                peer.hostname,
                peer.address,
                status,
                last_seen,
                latency_ms,
                peer.version,
                peer.os_info,
                enabled,
                peer.auth_token,
                use_tls,
                peer.peer_id,
            ],
        )?;

        Ok(())
    }

    /// Delete a fleet peer by its peer_id.
    pub fn delete_fleet_peer(&self, peer_id: &str) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        conn.execute("DELETE FROM fleet_peers WHERE peer_id = ?1", params![peer_id])?;
        Ok(())
    }

    /// Get all fleet peers, ordered by hostname.
    pub fn get_fleet_peers(&self) -> anyhow::Result<Vec<FleetPeer>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT peer_id, hostname, address, auth_required, auth_token, discovery_method, status, last_seen, latency_ms, version, os_info, use_tls, enabled, added_at
             FROM fleet_peers ORDER BY hostname",
        )?;

        let rows = stmt.query_map([], |row| {
            let peer_id: String = row.get(0)?;
            let hostname: String = row.get(1)?;
            let address: String = row.get(2)?;
            let auth_required_int: i64 = row.get(3)?;
            let auth_token: Option<String> = row.get(4)?;
            let discovery_str: String = row.get(5)?;
            let status_str: String = row.get(6)?;
            let last_seen_str: Option<String> = row.get(7)?;
            let latency_ms: Option<i64> = row.get(8)?;
            let version: Option<String> = row.get(9)?;
            let os_info: Option<String> = row.get(10)?;
            let use_tls_int: i64 = row.get(11)?;
            let enabled_int: i64 = row.get(12)?;
            let added_at_str: String = row.get(13)?;
            Ok((peer_id, hostname, address, auth_required_int, auth_token, discovery_str, status_str, last_seen_str, latency_ms, version, os_info, use_tls_int, enabled_int, added_at_str))
        })?;

        let mut peers = Vec::new();
        for row in rows {
            let (peer_id, hostname, address, auth_required_int, auth_token, discovery_str, status_str, last_seen_str, latency_ms, version, os_info, use_tls_int, enabled_int, added_at_str) = row?;

            let discovery_method = DiscoveryMethod::parse_str(&discovery_str);

            let status = PeerStatus::parse_str(&status_str);

            let last_seen = last_seen_str.and_then(|s| {
                DateTime::parse_from_rfc3339(&s)
                    .map(|dt| dt.with_timezone(&Utc))
                    .ok()
            });

            let added_at = DateTime::parse_from_rfc3339(&added_at_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            peers.push(FleetPeer {
                peer_id,
                hostname,
                address,
                auth_required: auth_required_int != 0,
                auth_token,
                discovery_method,
                status,
                last_seen,
                latency_ms: latency_ms.map(|v| v as u32),
                version,
                os_info,
                use_tls: use_tls_int != 0,
                enabled: enabled_int != 0,
                added_at,
            });
        }

        Ok(peers)
    }

    /// Get a single fleet peer by its peer_id.
    pub fn get_fleet_peer(&self, peer_id: &str) -> anyhow::Result<Option<FleetPeer>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT peer_id, hostname, address, auth_required, auth_token, discovery_method, status, last_seen, latency_ms, version, os_info, use_tls, enabled, added_at
             FROM fleet_peers WHERE peer_id = ?1",
        )?;

        let mut rows = stmt.query_map(params![peer_id], |row| {
            let peer_id: String = row.get(0)?;
            let hostname: String = row.get(1)?;
            let address: String = row.get(2)?;
            let auth_required_int: i64 = row.get(3)?;
            let auth_token: Option<String> = row.get(4)?;
            let discovery_str: String = row.get(5)?;
            let status_str: String = row.get(6)?;
            let last_seen_str: Option<String> = row.get(7)?;
            let latency_ms: Option<i64> = row.get(8)?;
            let version: Option<String> = row.get(9)?;
            let os_info: Option<String> = row.get(10)?;
            let use_tls_int: i64 = row.get(11)?;
            let enabled_int: i64 = row.get(12)?;
            let added_at_str: String = row.get(13)?;
            Ok((peer_id, hostname, address, auth_required_int, auth_token, discovery_str, status_str, last_seen_str, latency_ms, version, os_info, use_tls_int, enabled_int, added_at_str))
        })?;

        if let Some(row) = rows.next() {
            let (peer_id, hostname, address, auth_required_int, auth_token, discovery_str, status_str, last_seen_str, latency_ms, version, os_info, use_tls_int, enabled_int, added_at_str) = row?;

            let discovery_method = DiscoveryMethod::parse_str(&discovery_str);

            let status = PeerStatus::parse_str(&status_str);

            let last_seen = last_seen_str.and_then(|s| {
                DateTime::parse_from_rfc3339(&s)
                    .map(|dt| dt.with_timezone(&Utc))
                    .ok()
            });

            let added_at = DateTime::parse_from_rfc3339(&added_at_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            Ok(Some(FleetPeer {
                peer_id,
                hostname,
                address,
                auth_required: auth_required_int != 0,
                auth_token,
                discovery_method,
                status,
                last_seen,
                latency_ms: latency_ms.map(|v| v as u32),
                version,
                os_info,
                use_tls: use_tls_int != 0,
                enabled: enabled_int != 0,
                added_at,
            }))
        } else {
            Ok(None)
        }
    }

    // ── Webhook Configs (Phase 8) ──

    /// Insert or replace a webhook configuration.
    pub fn insert_webhook_config(&self, config: &WebhookConfig) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let webhook_type = config.webhook_type.to_string();
        let enabled: i64 = if config.enabled { 1 } else { 0 };
        let headers_json = serde_json::to_string(&config.headers)?;
        let min_severity = config.min_severity.to_string();
        let last_fired = config.last_fired.map(|dt| dt.to_rfc3339());
        let include_snapshot: i64 = if config.include_snapshot { 1 } else { 0 };

        conn.execute(
            "INSERT OR REPLACE INTO webhook_configs (webhook_id, name, url, webhook_type, enabled, secret, headers_json, min_severity, cooldown_seconds, last_fired, include_snapshot, max_retries, retry_delay_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                config.id,
                config.name,
                config.url,
                webhook_type,
                enabled,
                config.secret,
                headers_json,
                min_severity,
                config.cooldown_seconds as i64,
                last_fired,
                include_snapshot,
                config.max_retries as i64,
                config.retry_delay_ms as i64,
            ],
        )?;

        Ok(())
    }

    /// Update an existing webhook configuration.
    pub fn update_webhook_config(&self, config: &WebhookConfig) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let webhook_type = config.webhook_type.to_string();
        let enabled: i64 = if config.enabled { 1 } else { 0 };
        let headers_json = serde_json::to_string(&config.headers)?;
        let min_severity = config.min_severity.to_string();
        let last_fired = config.last_fired.map(|dt| dt.to_rfc3339());
        let include_snapshot: i64 = if config.include_snapshot { 1 } else { 0 };

        conn.execute(
            "UPDATE webhook_configs SET name = ?1, url = ?2, webhook_type = ?3, enabled = ?4, secret = ?5, headers_json = ?6, min_severity = ?7, cooldown_seconds = ?8, last_fired = ?9, include_snapshot = ?10, max_retries = ?11, retry_delay_ms = ?12, updated_at = datetime('now') WHERE webhook_id = ?13",
            params![
                config.name,
                config.url,
                webhook_type,
                enabled,
                config.secret,
                headers_json,
                min_severity,
                config.cooldown_seconds as i64,
                last_fired,
                include_snapshot,
                config.max_retries as i64,
                config.retry_delay_ms as i64,
                config.id,
            ],
        )?;

        Ok(())
    }

    /// Delete a webhook configuration by its webhook_id.
    pub fn delete_webhook_config(&self, webhook_id: &str) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        conn.execute("DELETE FROM webhook_configs WHERE webhook_id = ?1", params![webhook_id])?;
        Ok(())
    }

    /// Get all webhook configurations, ordered by name.
    pub fn get_webhook_configs(&self) -> anyhow::Result<Vec<WebhookConfig>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT webhook_id, name, url, webhook_type, enabled, secret, headers_json, min_severity, cooldown_seconds, last_fired, include_snapshot, max_retries, retry_delay_ms
             FROM webhook_configs ORDER BY name",
        )?;

        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let name: String = row.get(1)?;
            let url: String = row.get(2)?;
            let webhook_type_str: String = row.get(3)?;
            let enabled_int: i64 = row.get(4)?;
            let secret: Option<String> = row.get(5)?;
            let headers_json: Option<String> = row.get(6)?;
            let min_severity_str: String = row.get(7)?;
            let cooldown_seconds: i64 = row.get(8)?;
            let last_fired_str: Option<String> = row.get(9)?;
            let include_snapshot_int: i64 = row.get(10)?;
            let max_retries: i64 = row.get(11)?;
            let retry_delay_ms: i64 = row.get(12)?;
            Ok((id, name, url, webhook_type_str, enabled_int, secret, headers_json, min_severity_str, cooldown_seconds, last_fired_str, include_snapshot_int, max_retries, retry_delay_ms))
        })?;

        let mut configs = Vec::new();
        for row in rows {
            let (id, name, url, webhook_type_str, enabled_int, secret, headers_json, min_severity_str, cooldown_seconds, last_fired_str, include_snapshot_int, max_retries, retry_delay_ms) = row?;

            let webhook_type = match webhook_type_str.as_str() {
                "Slack" => WebhookType::Slack,
                "Discord" => WebhookType::Discord,
                "PagerDuty" => WebhookType::PagerDuty,
                "MsTeams" => WebhookType::MsTeams,
                _ => WebhookType::GenericHttp,
            };

            let min_severity = match min_severity_str.as_str() {
                "Info" => AlertSeverity::Info,
                "Critical" => AlertSeverity::Critical,
                "Emergency" => AlertSeverity::Emergency,
                _ => AlertSeverity::Warning,
            };

            let headers: Vec<(String, String)> = headers_json
                .and_then(|j| serde_json::from_str(&j).ok())
                .unwrap_or_default();

            let last_fired = last_fired_str
                .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
                .map(|dt| dt.with_timezone(&Utc));

            configs.push(WebhookConfig {
                id,
                name,
                webhook_type,
                url,
                min_severity,
                enabled: enabled_int != 0,
                secret,
                headers,
                cooldown_seconds: cooldown_seconds as u64,
                last_fired,
                include_snapshot: include_snapshot_int != 0,
                max_retries: max_retries as u32,
                retry_delay_ms: retry_delay_ms as u64,
            });
        }

        Ok(configs)
    }

    // ── Webhook Log (Phase 8) ──

    /// Insert a webhook log entry.
    pub fn insert_webhook_log(&self, entry: &WebhookLogEntry) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let timestamp = entry.timestamp.to_rfc3339();
        let success: i64 = if entry.success { 1 } else { 0 };
        let status_code = entry.status_code.map(|v| v as i64);
        let payload_size = entry.payload_size.map(|v| v as i64);

        conn.execute(
            "INSERT INTO webhook_log (webhook_id, alert_id, timestamp, status_code, success, error_message, attempts, payload_size)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                entry.webhook_id,
                entry.alert_id,
                timestamp,
                status_code,
                success,
                entry.error_message,
                entry.attempts as i64,
                payload_size,
            ],
        )?;

        Ok(())
    }

    // ── Phase 10: Named Snapshots ──

    pub fn insert_named_snapshot(&self, snapshot: &NamedSnapshot) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let tags_json = serde_json::to_string(&snapshot.tags)?;
        let telemetry_json = serde_json::to_string(&snapshot.telemetry)?;
        let software_json = serde_json::to_string(&snapshot.installed_software)?;
        let drivers_json = serde_json::to_string(&snapshot.loaded_drivers)?;
        let startup_json = serde_json::to_string(&snapshot.startup_entries)?;
        let services_json = serde_json::to_string(&snapshot.system_services)?;
        let devices_json = serde_json::to_string(&serde_json::json!({
            "usb": &snapshot.usb_devices,
            "monitors": &snapshot.display_monitors,
            "audio": &snapshot.audio_endpoints,
        }))?;
        let events_json = serde_json::to_string(&snapshot.recent_system_events)?;
        let benchmarks_json = snapshot.benchmark_scores.as_ref()
            .map(|b| serde_json::to_string(b).unwrap_or_default());
        let size: i64 = (telemetry_json.len() + software_json.len() + drivers_json.len()
            + startup_json.len() + services_json.len() + devices_json.len()
            + events_json.len()) as i64;

        conn.execute(
            "INSERT INTO named_snapshots (id, name, description, tags, created_at, created_by,
             telemetry_json, software_json, drivers_json, startup_json, services_json,
             devices_json, events_json, benchmarks_json, health_score, size_bytes)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
            params![
                snapshot.id, snapshot.name, snapshot.description, tags_json,
                snapshot.created_at.to_rfc3339(), snapshot.created_by,
                telemetry_json, software_json, drivers_json, startup_json,
                services_json, devices_json, events_json, benchmarks_json,
                snapshot.health_score.overall, size,
            ],
        )?;
        Ok(())
    }

    pub fn list_named_snapshots(&self, tag_filter: Option<&str>, since: Option<&str>, until: Option<&str>, limit: i64) -> anyhow::Result<Vec<NamedSnapshotSummary>> {
        let conn = self.pool.get()?;
        let mut sql = String::from(
            "SELECT id, name, description, tags, created_at, created_by, health_score,
             software_json, drivers_json, services_json FROM named_snapshots WHERE 1=1"
        );
        let mut bind_values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();

        if let Some(tag) = tag_filter {
            sql.push_str(" AND tags LIKE ?");
            bind_values.push(Box::new(format!("%\"{tag}\"%")));
        }
        if let Some(s) = since {
            sql.push_str(" AND created_at >= ?");
            bind_values.push(Box::new(s.to_string()));
        }
        if let Some(u) = until {
            sql.push_str(" AND created_at <= ?");
            bind_values.push(Box::new(u.to_string()));
        }
        sql.push_str(" ORDER BY created_at DESC LIMIT ?");
        bind_values.push(Box::new(limit));

        let mut stmt = conn.prepare(&sql)?;
        let refs: Vec<&dyn rusqlite::types::ToSql> = bind_values.iter().map(|b| b.as_ref()).collect();
        let rows = stmt.query_map(refs.as_slice(), |row| {
            let tags_str: String = row.get::<_, Option<String>>(3)?.unwrap_or_else(|| "[]".into());
            let sw_json: Option<String> = row.get(7)?;
            let dr_json: Option<String> = row.get(8)?;
            let sv_json: Option<String> = row.get(9)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                tags_str,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, f64>(6)?,
                sw_json, dr_json, sv_json,
            ))
        })?;

        let mut result = Vec::new();
        for row in rows {
            let (id, name, desc, tags_str, created_at, created_by, hs, sw, dr, sv) = row?;
            let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
            let ts = DateTime::parse_from_rfc3339(&created_at)
                .map(|dt| dt.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now());
            let sw_count = sw.and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok()).map(|v| v.len()).unwrap_or(0);
            let dr_count = dr.and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok()).map(|v| v.len()).unwrap_or(0);
            let sv_count = sv.and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok()).map(|v| v.len()).unwrap_or(0);
            result.push(NamedSnapshotSummary {
                id, name, description: desc, tags, created_at: ts, created_by,
                health_score: hs as f32, software_count: sw_count, driver_count: dr_count, service_count: sv_count,
            });
        }
        Ok(result)
    }

    pub fn get_named_snapshot(&self, id: &str) -> anyhow::Result<Option<NamedSnapshot>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, description, tags, created_at, created_by,
             telemetry_json, software_json, drivers_json, startup_json,
             services_json, devices_json, events_json, benchmarks_json, health_score
             FROM named_snapshots WHERE id = ?1"
        )?;

        let result = stmt.query_row(params![id], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?, row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?, row.get::<_, String>(5)?,
                row.get::<_, String>(6)?, row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<String>>(8)?, row.get::<_, Option<String>>(9)?,
                row.get::<_, Option<String>>(10)?, row.get::<_, Option<String>>(11)?,
                row.get::<_, Option<String>>(12)?, row.get::<_, Option<String>>(13)?,
                row.get::<_, f64>(14)?,
            ))
        });

        match result {
            Ok((id, name, desc, tags_str, created_at, created_by, tel, sw, dr, st, sv, dev, evt, bench, _hs)) => {
                let tags: Vec<String> = tags_str.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
                let ts = DateTime::parse_from_rfc3339(&created_at)
                    .map(|dt| dt.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now());
                let telemetry: SystemSnapshot = serde_json::from_str(&tel)?;
                let software: Vec<InstalledProgram> = sw.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
                let drivers: Vec<DriverInfo> = dr.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
                let startup: Vec<StartupEntry> = st.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
                let services: Vec<ServiceInfo> = sv.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();

                // Parse devices JSON
                let (usb, monitors, audio) = dev.and_then(|s| {
                    let v: serde_json::Value = serde_json::from_str(&s).ok()?;
                    let usb: Vec<UsbDevice> = serde_json::from_value(v.get("usb")?.clone()).ok()?;
                    let mon: Vec<MonitorInfo> = serde_json::from_value(v.get("monitors")?.clone()).ok()?;
                    let aud: Vec<AudioEndpoint> = serde_json::from_value(v.get("audio")?.clone()).ok()?;
                    Some((usb, mon, aud))
                }).unwrap_or_default();

                let events: Vec<SystemEvent> = evt.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
                let benchmark_scores: Option<BenchmarkScoreSet> = bench.and_then(|s| serde_json::from_str(&s).ok());

                // Build a minimal health score from the stored overall
                let health_score = crate::health_score::HealthScoreEngine::new(SubsystemWeightConfig::default())
                    .compute(&telemetry);

                Ok(Some(NamedSnapshot {
                    id, name, description: desc, tags, created_at: ts, created_by,
                    telemetry, installed_software: software, loaded_drivers: drivers,
                    startup_entries: startup, system_services: services,
                    usb_devices: usb, display_monitors: monitors, audio_endpoints: audio,
                    environment_variables: vec![], recent_system_events: events,
                    benchmark_scores, health_score,
                }))
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn update_named_snapshot(&self, id: &str, name: &str, description: Option<&str>, tags: &[String]) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let tags_json = serde_json::to_string(tags)?;
        conn.execute(
            "UPDATE named_snapshots SET name = ?1, description = ?2, tags = ?3 WHERE id = ?4",
            params![name, description, tags_json, id],
        )?;
        Ok(())
    }

    pub fn delete_named_snapshot(&self, id: &str) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        conn.execute("DELETE FROM named_snapshots WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ── Phase 10: Sensor Corrections ──

    pub fn get_sensor_corrections(&self) -> anyhow::Result<Vec<SensorCorrection>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT sensor_id, offset_val, scale_factor, label_override, notes, created_at FROM sensor_corrections"
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, f64>(1)?, row.get::<_, f64>(2)?,
                row.get::<_, Option<String>>(3)?, row.get::<_, Option<String>>(4)?,
                row.get::<_, String>(5)?,
            ))
        })?;
        let mut result = Vec::new();
        for row in rows {
            let (sensor_id, offset, scale, label, notes, created_at) = row?;
            let ts = DateTime::parse_from_rfc3339(&created_at)
                .map(|dt| dt.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now());
            result.push(SensorCorrection {
                sensor_id, offset,
                scale_factor: if (scale - 1.0).abs() < 0.0001 { None } else { Some(scale) },
                label_override: label, notes, created_at: ts,
            });
        }
        Ok(result)
    }

    pub fn upsert_sensor_correction(&self, correction: &SensorCorrection) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let scale = correction.scale_factor.unwrap_or(1.0);
        conn.execute(
            "INSERT OR REPLACE INTO sensor_corrections (sensor_id, offset_val, scale_factor, label_override, notes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                correction.sensor_id, correction.offset, scale,
                correction.label_override, correction.notes,
                correction.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn delete_sensor_correction(&self, sensor_id: &str) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        conn.execute("DELETE FROM sensor_corrections WHERE sensor_id = ?1", params![sensor_id])?;
        Ok(())
    }

    // ── Phase 10: Health Scores ──

    pub fn insert_health_score(&self, score: &EndpointHealthScore) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let subsystems_json = serde_json::to_string(&score.subsystems)?;
        let factors_json = serde_json::to_string(&score.factors)?;
        conn.execute(
            "INSERT INTO health_scores (timestamp, overall, grade, subsystems_json, factors_json)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                score.timestamp.to_rfc3339(), score.overall,
                score.grade.to_string(), subsystems_json, factors_json,
            ],
        )?;
        Ok(())
    }

    pub fn query_health_scores(&self, since: Option<&str>, limit: i64) -> anyhow::Result<Vec<EndpointHealthScore>> {
        let conn = self.pool.get()?;
        let mut result = Vec::new();
        let mut collect_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<(String, f64, String, String, String)> {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        };

        let raw_rows: Vec<(String, f64, String, String, String)> = if let Some(s) = since {
            let mut stmt = conn.prepare(
                "SELECT timestamp, overall, grade, subsystems_json, factors_json
                 FROM health_scores WHERE timestamp >= ?1 ORDER BY timestamp DESC LIMIT ?2"
            )?;
            let mapped = stmt.query_map(params![s, limit], &mut collect_row)?;
            mapped.collect::<Result<Vec<_>, _>>()?
        } else {
            let mut stmt = conn.prepare(
                "SELECT timestamp, overall, grade, subsystems_json, factors_json
                 FROM health_scores ORDER BY timestamp DESC LIMIT ?1"
            )?;
            let mapped = stmt.query_map(params![limit], &mut collect_row)?;
            mapped.collect::<Result<Vec<_>, _>>()?
        };

        for (ts_str, overall, grade_str, sub_json, fac_json) in raw_rows {
            let ts = DateTime::parse_from_rfc3339(&ts_str)
                .map(|dt| dt.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now());
            let subsystems: SubsystemHealthMap = serde_json::from_str(&sub_json)?;
            let factors: Vec<HealthFactor> = serde_json::from_str(&fac_json)?;
            result.push(EndpointHealthScore {
                overall: overall as f32, grade: HealthGrade::parse_str(&grade_str),
                subsystems, factors, timestamp: ts,
            });
        }
        Ok(result)
    }

    // ── Phase 10: Export Schedules ──

    pub fn get_export_schedules(&self) -> anyhow::Result<Vec<ExportSchedule>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, enabled, schedule_type, format, scope_json, output_directory,
             filename_template, post_actions_json, last_run, next_run, run_count, last_error, created_at
             FROM export_schedules"
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?, row.get::<_, String>(3)?,
                row.get::<_, String>(4)?, row.get::<_, String>(5)?,
                row.get::<_, String>(6)?, row.get::<_, String>(7)?,
                row.get::<_, Option<String>>(8)?, row.get::<_, Option<String>>(9)?,
                row.get::<_, Option<String>>(10)?, row.get::<_, i64>(11)?,
                row.get::<_, Option<String>>(12)?, row.get::<_, String>(13)?,
            ))
        })?;
        let mut result = Vec::new();
        for row in rows {
            let (id, name, enabled, stype, fmt, scope_str, outdir, filetpl, pa, lr, nr, rc, le, ca) = row?;
            let schedule_type: ScheduleType = serde_json::from_str(&stype).unwrap_or(ScheduleType::Interval { hours: 24 });
            let format: ExportFormat = serde_json::from_str(&fmt).unwrap_or(ExportFormat::Html);
            let scope: ExportScope = serde_json::from_str(&scope_str).unwrap_or_default();
            let post_actions: Vec<PostExportAction> = pa.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
            let last_run = lr.and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|dt| dt.with_timezone(&Utc)));
            let next_run = nr.and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|dt| dt.with_timezone(&Utc)));
            let created_at = DateTime::parse_from_rfc3339(&ca).map(|dt| dt.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now());
            result.push(ExportSchedule {
                id, name, enabled: enabled != 0, schedule_type, format, scope,
                output_directory: outdir, filename_template: filetpl,
                post_actions, last_run, next_run, run_count: rc as u32,
                last_error: le, created_at,
            });
        }
        Ok(result)
    }

    pub fn insert_export_schedule(&self, schedule: &ExportSchedule) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let stype = serde_json::to_string(&schedule.schedule_type)?;
        let fmt = serde_json::to_string(&schedule.format)?;
        let scope = serde_json::to_string(&schedule.scope)?;
        let pa = serde_json::to_string(&schedule.post_actions)?;
        conn.execute(
            "INSERT INTO export_schedules (id, name, enabled, schedule_type, format, scope_json,
             output_directory, filename_template, post_actions_json, last_run, next_run, run_count,
             last_error, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![
                schedule.id, schedule.name, schedule.enabled as i64,
                stype, fmt, scope, schedule.output_directory, schedule.filename_template,
                pa, schedule.last_run.map(|d| d.to_rfc3339()),
                schedule.next_run.map(|d| d.to_rfc3339()),
                schedule.run_count as i64, schedule.last_error,
                schedule.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn update_export_schedule(&self, schedule: &ExportSchedule) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let stype = serde_json::to_string(&schedule.schedule_type)?;
        let fmt = serde_json::to_string(&schedule.format)?;
        let scope = serde_json::to_string(&schedule.scope)?;
        let pa = serde_json::to_string(&schedule.post_actions)?;
        conn.execute(
            "UPDATE export_schedules SET name=?1, enabled=?2, schedule_type=?3, format=?4,
             scope_json=?5, output_directory=?6, filename_template=?7, post_actions_json=?8,
             last_run=?9, next_run=?10, run_count=?11, last_error=?12 WHERE id=?13",
            params![
                schedule.name, schedule.enabled as i64, stype, fmt, scope,
                schedule.output_directory, schedule.filename_template, pa,
                schedule.last_run.map(|d| d.to_rfc3339()),
                schedule.next_run.map(|d| d.to_rfc3339()),
                schedule.run_count as i64, schedule.last_error, schedule.id,
            ],
        )?;
        Ok(())
    }

    pub fn delete_export_schedule(&self, id: &str) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        conn.execute("DELETE FROM export_schedules WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ── Phase 10: System Events ──

    pub fn insert_system_events(&self, events: &[SystemEvent]) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "INSERT INTO system_events (timestamp, source, event_id, level, category, message, provider)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"
        )?;
        for event in events {
            stmt.execute(params![
                event.timestamp.to_rfc3339(), event.source, event.event_id.map(|v| v as i64),
                event.level.to_string(), event.category, event.message, event.provider,
            ])?;
        }
        Ok(())
    }

    pub fn query_system_events(&self, since: Option<&str>, level: Option<&str>, source: Option<&str>, limit: i64) -> anyhow::Result<Vec<SystemEvent>> {
        let conn = self.pool.get()?;
        let mut sql = String::from("SELECT timestamp, source, event_id, level, category, message, provider FROM system_events WHERE 1=1");
        let mut bind_values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();
        if let Some(s) = since {
            sql.push_str(" AND timestamp >= ?");
            bind_values.push(Box::new(s.to_string()));
        }
        if let Some(l) = level {
            sql.push_str(" AND level = ?");
            bind_values.push(Box::new(l.to_string()));
        }
        if let Some(src) = source {
            sql.push_str(" AND source = ?");
            bind_values.push(Box::new(src.to_string()));
        }
        sql.push_str(" ORDER BY timestamp DESC LIMIT ?");
        bind_values.push(Box::new(limit));

        let mut stmt = conn.prepare(&sql)?;
        let refs: Vec<&dyn rusqlite::types::ToSql> = bind_values.iter().map(|b| b.as_ref()).collect();
        let rows = stmt.query_map(refs.as_slice(), |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?, row.get::<_, String>(3)?,
                row.get::<_, String>(4)?, row.get::<_, String>(5)?,
                row.get::<_, Option<String>>(6)?,
            ))
        })?;
        let mut result = Vec::new();
        for row in rows {
            let (ts_str, source, eid, lvl, cat, msg, prov) = row?;
            let ts = DateTime::parse_from_rfc3339(&ts_str)
                .map(|dt| dt.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now());
            result.push(SystemEvent {
                timestamp: ts, source, event_id: eid.map(|v| v as u32),
                level: EventLevel::parse_str(&lvl), category: cat, message: msg, provider: prov,
            });
        }
        Ok(result)
    }

    // ── Phase 10: Benchmark Baselines ──

    pub fn get_benchmark_baselines(&self) -> anyhow::Result<Vec<BenchmarkBaseline>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, created_at, is_active, scores_json, context_json FROM benchmark_baselines"
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?,
                row.get::<_, String>(2)?, row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?, row.get::<_, String>(5)?,
            ))
        })?;
        let mut result = Vec::new();
        for row in rows {
            let (id, name, ca, active, scores_str, ctx_str) = row?;
            let ts = DateTime::parse_from_rfc3339(&ca)
                .map(|dt| dt.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now());
            let scores: BenchmarkScoreSet = serde_json::from_str(&scores_str)?;
            let context: BaselineContext = serde_json::from_str(&ctx_str)?;
            result.push(BenchmarkBaseline { id, name, created_at: ts, is_active: active != 0, scores, system_context: context });
        }
        Ok(result)
    }

    pub fn insert_benchmark_baseline(&self, baseline: &BenchmarkBaseline) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        let scores = serde_json::to_string(&baseline.scores)?;
        let ctx = serde_json::to_string(&baseline.system_context)?;
        conn.execute(
            "INSERT INTO benchmark_baselines (id, name, created_at, is_active, scores_json, context_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![baseline.id, baseline.name, baseline.created_at.to_rfc3339(), baseline.is_active as i64, scores, ctx],
        )?;
        Ok(())
    }

    pub fn activate_benchmark_baseline(&self, id: &str) -> anyhow::Result<()> {
        let mut conn = self.pool.get()?;
        let tx = conn.transaction()?;
        tx.execute("UPDATE benchmark_baselines SET is_active = 0", [])?;
        tx.execute("UPDATE benchmark_baselines SET is_active = 1 WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_benchmark_baseline(&self, id: &str) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        conn.execute("DELETE FROM benchmark_baselines WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn get_active_baseline(&self) -> anyhow::Result<Option<BenchmarkBaseline>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, created_at, is_active, scores_json, context_json
             FROM benchmark_baselines WHERE is_active = 1 LIMIT 1"
        )?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            let scores_json: String = row.get(4)?;
            let context_json: String = row.get(5)?;
            Ok(Some(BenchmarkBaseline {
                id: row.get(0)?,
                name: row.get(1)?,
                created_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(2)?)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                is_active: row.get::<_, i32>(3)? != 0,
                scores: serde_json::from_str(&scores_json).unwrap_or(BenchmarkScoreSet {
                    cpu_integer: None, cpu_float: None,
                    memory_bandwidth_write: None, memory_bandwidth_read: None,
                    memory_bandwidth_copy: None, stability_passed: None,
                    stability_peak_temp: None, stability_throttle_events: None,
                }),
                system_context: serde_json::from_str(&context_json).unwrap_or(BaselineContext {
                    cpu_model: String::new(), cpu_cores: 0, cpu_frequency_mhz: 0,
                    gpu_model: None, memory_total_gb: 0.0, os_version: String::new(),
                }),
            }))
        } else {
            Ok(None)
        }
    }

    // ── Phase 10: Backup History ──

    pub fn insert_backup_record(&self, manifest: &BackupManifest) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        conn.execute(
            "INSERT INTO backup_history (id, created_at, archive_path, db_size_bytes, snapshot_count, named_snapshot_count, checksum)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                manifest.id, manifest.created_at.to_rfc3339(), manifest.archive_path,
                manifest.db_size_bytes as i64, manifest.snapshot_count as i64,
                manifest.named_snapshot_count as i64, manifest.checksum_sha256,
            ],
        )?;
        Ok(())
    }

    pub fn get_backup_history(&self) -> anyhow::Result<Vec<BackupManifest>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT id, created_at, archive_path, db_size_bytes, snapshot_count, named_snapshot_count, checksum
             FROM backup_history ORDER BY created_at DESC"
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?,
                row.get::<_, String>(2)?, row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?, row.get::<_, i64>(5)?,
                row.get::<_, String>(6)?,
            ))
        })?;
        let mut result = Vec::new();
        for row in rows {
            let (id, ca, path, sz, sc, nsc, ck) = row?;
            let ts = DateTime::parse_from_rfc3339(&ca)
                .map(|dt| dt.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now());
            result.push(BackupManifest {
                id, created_at: ts, ghostops_version: env!("CARGO_PKG_VERSION").into(),
                hostname: String::new(), db_size_bytes: sz as u64, snapshot_count: sc as u64,
                named_snapshot_count: nsc as u32, sensor_reading_count: 0, alert_count: 0,
                benchmark_count: 0, config_included: false, corrections_included: false,
                archive_path: path, checksum_sha256: ck,
            });
        }
        Ok(result)
    }

    pub fn delete_backup_record(&self, id: &str) -> anyhow::Result<()> {
        let conn = self.pool.get()?;
        conn.execute("DELETE FROM backup_history WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ── Phase 10: Database Stats ──

    pub fn get_database_stats(&self) -> anyhow::Result<DatabaseStats> {
        let conn = self.pool.get()?;
        let snapshot_count: u64 = conn.query_row("SELECT COUNT(*) FROM snapshots", [], |r| r.get(0))?;
        let named_snapshot_count: u64 = conn.query_row("SELECT COUNT(*) FROM named_snapshots", [], |r| r.get(0))?;
        let alert_count: u64 = conn.query_row("SELECT COUNT(*) FROM alerts", [], |r| r.get(0))?;
        let sensor_count: u64 = conn.query_row("SELECT COUNT(*) FROM sensor_log", [], |r| r.get(0))?;
        let benchmark_count: u64 = conn.query_row("SELECT COUNT(*) FROM benchmark_results", [], |r| r.get(0))?;
        let event_count: u64 = conn.query_row("SELECT COUNT(*) FROM system_events", [], |r| r.get(0))?;
        let page_count: u64 = conn.query_row("PRAGMA page_count", [], |r| r.get(0)).unwrap_or(0);
        let page_size: u64 = conn.query_row("PRAGMA page_size", [], |r| r.get(0)).unwrap_or(0);
        let db_size = page_count.saturating_mul(page_size);
        Ok(DatabaseStats {
            db_size_bytes: db_size, snapshot_count, named_snapshot_count, alert_count,
            sensor_reading_count: sensor_count, benchmark_count, event_count, last_vacuum: None,
        })
    }

    // ── Phase 10: Software/Driver Inventory Storage ──

    pub fn insert_software_inventory(&self, scan_ts: &str, programs: &[InstalledProgram]) -> anyhow::Result<()> {
        let mut conn = self.pool.get()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM software_inventory", [])?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO software_inventory (scan_timestamp, name, version, publisher, install_date, size_bytes, architecture, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
            )?;
            for p in programs {
                stmt.execute(params![
                    scan_ts, p.name, p.version, p.publisher, p.install_date,
                    p.size_bytes.map(|v| v as i64), p.architecture, p.source,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_software_inventory(&self) -> anyhow::Result<Vec<InstalledProgram>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT name, version, publisher, install_date, size_bytes, architecture, source FROM software_inventory ORDER BY name"
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(InstalledProgram {
                name: row.get(0)?,
                version: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                publisher: row.get(2)?,
                install_date: row.get(3)?,
                install_location: None,
                uninstall_string: None,
                size_bytes: row.get::<_, Option<i64>>(4)?.map(|v| v as u64),
                architecture: row.get(5)?,
                source: row.get::<_, Option<String>>(6)?.unwrap_or_else(|| "unknown".into()),
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.into())
    }

    pub fn insert_driver_inventory(&self, scan_ts: &str, drivers: &[DriverInfo]) -> anyhow::Result<()> {
        let mut conn = self.pool.get()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM driver_inventory", [])?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO driver_inventory (scan_timestamp, name, provider, version, device_class, device_name, is_signed, signer)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
            )?;
            for d in drivers {
                stmt.execute(params![
                    scan_ts, d.name, d.provider, d.version, d.device_class,
                    d.device_name, d.is_signed as i64, d.signer,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_driver_inventory(&self) -> anyhow::Result<Vec<DriverInfo>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT name, provider, version, device_class, device_name, is_signed, signer FROM driver_inventory ORDER BY name"
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(DriverInfo {
                name: row.get(0)?,
                provider: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                version: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                date: None,
                device_class: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                device_name: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                inf_path: None,
                is_signed: row.get::<_, i64>(5).unwrap_or(0) != 0,
                signer: row.get(6)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.into())
    }

    /// Get recent webhook log entries, ordered newest first, up to `limit`.
    pub fn get_webhook_log(&self, limit: i64) -> anyhow::Result<Vec<WebhookLogEntry>> {
        let conn = self.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT id, webhook_id, alert_id, timestamp, status_code, success, error_message, attempts, payload_size
             FROM webhook_log ORDER BY timestamp DESC LIMIT ?1",
        )?;

        let rows = stmt.query_map(params![limit], |row| {
            let id: i64 = row.get(0)?;
            let webhook_id: String = row.get(1)?;
            let alert_id: String = row.get::<_, Option<String>>(2)?.unwrap_or_default();
            let timestamp_str: String = row.get(3)?;
            let status_code: Option<i64> = row.get(4)?;
            let success_int: i64 = row.get(5)?;
            let error_message: Option<String> = row.get(6)?;
            let attempts: i64 = row.get::<_, Option<i64>>(7)?.unwrap_or(1);
            let payload_size: Option<i64> = row.get(8)?;
            Ok((id, webhook_id, alert_id, timestamp_str, status_code, success_int, error_message, attempts, payload_size))
        })?;

        let mut entries = Vec::new();
        for row in rows {
            let (id, webhook_id, alert_id, timestamp_str, status_code, success_int, error_message, attempts, payload_size) = row?;

            let timestamp = DateTime::parse_from_rfc3339(&timestamp_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            entries.push(WebhookLogEntry {
                id,
                webhook_id,
                alert_id,
                timestamp,
                status_code: status_code.map(|v| v as u16),
                success: success_int != 0,
                error_message,
                attempts: attempts as u32,
                payload_size: payload_size.map(|v| v as u64),
            });
        }

        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_subsystem() -> SubsystemScore {
        SubsystemScore {
            score: 95.0,
            weight: 0.2,
            status: SensorStatus::Normal,
            primary_metric: "usage".to_string(),
            primary_value: 10.0,
        }
    }

    #[test]
    fn test_query_health_scores_is_sqli_safe() {
        let tmp = std::env::temp_dir().join("ghostops_storage_sqli_test.db");
        let _ = std::fs::remove_file(&tmp);
        let store = GhostStore::new(tmp.to_str().unwrap()).unwrap();
        store.run_migrations().unwrap();

        let score = EndpointHealthScore {
            overall: 92.5,
            grade: HealthGrade::A,
            subsystems: SubsystemHealthMap {
                cpu: sample_subsystem(),
                gpu: sample_subsystem(),
                memory: sample_subsystem(),
                storage: sample_subsystem(),
                network: sample_subsystem(),
                thermal: sample_subsystem(),
                battery: None,
            },
            factors: vec![],
            timestamp: Utc::now(),
        };
        store.insert_health_score(&score).unwrap();

        let res = store
            .query_health_scores(Some("2099-01-01'; DROP TABLE health_scores; --"), 10)
            .expect("parameterized query must not error");
        assert!(res.is_empty());

        let all = store.query_health_scores(None, 10).unwrap();
        assert_eq!(all.len(), 1);
        drop(store);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn test_fleet_peer_round_trip() {
        let tmp = std::env::temp_dir().join("ghostops_storage_peer_test.db");
        let _ = std::fs::remove_file(&tmp);
        let store = GhostStore::new(tmp.to_str().unwrap()).unwrap();
        store.run_migrations().unwrap();

        let peer = FleetPeer {
            peer_id: "peer-1".to_string(),
            hostname: "node-alpha".to_string(),
            address: "192.168.1.50:7700".to_string(),
            auth_required: true,
            auth_token: Some("secret".to_string()),
            discovery_method: DiscoveryMethod::Mdns,
            status: PeerStatus::Online,
            last_seen: Some(Utc::now()),
            latency_ms: Some(12),
            version: Some("1.0.0".to_string()),
            os_info: Some("Windows".to_string()),
            use_tls: false,
            enabled: true,
            added_at: Utc::now(),
        };
        store.insert_fleet_peer(&peer).unwrap();

        let peers = store.get_fleet_peers().unwrap();
        assert_eq!(peers.len(), 1);
        assert!(matches!(peers[0].discovery_method, DiscoveryMethod::Mdns));
        assert_eq!(peers[0].status, PeerStatus::Online);
        assert_eq!(peers[0].hostname, "node-alpha");

        drop(store);
        let _ = std::fs::remove_file(&tmp);
    }
}
