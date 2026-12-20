// webhooks/mod.rs — Alert webhook dispatcher for external integrations
use crate::{Alert, AlertSeverity, SystemSnapshot, WebhookConfig, WebhookType, WebhookLogEntry};
use anyhow::{Context, Result};
use chrono::Utc;
use parking_lot::RwLock;
use std::sync::Arc;
use tracing::{info, warn, error, debug};

pub struct WebhookDispatcher {
    client: reqwest::Client,
    configs: Arc<RwLock<Vec<WebhookConfig>>>,
    store: Arc<crate::storage::GhostStore>,
}

impl WebhookDispatcher {
    pub fn new(configs: Vec<WebhookConfig>, store: Arc<crate::storage::GhostStore>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("GhostOps-Webhook/1.0")
            .build()
            .unwrap_or_default();

        Self {
            client,
            configs: Arc::new(RwLock::new(configs)),
            store,
        }
    }

    /// Dispatch an alert to all matching webhooks
    pub async fn dispatch(&self, alert: &Alert, snapshot: Option<&SystemSnapshot>) {
        let configs = self.configs.read().clone();

        for config in &configs {
            if !config.enabled {
                continue;
            }

            // Check severity threshold
            if !severity_meets_minimum(&alert.severity, &config.min_severity) {
                continue;
            }

            // Check cooldown & stamp atomically before spawning to avoid duplicate race dispatches
            {
                let mut configs_guard = self.configs.write();
                if let Some(entry) = configs_guard.iter_mut().find(|c| c.id == config.id) {
                    if let Some(last_fired) = &entry.last_fired {
                        let elapsed = Utc::now().signed_duration_since(*last_fired);
                        if elapsed.num_seconds() < entry.cooldown_seconds as i64 {
                            debug!(
                                "Webhook {} in cooldown ({} < {}s)",
                                entry.name,
                                elapsed.num_seconds(),
                                entry.cooldown_seconds
                            );
                            continue;
                        }
                    }
                    entry.last_fired = Some(Utc::now());
                }
            }

            if let Err(e) = validate_webhook_url(&config.url) {
                warn!("Skipping invalid webhook URL for {}: {e}", config.name);
                continue;
            }

            let snap = if config.include_snapshot { snapshot.cloned() } else { None };
            let config_clone = config.clone();
            let alert_clone = alert.clone();
            let client = self.client.clone();
            let store = self.store.clone();

            tokio::spawn(async move {
                let result = send_webhook(&client, &config_clone, &alert_clone, snap.as_ref()).await;
                let log_entry = match &result {
                    Ok((status_code, attempts)) => {
                        info!(
                            "Webhook {} delivered for alert {} (status {})",
                            config_clone.name, alert_clone.id, status_code
                        );
                        WebhookLogEntry {
                            id: 0,
                            webhook_id: config_clone.id.clone(),
                            alert_id: alert_clone.id.clone(),
                            timestamp: Utc::now(),
                            status_code: Some(*status_code),
                            success: true,
                            error_message: None,
                            attempts: *attempts,
                            payload_size: None,
                        }
                    }
                    Err(e) => {
                        error!(
                            "Webhook {} failed for alert {}: {}",
                            config_clone.name, alert_clone.id, e
                        );
                        WebhookLogEntry {
                            id: 0,
                            webhook_id: config_clone.id.clone(),
                            alert_id: alert_clone.id.clone(),
                            timestamp: Utc::now(),
                            status_code: None,
                            success: false,
                            error_message: Some(e.to_string()),
                            attempts: config_clone.max_retries.min(10) + 1,
                            payload_size: None,
                        }
                    }
                };

                if let Err(e) = store.insert_webhook_log(&log_entry) {
                    error!("Failed to log webhook delivery: {e}");
                }
            });
        }
    }

    /// Test a webhook configuration (sends a test payload)
    pub async fn test_webhook(&self, config_id: &str) -> Result<(u16, String)> {
        let configs = self.configs.read().clone();
        let config = configs.iter()
            .find(|c| c.id == config_id)
            .ok_or_else(|| anyhow::anyhow!("Webhook config {} not found", config_id))?
            .clone();

        let test_alert = Alert {
            id: "test-alert-000".into(),
            rule_id: "test-rule-000".into(),
            rule_name: "Test Alert".into(),
            timestamp: Utc::now(),
            severity: AlertSeverity::Info,
            category: "Test".into(),
            title: "GhostOps Webhook Test".into(),
            message: "This is a test alert from GhostOps webhook configuration.".into(),
            sensor_id: None,
            current_value: Some(42.0),
            threshold: Some(100.0),
            acknowledged: false,
        };

        validate_webhook_url(&config.url)?;

        let payload = build_payload(&config, &test_alert, None);
        let payload_str = serde_json::to_string(&payload)?;

        let mut req = self.client.post(&config.url)
            .header("Content-Type", "application/json")
            .body(payload_str.clone());

        // Add custom headers
        for (key, value) in &config.headers {
            req = req.header(key, value);
        }

        // Add HMAC signature for GenericHttp with secret
        if config.webhook_type == WebhookType::GenericHttp {
            if let Some(ref secret) = config.secret {
                let signature = compute_hmac_signature(secret, &payload_str);
                req = req.header("X-GhostOps-Signature", format!("sha256={signature}"));
            }
        }

        let resp = req.send().await.context("Test webhook request failed")?;
        let status = resp.status().as_u16();
        let raw_body = resp.text().await.unwrap_or_default();
        let body: String = raw_body.chars().take(4096).collect();

        Ok((status, body))
    }

    /// Update webhook configurations at runtime
    pub fn update_configs(&self, configs: Vec<WebhookConfig>) {
        *self.configs.write() = configs;
    }

    /// Get current webhook configurations
    pub fn get_configs(&self) -> Vec<WebhookConfig> {
        self.configs.read().clone()
    }
}

/// Send a webhook with retry logic
async fn send_webhook(
    client: &reqwest::Client,
    config: &WebhookConfig,
    alert: &Alert,
    snapshot: Option<&SystemSnapshot>,
) -> Result<(u16, u32)> {
    let payload = build_payload(config, alert, snapshot);
    let payload_str = serde_json::to_string(&payload)?;

    let max_retries = config.max_retries.min(10);
    for attempt in 0..=max_retries {
        let mut req = client.post(&config.url)
            .header("Content-Type", "application/json")
            .body(payload_str.clone());

        // Add custom headers
        for (key, value) in &config.headers {
            req = req.header(key, value);
        }

        // Add HMAC signature for GenericHttp
        if config.webhook_type == WebhookType::GenericHttp {
            if let Some(ref secret) = config.secret {
                let signature = compute_hmac_signature(secret, &payload_str);
                req = req.header("X-GhostOps-Signature", format!("sha256={signature}"));
            }
        }

        let backoff_mult = 1u64.checked_shl(attempt).unwrap_or(u64::MAX);
        let delay = config.retry_delay_ms.saturating_mul(backoff_mult).min(60_000);

        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    return Ok((status.as_u16(), attempt + 1));
                }

                if status.as_u16() == 429 && attempt < max_retries {
                    warn!(
                        "Webhook {} rate limited, retrying in {}ms (attempt {}/{})",
                        config.name, delay, attempt + 1, max_retries + 1
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                    continue;
                }

                if attempt < max_retries {
                    warn!(
                        "Webhook {} returned {}, retrying in {}ms (attempt {}/{})",
                        config.name, status.as_u16(), delay, attempt + 1, max_retries + 1
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                } else {
                    anyhow::bail!(
                        "Webhook failed after {} attempts, last status: {}",
                        max_retries + 1,
                        status.as_u16()
                    );
                }
            }
            Err(e) => {
                if attempt < max_retries {
                    warn!(
                        "Webhook {} error: {}, retrying in {}ms (attempt {}/{})",
                        config.name, e, delay, attempt + 1, max_retries + 1
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                } else {
                    anyhow::bail!(
                        "Webhook failed after {} attempts: {}",
                        max_retries + 1,
                        e
                    );
                }
            }
        }
    }

    anyhow::bail!("Webhook exhausted all retries")
}

/// Build platform-specific payload
fn build_payload(
    config: &WebhookConfig,
    alert: &Alert,
    snapshot: Option<&SystemSnapshot>,
) -> serde_json::Value {
    match config.webhook_type {
        WebhookType::Slack => build_slack_payload(alert, snapshot),
        WebhookType::Discord => build_discord_payload(alert, snapshot),
        WebhookType::PagerDuty => build_pagerduty_payload(alert, config, snapshot),
        WebhookType::MsTeams => build_teams_payload(alert, snapshot),
        WebhookType::GenericHttp => build_generic_payload(alert, snapshot),
    }
}

fn severity_icon(severity: &AlertSeverity) -> &'static str {
    match severity {
        AlertSeverity::Emergency => "\u{1F534}",
        AlertSeverity::Critical => "\u{26D4}",
        AlertSeverity::Warning => "\u{26A0}\u{FE0F}",
        AlertSeverity::Info => "\u{2139}\u{FE0F}",
    }
}

fn severity_color(severity: &AlertSeverity) -> u32 {
    match severity {
        AlertSeverity::Emergency => 0xFF0000,
        AlertSeverity::Critical => 0xFF4444,
        AlertSeverity::Warning => 0xFFA500,
        AlertSeverity::Info => 0x00BFFF,
    }
}

fn build_slack_payload(alert: &Alert, _snapshot: Option<&SystemSnapshot>) -> serde_json::Value {
    let icon = severity_icon(&alert.severity);
    let value_str = alert.current_value
        .map(|v| format!("{v:.1}"))
        .unwrap_or_else(|| "N/A".into());
    let threshold_str = alert.threshold
        .map(|t| format!("{t:.1}"))
        .unwrap_or_else(|| "N/A".into());

    serde_json::json!({
        "blocks": [
            {
                "type": "header",
                "text": {
                    "type": "plain_text",
                    "text": format!("{icon} GhostOps Alert: {}", alert.title),
                    "emoji": true
                }
            },
            {
                "type": "section",
                "fields": [
                    { "type": "mrkdwn", "text": format!("*Severity:*\n{}", alert.severity) },
                    { "type": "mrkdwn", "text": format!("*Category:*\n{}", alert.category) },
                    { "type": "mrkdwn", "text": format!("*Value:*\n{value_str}") },
                    { "type": "mrkdwn", "text": format!("*Threshold:*\n{threshold_str}") },
                    { "type": "mrkdwn", "text": format!("*Timestamp:*\n{}", alert.timestamp.to_rfc3339()) }
                ]
            },
            {
                "type": "context",
                "elements": [
                    { "type": "mrkdwn", "text": "Sent by *GhostOps v1.2.0*" }
                ]
            }
        ]
    })
}

fn build_discord_payload(alert: &Alert, _snapshot: Option<&SystemSnapshot>) -> serde_json::Value {
    let icon = severity_icon(&alert.severity);
    let color = severity_color(&alert.severity);
    let value_str = alert.current_value
        .map(|v| format!("{v:.1}"))
        .unwrap_or_else(|| "N/A".into());
    let threshold_str = alert.threshold
        .map(|t| format!("{t:.1}"))
        .unwrap_or_else(|| "N/A".into());

    serde_json::json!({
        "embeds": [{
            "title": format!("{icon} GhostOps Alert"),
            "description": format!("**{}**", alert.title),
            "color": color,
            "fields": [
                { "name": "Severity", "value": format!("{}", alert.severity), "inline": true },
                { "name": "Category", "value": &alert.category, "inline": true },
                { "name": "Current Value", "value": value_str, "inline": true },
                { "name": "Threshold", "value": threshold_str, "inline": true }
            ],
            "footer": { "text": "GhostOps v1.2.0" },
            "timestamp": alert.timestamp.to_rfc3339()
        }]
    })
}

fn build_pagerduty_payload(
    alert: &Alert,
    config: &WebhookConfig,
    _snapshot: Option<&SystemSnapshot>,
) -> serde_json::Value {
    let pd_severity = match alert.severity {
        AlertSeverity::Emergency | AlertSeverity::Critical => "critical",
        AlertSeverity::Warning => "warning",
        AlertSeverity::Info => "info",
    };

    serde_json::json!({
        "routing_key": config.secret.clone().unwrap_or_default(),
        "event_action": "trigger",
        "dedup_key": format!("ghostops-{}", alert.id),
        "payload": {
            "summary": format!("GhostOps: {} ({})", alert.title, alert.message),
            "severity": pd_severity,
            "source": "GhostOps",
            "component": &alert.category,
            "group": "hardware_monitoring",
            "class": "telemetry",
            "custom_details": {
                "current_value": alert.current_value,
                "threshold": alert.threshold,
                "ghostops_version": "1.2.0"
            }
        }
    })
}

fn build_teams_payload(alert: &Alert, _snapshot: Option<&SystemSnapshot>) -> serde_json::Value {
    let icon = severity_icon(&alert.severity);
    let value_str = alert.current_value
        .map(|v| format!("{v:.1}"))
        .unwrap_or_else(|| "N/A".into());

    serde_json::json!({
        "type": "message",
        "attachments": [{
            "contentType": "application/vnd.microsoft.card.adaptive",
            "content": {
                "$schema": "http://adaptivecards.io/schemas/adaptive-card.json",
                "type": "AdaptiveCard",
                "version": "1.4",
                "body": [
                    {
                        "type": "TextBlock",
                        "text": format!("{icon} GhostOps Alert: {}", alert.title),
                        "weight": "bolder",
                        "size": "large"
                    },
                    {
                        "type": "FactSet",
                        "facts": [
                            { "title": "Severity", "value": format!("{}", alert.severity) },
                            { "title": "Category", "value": &alert.category },
                            { "title": "Value", "value": value_str },
                            { "title": "Timestamp", "value": alert.timestamp.to_rfc3339() }
                        ]
                    },
                    {
                        "type": "TextBlock",
                        "text": &alert.message,
                        "wrap": true
                    }
                ]
            }
        }]
    })
}

fn build_generic_payload(alert: &Alert, snapshot: Option<&SystemSnapshot>) -> serde_json::Value {
    let endpoint_info = snapshot.map(|s| {
        serde_json::json!({
            "hostname": s.identity.hostname,
            "os": format!("{} {}", s.identity.os_name, s.identity.os_version),
            "ip": s.identity.local_ip
        })
    });

    let snapshot_json = snapshot
        .map(|s| {
            serde_json::json!({
                "timestamp": s.timestamp,
                "cpu_usage_percent": s.cpu_metrics.global_usage_percent,
                "cpu_temperature_celsius": s.cpu_metrics.temperature_celsius,
                "memory_usage_percent": s.memory.usage_percent,
                "gpu_usage_percent": s.gpu_metrics.first().map(|g| g.gpu_usage_percent),
                "gpu_temperature_celsius": s.gpu_metrics.first().map(|g| g.temperature_celsius),
            })
        })
        .unwrap_or(serde_json::Value::Null);

    serde_json::json!({
        "event": "alert_triggered",
        "source": "ghostops",
        "version": env!("CARGO_PKG_VERSION"),
        "alert": {
            "id": alert.id,
            "timestamp": alert.timestamp.to_rfc3339(),
            "severity": format!("{}", alert.severity),
            "category": &alert.category,
            "title": &alert.title,
            "message": &alert.message,
            "current_value": alert.current_value,
            "threshold": alert.threshold
        },
        "endpoint": endpoint_info,
        "snapshot": snapshot_json
    })
}

/// Validate webhook URL scheme and block obvious cloud metadata endpoints.
pub fn validate_webhook_url(raw_url: &str) -> Result<()> {
    let parsed = reqwest::Url::parse(raw_url.trim())
        .context("Invalid webhook URL")?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => anyhow::bail!("Unsupported webhook URL scheme: {other}"),
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| anyhow::anyhow!("Webhook URL missing host"))?
        .to_ascii_lowercase();
    if host == "169.254.169.254" || host == "metadata.google.internal" {
        anyhow::bail!("Refusing webhook URL targeting cloud metadata host: {host}");
    }
    Ok(())
}

/// Compute HMAC-SHA256 signature for webhook payload
fn compute_hmac_signature(secret: &str, body: &str) -> String {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;

    type HmacSha256 = Hmac<Sha256>;

    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .expect("HMAC accepts any key length");
    mac.update(body.as_bytes());
    let result = mac.finalize();
    hex::encode(result.into_bytes())
}

/// Check if an alert severity meets the minimum threshold
fn severity_meets_minimum(alert_severity: &AlertSeverity, min_severity: &AlertSeverity) -> bool {
    let level = |s: &AlertSeverity| -> u8 {
        match s {
            AlertSeverity::Info => 0,
            AlertSeverity::Warning => 1,
            AlertSeverity::Critical => 2,
            AlertSeverity::Emergency => 3,
        }
    };
    level(alert_severity) >= level(min_severity)
}
