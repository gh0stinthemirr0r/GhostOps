// fleet/discovery.rs — mDNS/DNS-SD peer discovery layer
use anyhow::{Context, Result};
use std::collections::HashMap;
use tokio::sync::mpsc;
use tracing::{info, warn, debug, error};

/// A peer discovered via mDNS/DNS-SD
#[derive(Debug, Clone)]
pub struct DiscoveredPeer {
    pub hostname: String,
    pub address: String,
    pub machine_id: String,
    pub auth_required: bool,
    pub use_tls: bool,
    pub version: String,
    pub os_info: String,
}

/// mDNS discovery event sent from the browse loop to FleetManager
#[derive(Debug, Clone)]
pub enum DiscoveryEvent {
    PeerFound(DiscoveredPeer),
    PeerRemoved { machine_id: String },
}

/// FleetDiscovery handles mDNS/DNS-SD advertisement and browsing.
/// Gated behind the `fleet` feature flag.
pub struct FleetDiscovery {
    #[cfg(feature = "fleet")]
    daemon: mdns_sd::ServiceDaemon,
    service_type: String,
    instance_name: String,
    port: u16,
    txt_records: HashMap<String, String>,
    event_tx: mpsc::Sender<DiscoveryEvent>,
}

impl FleetDiscovery {
    /// Create a new FleetDiscovery instance.
    ///
    /// - `service_type`: mDNS service type, e.g. "_ghostops._tcp.local."
    /// - `hostname`: local machine hostname
    /// - `port`: the API port to advertise
    /// - `machine_id`: unique machine identifier
    /// - `auth_required`: whether this instance requires auth
    /// - `use_tls`: whether this instance uses TLS
    /// - `event_tx`: channel for sending discovery events to FleetManager
    pub fn new(
        service_type: &str,
        hostname: &str,
        port: u16,
        machine_id: &str,
        auth_required: bool,
        use_tls: bool,
        event_tx: mpsc::Sender<DiscoveryEvent>,
    ) -> Result<Self> {
        let instance_name = format!("GhostOps-{hostname}");
        let mut txt_records = HashMap::new();
        txt_records.insert("version".into(), "1.0.0".into());
        txt_records.insert("machine_id".into(), machine_id.to_string());
        txt_records.insert("auth".into(), auth_required.to_string());
        txt_records.insert("tls".into(), use_tls.to_string());
        txt_records.insert("os".into(), std::env::consts::OS.to_string());

        #[cfg(feature = "fleet")]
        let daemon = mdns_sd::ServiceDaemon::new()
            .context("Failed to create mDNS daemon")?;

        Ok(Self {
            #[cfg(feature = "fleet")]
            daemon,
            service_type: service_type.to_string(),
            instance_name,
            port,
            txt_records,
            event_tx,
        })
    }

    /// Register this instance on the network via mDNS
    #[cfg(feature = "fleet")]
    pub fn advertise(&self) -> Result<()> {
        use mdns_sd::ServiceInfo;

        let hostname = hostname::get()
            .map(|h| h.to_string_lossy().to_string())
            .unwrap_or_else(|_| "unknown".to_string());

        let properties: Vec<(&str, &str)> = self.txt_records.iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();

        let service_info = ServiceInfo::new(
            &self.service_type,
            &self.instance_name,
            &format!("{hostname}.local."),
            "",
            self.port,
            &properties[..],
        ).context("Failed to create mDNS ServiceInfo")?;

        self.daemon
            .register(service_info)
            .context("Failed to register mDNS service")?;

        info!(
            "mDNS: Advertising {} on port {}",
            self.instance_name, self.port
        );

        Ok(())
    }

    #[cfg(not(feature = "fleet"))]
    pub fn advertise(&self) -> Result<()> {
        warn!("mDNS: Fleet feature not enabled, skipping advertisement");
        Ok(())
    }

    /// Start browsing for other GhostOps instances.
    /// Discovered peers are sent through the event channel.
    /// This should be spawned as a background tokio task.
    #[cfg(feature = "fleet")]
    pub async fn browse(&self) -> Result<()> {
        use mdns_sd::ServiceEvent;

        let receiver = self.daemon.browse(&self.service_type)
            .context("Failed to start mDNS browse")?;

        let event_tx = self.event_tx.clone();
        let our_machine_id = self.txt_records.get("machine_id")
            .cloned()
            .unwrap_or_default();

        info!("mDNS: Browsing for {} services", self.service_type);

        loop {
            match receiver.recv_async().await {
                Ok(event) => {
                    match event {
                        ServiceEvent::SearchStarted(stype) => {
                            debug!("mDNS: Search started for {stype}");
                        }
                        ServiceEvent::ServiceFound(stype, fullname) => {
                            debug!("mDNS: Service found: {fullname} ({stype})");
                        }
                        ServiceEvent::ServiceResolved(info) => {
                            let txt = info.get_properties();

                            let machine_id = txt.get("machine_id")
                                .map(|p| p.val_str().to_string())
                                .unwrap_or_default();

                            // Skip ourselves
                            if machine_id == our_machine_id {
                                continue;
                            }

                            let auth_required = txt.get("auth")
                                .map(|p| p.val_str() == "true")
                                .unwrap_or(false);

                            let use_tls = txt.get("tls")
                                .map(|p| p.val_str() == "true")
                                .unwrap_or(false);

                            let version = txt.get("version")
                                .map(|p| p.val_str().to_string())
                                .unwrap_or_else(|| "unknown".into());

                            let os_info = txt.get("os")
                                .map(|p| p.val_str().to_string())
                                .unwrap_or_else(|| "unknown".into());

                            let hostname = info.get_hostname().trim_end_matches('.').to_string();

                            // Build address from first available IP + port
                            let port = info.get_port();
                            let addresses = info.get_addresses();
                            let ip = addresses.iter().next()
                                .map(|a| a.to_string())
                                .unwrap_or_else(|| hostname.clone());

                            let address = format!("{ip}:{port}");

                            info!("mDNS: Resolved peer {hostname} at {address} (id={machine_id})");

                            let peer = DiscoveredPeer {
                                hostname,
                                address,
                                machine_id: machine_id.clone(),
                                auth_required,
                                use_tls,
                                version,
                                os_info,
                            };

                            if event_tx.try_send(DiscoveryEvent::PeerFound(peer)).is_err() {
                                warn!("mDNS: Discovery event channel full, dropping peer {machine_id}");
                            }
                        }
                        ServiceEvent::ServiceRemoved(_, fullname) => {
                            // Extract machine_id from the fullname if possible
                            // Fullname format: "GhostOps-HOSTNAME._ghostops._tcp.local."
                            info!("mDNS: Service removed: {fullname}");
                            // We can't easily extract machine_id from the fullname,
                            // so the health check loop will handle marking peers offline.
                        }
                        _ => {}
                    }
                }
                Err(e) => {
                    error!("mDNS: Browse receiver error: {e}");
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
            }
        }
    }

    #[cfg(not(feature = "fleet"))]
    pub async fn browse(&self) -> Result<()> {
        warn!("mDNS: Fleet feature not enabled, skipping browse");
        Ok(())
    }

    /// Stop advertising and browsing
    #[cfg(feature = "fleet")]
    pub fn shutdown(&self) -> Result<()> {
        info!("mDNS: Shutting down discovery");
        self.daemon.shutdown()
            .map_err(|e| anyhow::anyhow!("Failed to shutdown mDNS: {e}"))?;
        Ok(())
    }

    #[cfg(not(feature = "fleet"))]
    pub fn shutdown(&self) -> Result<()> {
        Ok(())
    }
}
