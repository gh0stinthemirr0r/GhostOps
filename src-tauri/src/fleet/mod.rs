// fleet/mod.rs — FleetManager coordinator for Phase 8 multi-endpoint fleet management

pub mod client;
pub mod discovery;

use crate::*;
use client::FleetClient;
use discovery::{DiscoveryEvent, FleetDiscovery};

use dashmap::DashMap;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, RwLock};
use tracing::{debug, error, info, warn};
use chrono::Utc;

/// FleetManager coordinates peer discovery, health monitoring, and cross-endpoint
/// data aggregation for the GhostOps fleet mesh.
pub struct FleetManager {
    peers: Arc<DashMap<String, FleetPeer>>,
    client: Arc<FleetClient>,
    config: Arc<RwLock<FleetConfig>>,
    discovery_tx: mpsc::Sender<DiscoveryEvent>,
    discovery_rx: Arc<tokio::sync::Mutex<mpsc::Receiver<DiscoveryEvent>>>,
    event_tx: broadcast::Sender<GhostEvent>,
    store: Arc<storage::GhostStore>,
}

impl FleetManager {
    /// Create a new FleetManager.
    ///
    /// Initializes the HTTP client, discovery channel, and loads any previously
    /// persisted peers from the database.
    pub fn new(
        config: FleetConfig,
        event_tx: broadcast::Sender<GhostEvent>,
        store: Arc<storage::GhostStore>,
    ) -> anyhow::Result<Self> {
        let timeout_ms = config.request_timeout_ms;

        // Fleet peers commonly use self-signed TLS certificates, so we default
        // to the insecure client. For strict validation environments, use `new`.
        let client = Arc::new(FleetClient::new_insecure(timeout_ms)?);

        let (discovery_tx, discovery_rx) = mpsc::channel::<DiscoveryEvent>(100);

        let peers = Arc::new(DashMap::new());

        // Load previously persisted peers from the store
        match store.get_fleet_peers() {
            Ok(existing_peers) => {
                for peer in existing_peers {
                    debug!("Loaded persisted fleet peer: {} ({})", peer.hostname, peer.peer_id);
                    peers.insert(peer.peer_id.clone(), peer);
                }
                info!("Loaded {} persisted fleet peers", peers.len());
            }
            Err(e) => {
                warn!("Failed to load persisted fleet peers: {e}");
            }
        }

        Ok(Self {
            peers,
            client,
            config: Arc::new(RwLock::new(config)),
            discovery_tx,
            discovery_rx: Arc::new(tokio::sync::Mutex::new(discovery_rx)),
            event_tx,
            store,
        })
    }

    /// Start fleet operations: mDNS discovery, static peer loading, health checks.
    ///
    /// This spawns background tasks for:
    ///   1. mDNS advertisement and browse (if fleet feature enabled)
    ///   2. Static peer registration from config
    ///   3. Discovery event processing loop
    ///   4. Periodic health check loop
    pub async fn start(
        &self,
        api_port: u16,
        machine_id: &str,
        hostname: &str,
        auth_required: bool,
        use_tls: bool,
    ) {
        let config = self.config.read().await;
        if !config.enabled {
            warn!("Fleet management is disabled in config; skipping fleet start");
            return;
        }

        // ── mDNS Discovery ──
        #[cfg(feature = "fleet")]
        {
            if config.mdns_enabled {
                let service_type = config.mdns_service_type.clone();
                let tx = self.discovery_tx.clone();

                match FleetDiscovery::new(
                    &service_type,
                    hostname,
                    api_port,
                    machine_id,
                    auth_required,
                    use_tls,
                    tx,
                ) {
                    Ok(discovery) => {
                        // Advertise our presence
                        if let Err(e) = discovery.advertise() {
                            error!("Failed to advertise via mDNS: {e}");
                        }

                        // Spawn the browse loop as a background task
                        tokio::spawn(async move {
                            if let Err(e) = discovery.browse().await {
                                error!("mDNS browse loop exited with error: {e}");
                            }
                        });

                        info!("Fleet mDNS discovery started on port {api_port}");
                    }
                    Err(e) => {
                        error!("Failed to initialize mDNS discovery: {e}");
                    }
                }
            } else {
                info!("Fleet mDNS discovery disabled in config");
            }
        }

        #[cfg(not(feature = "fleet"))]
        {
            if config.mdns_enabled {
                warn!("Fleet feature not compiled in; mDNS discovery unavailable");
            }
        }

        // ── Static Peers ──
        let static_peers = config.static_peers.clone();
        drop(config); // release the read lock before async operations

        for (idx, entry) in static_peers.iter().enumerate() {
            let peer_id = format!("static-{}", idx);
            let peer = FleetPeer {
                peer_id: peer_id.clone(),
                hostname: entry.address.clone(),
                address: entry.address.clone(),
                auth_required: entry.auth_token.is_some(),
                auth_token: entry.auth_token.clone(),
                discovery_method: DiscoveryMethod::Manual,
                status: PeerStatus::Discovered,
                last_seen: None,
                latency_ms: None,
                version: None,
                os_info: None,
                use_tls: entry.use_tls,
                enabled: true,
                added_at: Utc::now(),
            };

            if let Err(e) = self.add_peer(peer).await {
                error!("Failed to add static peer {}: {e}", entry.address);
            }
        }

        // ── Spawn discovery event processing loop ──
        {
            let peers = self.peers.clone();
            let store = self.store.clone();
            let event_tx = self.event_tx.clone();
            let discovery_rx = self.discovery_rx.clone();

            tokio::spawn(async move {
                Self::discovery_loop(discovery_rx, peers, store, event_tx).await;
            });
        }

        // ── Spawn health check loop ──
        {
            let peers = self.peers.clone();
            let client = self.client.clone();
            let config = self.config.clone();
            let store = self.store.clone();
            let event_tx = self.event_tx.clone();

            tokio::spawn(async move {
                Self::health_check_loop(peers, client, config, store, event_tx).await;
            });
        }

        info!("FleetManager started successfully");
    }

    // ── Public API ──

    /// Add a peer to the fleet. Persists to storage and broadcasts a discovery event.
    pub async fn add_peer(&self, peer: FleetPeer) -> anyhow::Result<()> {
        let peer_id = peer.peer_id.clone();
        info!("Adding fleet peer: {} ({}) at {}", peer.hostname, peer_id, peer.address);

        self.peers.insert(peer_id.clone(), peer.clone());

        if let Err(e) = self.store.insert_fleet_peer(&peer) {
            error!("Failed to persist fleet peer {peer_id}: {e}");
        }

        let _ = self.event_tx.send(GhostEvent::FleetPeerDiscovered(peer));
        Ok(())
    }

    /// Remove a peer from the fleet by its peer_id.
    pub async fn remove_peer(&self, peer_id: &str) -> anyhow::Result<()> {
        info!("Removing fleet peer: {peer_id}");

        self.peers.remove(peer_id);

        if let Err(e) = self.store.delete_fleet_peer(peer_id) {
            error!("Failed to delete fleet peer {peer_id} from store: {e}");
        }

        let _ = self.event_tx.send(GhostEvent::FleetPeerRemoved {
            peer_id: peer_id.to_string(),
        });

        Ok(())
    }

    /// Toggle whether a peer is enabled or disabled. Returns `Ok(true)` if the
    /// peer was found and updated, `Ok(false)` if not found.
    pub async fn toggle_peer(&self, peer_id: &str, enabled: bool) -> anyhow::Result<bool> {
        if let Some(mut entry) = self.peers.get_mut(peer_id) {
            entry.enabled = enabled;
            let updated_peer = entry.clone();
            drop(entry);

            if let Err(e) = self.store.update_fleet_peer(&updated_peer) {
                error!("Failed to persist toggle for peer {peer_id}: {e}");
            }

            info!("Fleet peer {peer_id} enabled={enabled}");
            Ok(true)
        } else {
            warn!("Cannot toggle peer {peer_id}: not found");
            Ok(false)
        }
    }

    /// Return a snapshot of all known peers.
    pub fn get_peers(&self) -> Vec<FleetPeer> {
        self.peers.iter().map(|entry| entry.value().clone()).collect()
    }

    /// Look up a single peer by its peer_id.
    pub fn get_peer(&self, peer_id: &str) -> Option<FleetPeer> {
        self.peers.get(peer_id).map(|entry| entry.value().clone())
    }

    /// Build a full fleet snapshot by fanning out concurrent requests to all
    /// enabled, online peers. Includes endpoint summaries and aggregated alerts.
    pub async fn get_fleet_snapshot(&self) -> FleetSnapshot {
        let all_peers: Vec<FleetPeer> = self
            .peers
            .iter()
            .map(|entry| entry.value().clone())
            .collect();

        let total_peers = all_peers.len();

        // Filter to enabled peers that are online (or at least not explicitly disabled)
        let eligible_peers: Vec<FleetPeer> = all_peers
            .iter()
            .filter(|p| p.enabled && p.status == PeerStatus::Online)
            .cloned()
            .collect();

        // Fan out concurrent snapshot requests
        let mut handles = Vec::new();
        for peer in &eligible_peers {
            let client = self.client.clone();
            let peer = peer.clone();
            handles.push(tokio::spawn(async move {
                let result = client.get_snapshot(&peer).await;
                (peer, result)
            }));
        }

        let mut endpoints = Vec::new();
        let mut fleet_alerts = Vec::new();
        let mut online_count = 0usize;

        for handle in handles {
            let result = handle.await;
            let (peer, snapshot_result) = match result {
                Ok(inner) => inner,
                Err(e) => {
                    error!("Fleet snapshot task panicked: {e}");
                    continue;
                }
            };

            match snapshot_result {
                Ok(snapshot) => {
                    online_count += 1;

                    // Extract key metrics
                    let cpu_usage = Some(snapshot.cpu_metrics.global_usage_percent);
                    let cpu_temp = snapshot.cpu_metrics.temperature_celsius;

                    let gpu_usage = snapshot
                        .gpu_metrics
                        .first()
                        .map(|g| g.gpu_usage_percent);
                    let gpu_temp = snapshot
                        .gpu_metrics
                        .first()
                        .map(|g| g.temperature_celsius);

                    let memory_usage = Some(snapshot.memory.usage_percent);

                    // Compute average disk usage across all disks
                    let disk_usage = if !snapshot.disk_metrics.is_empty() {
                        let total: f32 = snapshot
                            .disk_metrics
                            .iter()
                            .map(|d| d.usage_percent)
                            .sum();
                        Some(total / snapshot.disk_metrics.len() as f32)
                    } else {
                        None
                    };

                    // Determine endpoint health from thresholds
                    let health = Self::compute_health(cpu_usage, cpu_temp, gpu_temp);

                    // Count active (unacknowledged) alerts — we'll collect them below
                    let active_alerts = 0usize; // will be updated from alert query

                    let summary = EndpointSummary {
                        peer_id: peer.peer_id.clone(),
                        hostname: peer.hostname.clone(),
                        os_info: peer.os_info.clone().unwrap_or_else(|| "unknown".into()),
                        status: PeerStatus::Online,
                        latency_ms: peer.latency_ms,
                        cpu_usage_percent: cpu_usage,
                        cpu_temp_celsius: cpu_temp,
                        gpu_usage_percent: gpu_usage,
                        gpu_temp_celsius: gpu_temp,
                        memory_usage_percent: memory_usage,
                        disk_usage_percent: disk_usage,
                        active_alerts,
                        health,
                        last_updated: Some(snapshot.timestamp),
                    };

                    endpoints.push(summary);

                    // Collect alerts from the snapshot's sensor readings that are in
                    // warning or critical state, converting them into FleetAlerts
                    for sensor in &snapshot.sensors {
                        if sensor.status == SensorStatus::Critical || sensor.status == SensorStatus::Warning {
                            let severity = match sensor.status {
                                SensorStatus::Critical => AlertSeverity::Critical,
                                SensorStatus::Warning => AlertSeverity::Warning,
                                _ => AlertSeverity::Info,
                            };

                            let alert = Alert {
                                id: format!("{}-{}", peer.peer_id, sensor.sensor_id),
                                rule_id: String::new(),
                                rule_name: format!("Sensor {}", sensor.label),
                                timestamp: sensor.timestamp,
                                severity,
                                category: sensor.category.to_string(),
                                title: format!("{} {} on {}", sensor.status, sensor.label, peer.hostname),
                                message: format!(
                                    "{}: {:.1} {}",
                                    sensor.label, sensor.value, sensor.unit
                                ),
                                sensor_id: Some(sensor.sensor_id.clone()),
                                current_value: Some(sensor.value),
                                threshold: sensor.critical_threshold,
                                acknowledged: false,
                            };

                            fleet_alerts.push(FleetAlert {
                                alert,
                                source_peer_id: peer.peer_id.clone(),
                                source_hostname: peer.hostname.clone(),
                            });
                        }
                    }
                }
                Err(e) => {
                    debug!(
                        "Failed to get snapshot from peer {} ({}): {e}",
                        peer.hostname, peer.peer_id
                    );

                    endpoints.push(EndpointSummary {
                        peer_id: peer.peer_id.clone(),
                        hostname: peer.hostname.clone(),
                        os_info: peer.os_info.clone().unwrap_or_else(|| "unknown".into()),
                        status: peer.status.clone(),
                        latency_ms: peer.latency_ms,
                        cpu_usage_percent: None,
                        cpu_temp_celsius: None,
                        gpu_usage_percent: None,
                        gpu_temp_celsius: None,
                        memory_usage_percent: None,
                        disk_usage_percent: None,
                        active_alerts: 0,
                        health: EndpointHealth::Unknown,
                        last_updated: peer.last_seen,
                    });
                }
            }
        }

        // Sort alerts by timestamp descending
        fleet_alerts.sort_by_key(|a| std::cmp::Reverse(a.alert.timestamp));

        FleetSnapshot {
            timestamp: Utc::now(),
            total_peers,
            online_peers: online_count,
            endpoints,
            fleet_alerts,
        }
    }

    /// Query alerts from all online peers concurrently, tag each with source
    /// peer information, and return them sorted by timestamp (newest first).
    pub async fn get_fleet_alerts(&self) -> Vec<FleetAlert> {
        let online_peers: Vec<FleetPeer> = self
            .peers
            .iter()
            .filter(|entry| {
                let p = entry.value();
                p.enabled && p.status == PeerStatus::Online
            })
            .map(|entry| entry.value().clone())
            .collect();

        let mut handles = Vec::new();
        for peer in &online_peers {
            let client = self.client.clone();
            let peer = peer.clone();
            handles.push(tokio::spawn(async move {
                let result = client.get_alerts(&peer).await;
                (peer, result)
            }));
        }

        let mut all_alerts = Vec::new();
        for handle in handles {
            let result = handle.await;
            let (peer, alerts_result) = match result {
                Ok(inner) => inner,
                Err(e) => {
                    error!("Fleet alerts task panicked: {e}");
                    continue;
                }
            };

            match alerts_result {
                Ok(alerts) => {
                    for alert in alerts {
                        all_alerts.push(FleetAlert {
                            alert,
                            source_peer_id: peer.peer_id.clone(),
                            source_hostname: peer.hostname.clone(),
                        });
                    }
                }
                Err(e) => {
                    debug!(
                        "Failed to get alerts from peer {} ({}): {e}",
                        peer.hostname, peer.peer_id
                    );
                }
            }
        }

        // Sort by timestamp descending (newest first)
        all_alerts.sort_by_key(|a| std::cmp::Reverse(a.alert.timestamp));
        all_alerts
    }

    /// Fetch a full SystemSnapshot from a specific peer by peer_id.
    pub async fn get_peer_snapshot(&self, peer_id: &str) -> anyhow::Result<SystemSnapshot> {
        let peer = self
            .peers
            .get(peer_id)
            .map(|entry| entry.value().clone())
            .ok_or_else(|| anyhow::anyhow!("Peer not found: {peer_id}"))?;

        self.client
            .get_snapshot(&peer)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to get snapshot from peer {peer_id}: {e}"))
    }

    // ── Internal Loops ──

    /// Process discovery events from the mDNS browse loop (or manual additions).
    /// Converts DiscoveredPeer into FleetPeer and registers or removes them.
    async fn discovery_loop(
        discovery_rx: Arc<tokio::sync::Mutex<mpsc::Receiver<DiscoveryEvent>>>,
        peers: Arc<DashMap<String, FleetPeer>>,
        store: Arc<storage::GhostStore>,
        event_tx: broadcast::Sender<GhostEvent>,
    ) {
        let mut rx = discovery_rx.lock().await;
        info!("Fleet discovery loop started");

        while let Some(event) = rx.recv().await {
            match event {
                DiscoveryEvent::PeerFound(discovered) => {
                    let peer_id = discovered.machine_id.clone();

                    // Skip if we already know about this peer
                    if peers.contains_key(&peer_id) {
                        debug!("Discovery: peer {} already known, skipping", peer_id);
                        continue;
                    }

                    let peer = FleetPeer {
                        peer_id: peer_id.clone(),
                        hostname: discovered.hostname,
                        address: discovered.address,
                        auth_required: discovered.auth_required,
                        auth_token: None,
                        discovery_method: DiscoveryMethod::Mdns,
                        status: PeerStatus::Discovered,
                        last_seen: None,
                        latency_ms: None,
                        version: Some(discovered.version),
                        os_info: Some(discovered.os_info),
                        use_tls: discovered.use_tls,
                        enabled: true,
                        added_at: Utc::now(),
                    };

                    info!(
                        "Discovery: new peer found — {} ({}) at {}",
                        peer.hostname, peer_id, peer.address
                    );

                    peers.insert(peer_id.clone(), peer.clone());

                    if let Err(e) = store.insert_fleet_peer(&peer) {
                        error!("Failed to persist discovered peer {peer_id}: {e}");
                    }

                    let _ = event_tx.send(GhostEvent::FleetPeerDiscovered(peer));
                }

                DiscoveryEvent::PeerRemoved { machine_id } => {
                    info!("Discovery: peer removed — {machine_id}");

                    peers.remove(&machine_id);

                    if let Err(e) = store.delete_fleet_peer(&machine_id) {
                        error!("Failed to delete removed peer {machine_id} from store: {e}");
                    }

                    let _ = event_tx.send(GhostEvent::FleetPeerRemoved {
                        peer_id: machine_id,
                    });
                }
            }
        }

        warn!("Fleet discovery loop exited — channel closed");
    }

    /// Periodically health-check all enabled peers, updating their status,
    /// latency, and last_seen timestamp. Emits online/offline transition events.
    async fn health_check_loop(
        peers: Arc<DashMap<String, FleetPeer>>,
        client: Arc<FleetClient>,
        config: Arc<RwLock<FleetConfig>>,
        store: Arc<storage::GhostStore>,
        event_tx: broadcast::Sender<GhostEvent>,
    ) {
        info!("Fleet health check loop started");

        loop {
            let interval_secs = {
                let cfg = config.read().await;
                cfg.health_check_interval_secs
            };

            tokio::time::sleep(std::time::Duration::from_secs(interval_secs)).await;

            // Collect all enabled peers for health checking
            let peer_list: Vec<FleetPeer> = peers
                .iter()
                .filter(|entry| entry.value().enabled)
                .map(|entry| entry.value().clone())
                .collect();

            debug!("Health checking {} enabled peers", peer_list.len());

            for peer in peer_list {
                let peer_id = peer.peer_id.clone();
                let previous_status = peer.status.clone();

                match client.health_check(&peer).await {
                    Ok((healthy, latency_ms, version)) => {
                        if let Some(mut entry) = peers.get_mut(&peer_id) {
                            let new_status = if healthy {
                                PeerStatus::Online
                            } else {
                                PeerStatus::Offline
                            };

                            entry.status = new_status.clone();
                            entry.latency_ms = Some(latency_ms);
                            entry.last_seen = Some(Utc::now());
                            entry.version = Some(version);

                            let updated = entry.clone();
                            drop(entry);

                            // Persist updated peer
                            if let Err(e) = store.update_fleet_peer(&updated) {
                                error!("Failed to persist health update for {peer_id}: {e}");
                            }

                            // Emit transition events
                            if previous_status != PeerStatus::Online
                                && new_status == PeerStatus::Online
                            {
                                info!("Fleet peer came online: {} ({})", updated.hostname, peer_id);
                                let _ = event_tx.send(GhostEvent::FleetPeerOnline {
                                    peer_id: peer_id.clone(),
                                });
                            }
                        }
                    }
                    Err(e) => {
                        let err_msg = e.to_string();
                        let new_status = if err_msg.contains("auth_failed") {
                            PeerStatus::AuthFailed
                        } else {
                            PeerStatus::Offline
                        };

                        if let Some(mut entry) = peers.get_mut(&peer_id) {
                            entry.status = new_status.clone();

                            let updated = entry.clone();
                            drop(entry);

                            if let Err(e) = store.update_fleet_peer(&updated) {
                                error!("Failed to persist offline status for {peer_id}: {e}");
                            }

                            // Emit offline event on transition
                            if previous_status == PeerStatus::Online
                                && new_status != PeerStatus::Online
                            {
                                warn!(
                                    "Fleet peer went offline: {} ({}) — {}",
                                    updated.hostname, peer_id, err_msg
                                );
                                let _ = event_tx.send(GhostEvent::FleetPeerOffline {
                                    peer_id: peer_id.clone(),
                                });
                            }
                        }

                        debug!("Health check failed for {peer_id}: {err_msg}");
                    }
                }
            }
        }
    }

    // ── Helpers ──

    /// Compute endpoint health based on CPU usage, CPU temperature, and GPU temperature.
    ///
    /// Thresholds:
    ///   - Critical: cpu > 95% OR any temp > 90 C
    ///   - Warning:  cpu > 80% OR any temp > 75 C
    ///   - Healthy:  otherwise
    fn compute_health(
        cpu_usage: Option<f32>,
        cpu_temp: Option<f32>,
        gpu_temp: Option<f32>,
    ) -> EndpointHealth {
        let cpu_pct = cpu_usage.unwrap_or(0.0);
        let cpu_t = cpu_temp.unwrap_or(0.0);
        let gpu_t = gpu_temp.unwrap_or(0.0);

        if cpu_pct > 95.0 || cpu_t > 90.0 || gpu_t > 90.0 {
            EndpointHealth::Critical
        } else if cpu_pct > 80.0 || cpu_t > 75.0 || gpu_t > 75.0 {
            EndpointHealth::Warning
        } else {
            EndpointHealth::Healthy
        }
    }
}
