use crate::*;
use crate::storage::GhostStore;
use chrono::Utc;
use parking_lot::RwLock;
use std::sync::Arc;
use uuid::Uuid;

// ── AlertEngine ──

pub struct AlertEngine {
    rules: RwLock<Vec<AlertRule>>,
    store: Arc<GhostStore>,
}

impl AlertEngine {
    /// Create a new AlertEngine with sensible default rules for common
    /// hardware monitoring thresholds.
    pub fn new(store: Arc<GhostStore>) -> Self {
        let default_rules = vec![
            AlertRule {
                id: Uuid::new_v4().to_string(),
                name: "CPU Temperature Critical".into(),
                sensor_id: None,
                category: AlertCategory::CpuTemperature,
                condition: AlertCondition::GreaterThan,
                threshold: 90.0,
                severity: AlertSeverity::Critical,
                enabled: true,
                cooldown_seconds: 300,
                last_fired: None,
            },
            AlertRule {
                id: Uuid::new_v4().to_string(),
                name: "CPU Temperature Warning".into(),
                sensor_id: None,
                category: AlertCategory::CpuTemperature,
                condition: AlertCondition::GreaterThan,
                threshold: 80.0,
                severity: AlertSeverity::Warning,
                enabled: true,
                cooldown_seconds: 300,
                last_fired: None,
            },
            AlertRule {
                id: Uuid::new_v4().to_string(),
                name: "CPU Usage High".into(),
                sensor_id: None,
                category: AlertCategory::CpuUsage,
                condition: AlertCondition::GreaterThan,
                threshold: 95.0,
                severity: AlertSeverity::Warning,
                enabled: true,
                cooldown_seconds: 60,
                last_fired: None,
            },
            AlertRule {
                id: Uuid::new_v4().to_string(),
                name: "GPU Temperature Critical".into(),
                sensor_id: None,
                category: AlertCategory::GpuTemperature,
                condition: AlertCondition::GreaterThan,
                threshold: 95.0,
                severity: AlertSeverity::Critical,
                enabled: true,
                cooldown_seconds: 300,
                last_fired: None,
            },
            AlertRule {
                id: Uuid::new_v4().to_string(),
                name: "Memory Usage Critical".into(),
                sensor_id: None,
                category: AlertCategory::MemoryUsage,
                condition: AlertCondition::GreaterThan,
                threshold: 95.0,
                severity: AlertSeverity::Critical,
                enabled: true,
                cooldown_seconds: 120,
                last_fired: None,
            },
            AlertRule {
                id: Uuid::new_v4().to_string(),
                name: "Disk Space Low".into(),
                sensor_id: None,
                category: AlertCategory::DiskUsage,
                condition: AlertCondition::GreaterThan,
                threshold: 90.0,
                severity: AlertSeverity::Warning,
                enabled: true,
                cooldown_seconds: 600,
                last_fired: None,
            },
            AlertRule {
                id: Uuid::new_v4().to_string(),
                name: "Battery Critical".into(),
                sensor_id: None,
                category: AlertCategory::BatteryLow,
                condition: AlertCondition::LessThan,
                threshold: 10.0,
                severity: AlertSeverity::Emergency,
                enabled: true,
                cooldown_seconds: 300,
                last_fired: None,
            },
        ];

        let initial_rules = match store.get_config_value("alert_rules_json") {
            Ok(Some(json_str)) => serde_json::from_str::<Vec<AlertRule>>(&json_str)
                .unwrap_or(default_rules),
            _ => {
                if let Ok(json_str) = serde_json::to_string(&default_rules) {
                    let _ = store.set_config_value("alert_rules_json", &json_str);
                }
                default_rules
            }
        };

        Self {
            rules: RwLock::new(initial_rules),
            store,
        }
    }

    fn persist_rules(&self, rules: &[AlertRule]) {
        if let Ok(json_str) = serde_json::to_string(rules) {
            if let Err(e) = self.store.set_config_value("alert_rules_json", &json_str) {
                tracing::error!("Failed to persist alert rules: {e}");
            }
        }
    }

    /// Evaluate all enabled rules against the current system snapshot.
    ///
    /// For each rule that fires, an `Alert` is created, persisted to the
    /// database, and returned in the result vector. Rules that are disabled
    /// or still within their cooldown window are silently skipped.
    pub fn evaluate(&self, snapshot: &SystemSnapshot) -> anyhow::Result<Vec<Alert>> {
        let mut triggered: Vec<Alert> = Vec::new();
        let now = Utc::now();

        // Collect triggered alerts while holding the rules lock, then drop it before DB I/O.
        {
            let mut rules = self.rules.write();

            for rule in rules.iter_mut() {
                if !rule.enabled {
                    continue;
                }

                // ── Cooldown check ──
                if let Some(last_fired) = rule.last_fired {
                    let elapsed = now
                        .signed_duration_since(last_fired)
                        .num_seconds();
                    if elapsed < rule.cooldown_seconds as i64 {
                        continue;
                    }
                }

                // ── Extract value for this rule's category (honoring sensor_id if specified) ──
                let value = match Self::extract_value(snapshot, &rule.category, rule.sensor_id.as_deref()) {
                    Some(v) => v,
                    None => continue,
                };

                // ── Evaluate condition ──
                if rule.condition.evaluate(value, rule.threshold) {
                    rule.last_fired = Some(now);

                    let operator = rule.condition.symbol();
                    let alert = Alert {
                        id: Uuid::new_v4().to_string(),
                        rule_id: rule.id.clone(),
                        rule_name: rule.name.clone(),
                        timestamp: now,
                        severity: rule.severity.clone(),
                        category: rule.category.to_string(),
                        title: rule.name.clone(),
                        message: format!(
                            "{}: current value {:.2} {} threshold {:.2}",
                            rule.name, value, operator, rule.threshold,
                        ),
                        sensor_id: rule.sensor_id.clone(),
                        current_value: Some(value),
                        threshold: Some(rule.threshold),
                        acknowledged: false,
                    };

                    tracing::warn!(
                        severity = %alert.severity,
                        category = %alert.category,
                        "Alert fired: {}",
                        alert.message
                    );

                    triggered.push(alert);
                }
            }
        }

        for alert in &triggered {
            if let Err(e) = self.store.insert_alert(alert) {
                tracing::error!(
                    "Failed to persist alert '{}': {e}",
                    alert.title
                );
            }
        }

        Ok(triggered)
    }

    /// Map an `AlertCategory` to the corresponding live value from the
    /// latest `SystemSnapshot`. Returns `None` when the requested data
    /// point is not available (e.g. no GPU installed, no battery, etc.).
    fn extract_value(
        snapshot: &SystemSnapshot,
        category: &AlertCategory,
        sensor_id: Option<&str>,
    ) -> Option<f64> {
        if let Some(sid) = sensor_id {
            if let Some(reading) = snapshot.sensors.iter().find(|s| s.sensor_id == sid) {
                return Some(reading.value);
            }
        }

        match category {
            AlertCategory::CpuUsage => {
                Some(snapshot.cpu_metrics.global_usage_percent as f64)
            }
            AlertCategory::CpuTemperature => {
                snapshot.cpu_metrics.temperature_celsius.map(|t| t as f64)
            }
            AlertCategory::GpuUsage => {
                snapshot
                    .gpu_metrics
                    .first()
                    .map(|g| g.gpu_usage_percent as f64)
            }
            AlertCategory::GpuTemperature => {
                snapshot
                    .gpu_metrics
                    .first()
                    .map(|g| g.temperature_celsius as f64)
            }
            AlertCategory::GpuVram => {
                snapshot.gpu_metrics.first().and_then(|g| {
                    if g.vram_total_mb == 0 {
                        None
                    } else {
                        Some((g.vram_used_mb as f64 / g.vram_total_mb as f64) * 100.0)
                    }
                })
            }
            AlertCategory::MemoryUsage => {
                Some(snapshot.memory.usage_percent as f64)
            }
            AlertCategory::SwapUsage => {
                Some(snapshot.memory.swap_usage_percent as f64)
            }
            AlertCategory::DiskUsage => {
                snapshot
                    .disk_metrics
                    .iter()
                    .map(|d| d.usage_percent as f64)
                    .fold(None, |max, val| match max {
                        None => Some(val),
                        Some(current) => Some(val.max(current)),
                    })
            }
            AlertCategory::DiskTemperature => {
                snapshot
                    .disk_metrics
                    .iter()
                    .filter_map(|d| d.temperature_celsius.map(|t| t as f64))
                    .reduce(f64::max)
            }
            AlertCategory::SensorTemperature => {
                snapshot
                    .sensors
                    .iter()
                    .filter(|s| s.category == SensorCategory::Temperature)
                    .map(|s| s.value)
                    .reduce(f64::max)
            }
            AlertCategory::FanSpeed => {
                snapshot
                    .sensors
                    .iter()
                    .filter(|s| s.category == SensorCategory::FanSpeed)
                    .map(|s| s.value)
                    .reduce(f64::max)
            }
            AlertCategory::NetworkErrors => {
                let total_err: u64 = snapshot
                    .network_metrics
                    .iter()
                    .map(|n| n.errors_in.saturating_add(n.errors_out))
                    .sum();
                Some(total_err as f64)
            }
            AlertCategory::ProcessCpu => {
                snapshot
                    .processes
                    .iter()
                    .map(|p| p.cpu_usage as f64)
                    .reduce(f64::max)
            }
            AlertCategory::BatteryLow => {
                snapshot
                    .battery
                    .as_ref()
                    .map(|b| b.charge_percent as f64)
            }
            AlertCategory::Custom => None,
        }
    }

    // ── Rule management helpers ──

    /// Append a new alert rule.
    pub fn add_rule(&self, rule: AlertRule) {
        let snapshot = {
            let mut rules = self.rules.write();
            rules.push(rule);
            rules.clone()
        };
        self.persist_rules(&snapshot);
    }

    /// Remove an alert rule by its unique id.
    pub fn remove_rule(&self, rule_id: &str) {
        let snapshot = {
            let mut rules = self.rules.write();
            rules.retain(|r| r.id != rule_id);
            rules.clone()
        };
        self.persist_rules(&snapshot);
    }

    /// Return a snapshot (clone) of all current rules.
    pub fn get_rules(&self) -> Vec<AlertRule> {
        self.rules.read().clone()
    }

    /// Enable or disable a rule by its unique id.
    pub fn toggle_rule(&self, rule_id: &str, enabled: bool) {
        let snapshot = {
            let mut rules = self.rules.write();
            if let Some(rule) = rules.iter_mut().find(|r| r.id == rule_id) {
                rule.enabled = enabled;
            }
            rules.clone()
        };
        self.persist_rules(&snapshot);
    }

    /// Update an existing alert rule's fields by its unique id.
    /// Only fields provided as `Some` are updated; `None` fields are left unchanged.
    #[allow(clippy::too_many_arguments)]
    pub fn update_rule(
        &self,
        rule_id: &str,
        name: Option<String>,
        threshold: Option<f64>,
        severity: Option<AlertSeverity>,
        cooldown_seconds: Option<u64>,
        condition: Option<AlertCondition>,
        enabled: Option<bool>,
    ) {
        let snapshot = {
            let mut rules = self.rules.write();
            if let Some(rule) = rules.iter_mut().find(|r| r.id == rule_id) {
                if let Some(n) = name {
                    rule.name = n;
                }
                if let Some(t) = threshold {
                    rule.threshold = t;
                }
                if let Some(s) = severity {
                    rule.severity = s;
                }
                if let Some(c) = cooldown_seconds {
                    rule.cooldown_seconds = c;
                }
                if let Some(cond) = condition {
                    rule.condition = cond;
                }
                if let Some(e) = enabled {
                    rule.enabled = e;
                }
            }
            rules.clone()
        };
        self.persist_rules(&snapshot);
    }
}
