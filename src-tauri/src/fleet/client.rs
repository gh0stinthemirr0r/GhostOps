// fleet/client.rs — HTTP client for remote GhostOps API consumption
use crate::{FleetPeer, SystemSnapshot, Alert, SensorReading};
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::time::{Duration, Instant};

#[derive(Debug, Deserialize)]
struct ApiEnvelope<T> {
    success: bool,
    data: Option<T>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AlertsPayload {
    alerts: Vec<Alert>,
}

#[derive(Debug, Deserialize)]
struct SensorHistoryPayload {
    records: Vec<SensorReading>,
}

pub struct FleetClient {
    client: reqwest::Client,
    #[allow(dead_code)]
    timeout: Duration,
}

impl FleetClient {
    /// Create a new FleetClient with strict TLS validation
    pub fn new(timeout_ms: u64) -> Result<Self> {
        let timeout = Duration::from_millis(timeout_ms);
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .connect_timeout(Duration::from_secs(5))
            .pool_max_idle_per_host(4)
            .user_agent("GhostOps-Fleet/1.0")
            .build()
            .context("Failed to build HTTP client")?;

        Ok(Self { client, timeout })
    }

    /// Build a client that accepts self-signed certificates (for peer-to-peer TLS)
    pub fn new_insecure(timeout_ms: u64) -> Result<Self> {
        let timeout = Duration::from_millis(timeout_ms);
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .connect_timeout(Duration::from_secs(5))
            .pool_max_idle_per_host(4)
            .user_agent("GhostOps-Fleet/1.0")
            .danger_accept_invalid_certs(true)
            .build()
            .context("Failed to build insecure HTTP client")?;

        Ok(Self { client, timeout })
    }

    /// Health check — GET /api/v1/health
    /// Returns (is_healthy, latency_ms, version)
    pub async fn health_check(&self, peer: &FleetPeer) -> Result<(bool, u32, String)> {
        let url = Self::build_url(peer, "/api/v1/health")?;
        let start = Instant::now();

        let req = self.client.get(&url);
        let req = Self::add_auth(req, peer);
        let resp = req.send().await.context("Health check request failed")?;

        let latency = start.elapsed().as_millis() as u32;
        let status = resp.status();

        if status.is_success() {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            let version = body.get("version")
                .or_else(|| body.get("data").and_then(|d| d.get("version")))
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string();
            Ok((true, latency, version))
        } else if status.as_u16() == 401 || status.as_u16() == 403 {
            anyhow::bail!("auth_failed")
        } else {
            anyhow::bail!("Health check returned status {}", status.as_u16())
        }
    }

    /// Fetch full snapshot — GET /api/v1/snapshot
    pub async fn get_snapshot(&self, peer: &FleetPeer) -> Result<SystemSnapshot> {
        let url = Self::build_url(peer, "/api/v1/snapshot")?;
        let req = self.client.get(&url);
        let req = Self::add_auth(req, peer);
        let resp = req.send().await.context("Snapshot request failed")?;

        if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 {
            anyhow::bail!("auth_failed");
        }

        let env = resp
            .error_for_status()
            .context("Snapshot request returned error")?
            .json::<ApiEnvelope<SystemSnapshot>>()
            .await
            .context("Failed to parse snapshot response")?;

        if !env.success {
            anyhow::bail!("{}", env.error.unwrap_or_else(|| "Remote snapshot error".into()));
        }
        env.data.ok_or_else(|| anyhow::anyhow!("Empty snapshot payload"))
    }

    /// Fetch subsystem data — GET /api/v1/snapshot/{subsystem}
    pub async fn get_subsystem(
        &self,
        peer: &FleetPeer,
        subsystem: &str,
    ) -> Result<serde_json::Value> {
        let url = Self::build_url(peer, &format!("/api/v1/snapshot/{subsystem}"))?;
        let req = self.client.get(&url);
        let req = Self::add_auth(req, peer);

        let resp = req.send().await
            .context("Subsystem request failed")?
            .error_for_status()
            .context("Subsystem request returned error")?
            .json::<serde_json::Value>()
            .await
            .context("Failed to parse subsystem response")?;

        Ok(resp.get("data").cloned().unwrap_or(resp))
    }

    /// Fetch alerts — GET /api/v1/alerts
    pub async fn get_alerts(&self, peer: &FleetPeer) -> Result<Vec<Alert>> {
        let url = Self::build_url(peer, "/api/v1/alerts")?;
        let req = self.client.get(&url);
        let req = Self::add_auth(req, peer);

        let env = req.send().await
            .context("Alerts request failed")?
            .error_for_status()
            .context("Alerts request returned error")?
            .json::<ApiEnvelope<AlertsPayload>>()
            .await
            .context("Failed to parse alerts response")?;

        if !env.success {
            anyhow::bail!("{}", env.error.unwrap_or_else(|| "Remote alerts error".into()));
        }
        Ok(env.data.map(|d| d.alerts).unwrap_or_default())
    }

    /// Fetch sensor history — GET /api/v1/history/sensors?sensor_id=...&since=...
    pub async fn get_sensor_history(
        &self,
        peer: &FleetPeer,
        sensor_id: &str,
        since: DateTime<Utc>,
    ) -> Result<Vec<SensorReading>> {
        let url = Self::build_url(peer, "/api/v1/history/sensors")?;
        let req = self.client.get(&url)
            .query(&[
                ("sensor_id", sensor_id),
                ("since", &since.to_rfc3339()),
            ]);
        let req = Self::add_auth(req, peer);

        let env = req.send().await
            .context("Sensor history request failed")?
            .error_for_status()
            .context("Sensor history returned error")?
            .json::<ApiEnvelope<SensorHistoryPayload>>()
            .await
            .context("Failed to parse sensor history response")?;

        if !env.success {
            anyhow::bail!("{}", env.error.unwrap_or_else(|| "Remote sensor history error".into()));
        }
        Ok(env.data.map(|d| d.records).unwrap_or_default())
    }

    /// Fetch system info — GET /api/v1/info
    pub async fn get_system_info(
        &self,
        peer: &FleetPeer,
    ) -> Result<serde_json::Value> {
        let url = Self::build_url(peer, "/api/v1/info")?;
        let req = self.client.get(&url);
        let req = Self::add_auth(req, peer);

        let info = req.send().await
            .context("System info request failed")?
            .error_for_status()
            .context("System info returned error")?
            .json::<serde_json::Value>()
            .await
            .context("Failed to parse system info response")?;

        Ok(info.get("data").cloned().unwrap_or(info))
    }

    // ── Internal helpers ──

    fn validate_address(addr: &str) -> Result<&str> {
        let trimmed = addr.trim();
        if trimmed.is_empty()
            || trimmed.contains(['/', '?', '#', '@'])
            || trimmed.chars().any(char::is_whitespace)
        {
            anyhow::bail!("Invalid fleet peer address: '{addr}'");
        }
        Ok(trimmed)
    }

    fn build_url(peer: &FleetPeer, path: &str) -> Result<String> {
        let addr = Self::validate_address(&peer.address)?;
        let scheme = if peer.use_tls { "https" } else { "http" };
        Ok(format!("{scheme}://{addr}{path}"))
    }

    fn add_auth(req: reqwest::RequestBuilder, peer: &FleetPeer) -> reqwest::RequestBuilder {
        match &peer.auth_token {
            Some(token) => req.bearer_auth(token),
            None => req,
        }
    }
}
