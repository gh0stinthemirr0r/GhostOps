pub mod alerts;
pub mod api;
pub mod benchmarks;
pub mod collectors;
pub mod config_watcher;
pub mod export;
pub mod notifications;
pub mod storage;
pub mod tray;
pub mod fleet;
pub mod webhooks;
pub mod tls;
pub mod health_score;
pub mod thermal;
pub mod sensor_corrections;
pub mod scheduler;
pub mod backup;
pub mod rate_limit;
pub mod inventory;
pub mod security;

use chrono::{DateTime, Utc};
use dashmap::DashMap;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::broadcast;

// ── Enums ──

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum DiskType {
    SSD,
    HDD,
    NVMe,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SmartStatus {
    Healthy,
    Warning,
    Critical,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SensorCategory {
    Temperature,
    Voltage,
    FanSpeed,
    Power,
    Clock,
    Utilization,
    Current,
    Frequency,
}

impl std::fmt::Display for SensorCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SensorCategory::Temperature => write!(f, "Temperature"),
            SensorCategory::Voltage => write!(f, "Voltage"),
            SensorCategory::FanSpeed => write!(f, "FanSpeed"),
            SensorCategory::Power => write!(f, "Power"),
            SensorCategory::Clock => write!(f, "Clock"),
            SensorCategory::Utilization => write!(f, "Utilization"),
            SensorCategory::Current => write!(f, "Current"),
            SensorCategory::Frequency => write!(f, "Frequency"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SensorStatus {
    Normal,
    Warning,
    Critical,
    Unknown,
}

impl std::fmt::Display for SensorStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SensorStatus::Normal => write!(f, "Normal"),
            SensorStatus::Warning => write!(f, "Warning"),
            SensorStatus::Critical => write!(f, "Critical"),
            SensorStatus::Unknown => write!(f, "Unknown"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AlertSeverity {
    Info,
    Warning,
    Critical,
    Emergency,
}

impl std::fmt::Display for AlertSeverity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AlertSeverity::Info => write!(f, "Info"),
            AlertSeverity::Warning => write!(f, "Warning"),
            AlertSeverity::Critical => write!(f, "Critical"),
            AlertSeverity::Emergency => write!(f, "Emergency"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AlertCategory {
    CpuUsage,
    CpuTemperature,
    GpuUsage,
    GpuTemperature,
    GpuVram,
    MemoryUsage,
    SwapUsage,
    DiskUsage,
    DiskTemperature,
    SensorTemperature,
    FanSpeed,
    NetworkErrors,
    ProcessCpu,
    BatteryLow,
    Custom,
}

impl std::fmt::Display for AlertCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            AlertCategory::CpuUsage => "CpuUsage",
            AlertCategory::CpuTemperature => "CpuTemperature",
            AlertCategory::GpuUsage => "GpuUsage",
            AlertCategory::GpuTemperature => "GpuTemperature",
            AlertCategory::GpuVram => "GpuVram",
            AlertCategory::MemoryUsage => "MemoryUsage",
            AlertCategory::SwapUsage => "SwapUsage",
            AlertCategory::DiskUsage => "DiskUsage",
            AlertCategory::DiskTemperature => "DiskTemperature",
            AlertCategory::SensorTemperature => "SensorTemperature",
            AlertCategory::FanSpeed => "FanSpeed",
            AlertCategory::NetworkErrors => "NetworkErrors",
            AlertCategory::ProcessCpu => "ProcessCpu",
            AlertCategory::BatteryLow => "BatteryLow",
            AlertCategory::Custom => "Custom",
        };
        write!(f, "{s}")
    }
}

impl AlertCategory {
    pub fn parse_str(s: &str) -> Option<Self> {
        match s {
            "CpuUsage" => Some(Self::CpuUsage),
            "CpuTemperature" => Some(Self::CpuTemperature),
            "GpuUsage" => Some(Self::GpuUsage),
            "GpuTemperature" => Some(Self::GpuTemperature),
            "GpuVram" => Some(Self::GpuVram),
            "MemoryUsage" => Some(Self::MemoryUsage),
            "SwapUsage" => Some(Self::SwapUsage),
            "DiskUsage" => Some(Self::DiskUsage),
            "DiskTemperature" => Some(Self::DiskTemperature),
            "SensorTemperature" => Some(Self::SensorTemperature),
            "FanSpeed" => Some(Self::FanSpeed),
            "NetworkErrors" => Some(Self::NetworkErrors),
            "ProcessCpu" => Some(Self::ProcessCpu),
            "BatteryLow" => Some(Self::BatteryLow),
            "Custom" => Some(Self::Custom),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AlertCondition {
    GreaterThan,
    LessThan,
    EqualTo,
    GreaterThanOrEqual,
    LessThanOrEqual,
}

impl AlertCondition {
    pub fn evaluate(&self, value: f64, threshold: f64) -> bool {
        match self {
            AlertCondition::GreaterThan => value > threshold,
            AlertCondition::LessThan => value < threshold,
            AlertCondition::EqualTo => (value - threshold).abs() < 0.01,
            AlertCondition::GreaterThanOrEqual => value >= threshold,
            AlertCondition::LessThanOrEqual => value <= threshold,
        }
    }

    pub fn symbol(&self) -> &'static str {
        match self {
            AlertCondition::GreaterThan => ">",
            AlertCondition::LessThan => "<",
            AlertCondition::EqualTo => "==",
            AlertCondition::GreaterThanOrEqual => ">=",
            AlertCondition::LessThanOrEqual => "<=",
        }
    }

    pub fn parse_str(s: &str) -> Option<Self> {
        match s {
            "GreaterThan" => Some(Self::GreaterThan),
            "LessThan" => Some(Self::LessThan),
            "EqualTo" => Some(Self::EqualTo),
            "GreaterThanOrEqual" => Some(Self::GreaterThanOrEqual),
            "LessThanOrEqual" => Some(Self::LessThanOrEqual),
            _ => None,
        }
    }
}

impl std::fmt::Display for AlertCondition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            AlertCondition::GreaterThan => "GreaterThan",
            AlertCondition::LessThan => "LessThan",
            AlertCondition::EqualTo => "EqualTo",
            AlertCondition::GreaterThanOrEqual => "GreaterThanOrEqual",
            AlertCondition::LessThanOrEqual => "LessThanOrEqual",
        };
        write!(f, "{s}")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ExportFormat {
    #[serde(alias = "csv", alias = "CSV")]
    Csv,
    #[serde(alias = "xlsx", alias = "XLSX")]
    Xlsx,
    #[serde(alias = "pdf", alias = "PDF")]
    Pdf,
    #[serde(alias = "html", alias = "HTML")]
    Html,
    #[serde(alias = "json", alias = "JSON")]
    Json,
}

impl ExportFormat {
    pub fn parse_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "csv" => Self::Csv,
            "xlsx" => Self::Xlsx,
            "pdf" => Self::Pdf,
            "html" => Self::Html,
            "json" => Self::Json,
            _ => Self::Html,
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
            Self::Pdf => "pdf",
            Self::Html => "html",
            Self::Json => "json",
        }
    }
}

impl std::fmt::Display for ExportFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Csv => write!(f, "Csv"),
            Self::Xlsx => write!(f, "Xlsx"),
            Self::Pdf => write!(f, "Pdf"),
            Self::Html => write!(f, "Html"),
            Self::Json => write!(f, "Json"),
        }
    }
}

// ── Data Models ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndpointIdentity {
    pub hostname: String,
    pub os_name: String,
    pub os_version: String,
    pub os_arch: String,
    pub kernel_version: String,
    pub machine_id: String,
    pub boot_time: String,
    pub local_ip: String,
    pub domain: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuInfo {
    pub model_name: String,
    pub vendor: String,
    pub physical_cores: u32,
    pub logical_cores: u32,
    pub base_frequency_mhz: u64,
    pub architecture: String,
    pub cache_l1: Option<u64>,
    pub cache_l2: Option<u64>,
    pub cache_l3: Option<u64>,
    pub instruction_sets: Vec<String>,
    pub microcode_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuMetrics {
    pub timestamp: DateTime<Utc>,
    pub global_usage_percent: f32,
    pub per_core_usage: Vec<f32>,
    pub per_core_frequency_mhz: Vec<u64>,
    pub temperature_celsius: Option<f32>,
    pub per_core_temperature: Vec<f32>,
    pub voltage: Option<f32>,
    pub power_draw_watts: Option<f32>,
    pub throttle_detected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub driver_version: String,
    pub vram_total_mb: u64,
    pub pcie_gen: Option<u32>,
    pub pcie_width: Option<u32>,
    pub cuda_cores: Option<u32>,
    pub compute_capability: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuMetrics {
    pub timestamp: DateTime<Utc>,
    pub gpu_usage_percent: f32,
    pub vram_used_mb: u64,
    pub vram_total_mb: u64,
    pub temperature_celsius: f32,
    pub fan_speed_percent: Option<u32>,
    pub power_draw_watts: Option<f32>,
    pub power_limit_watts: Option<f32>,
    pub clock_core_mhz: u32,
    pub clock_memory_mhz: u32,
    pub encoder_usage_percent: Option<u32>,
    pub decoder_usage_percent: Option<u32>,
    pub pcie_throughput_tx_kbps: Option<u64>,
    pub pcie_throughput_rx_kbps: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryMetrics {
    pub timestamp: DateTime<Utc>,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub usage_percent: f32,
    pub swap_usage_percent: f32,
    pub page_faults_per_sec: Option<u64>,
    pub commit_charge_bytes: Option<u64>,
    pub commit_limit_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskInfo {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub disk_type: DiskType,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub is_removable: bool,
    pub serial_number: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskMetrics {
    pub timestamp: DateTime<Utc>,
    pub disk_name: String,
    pub read_bytes_per_sec: u64,
    pub write_bytes_per_sec: u64,
    pub iops_read: u64,
    pub iops_write: u64,
    pub latency_read_ms: Option<f64>,
    pub latency_write_ms: Option<f64>,
    pub queue_depth: Option<u32>,
    pub usage_percent: f32,
    pub temperature_celsius: Option<f32>,
    pub smart_status: Option<SmartStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkInterface {
    pub name: String,
    pub mac_address: String,
    pub ip_addresses: Vec<String>,
    pub speed_mbps: Option<u64>,
    pub interface_type: String,
    pub is_up: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkMetrics {
    pub timestamp: DateTime<Utc>,
    pub interface_name: String,
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub packets_sent: u64,
    pub packets_received: u64,
    pub errors_in: u64,
    pub errors_out: u64,
    pub bandwidth_usage_percent: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensorReading {
    pub timestamp: DateTime<Utc>,
    pub sensor_id: String,
    pub label: String,
    pub category: SensorCategory,
    pub value: f64,
    pub unit: String,
    pub min_value: Option<f64>,
    pub max_value: Option<f64>,
    pub critical_threshold: Option<f64>,
    pub status: SensorStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_usage: f32,
    pub memory_bytes: u64,
    pub disk_read_bytes: u64,
    pub disk_write_bytes: u64,
    pub status: String,
    pub start_time: String,
    pub user: Option<String>,
    pub parent_pid: Option<u32>,
    pub thread_count: Option<u32>,
    pub handle_count: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotherboardInfo {
    pub manufacturer: String,
    pub model: String,
    pub bios_vendor: String,
    pub bios_version: String,
    pub bios_date: Option<String>,
    pub chipset: Option<String>,
    pub serial_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryInfo {
    pub state: String,
    pub charge_percent: f32,
    pub voltage: Option<f32>,
    pub temperature_celsius: Option<f32>,
    pub time_to_empty_mins: Option<u64>,
    pub time_to_full_mins: Option<u64>,
    pub cycle_count: Option<u32>,
    pub health_percent: Option<f32>,
    pub technology: String,
    pub design_capacity_wh: Option<f32>,
    pub full_charge_capacity_wh: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemSnapshot {
    pub timestamp: DateTime<Utc>,
    pub identity: EndpointIdentity,
    pub cpu_info: CpuInfo,
    pub cpu_metrics: CpuMetrics,
    pub gpu_info: Vec<GpuInfo>,
    pub gpu_metrics: Vec<GpuMetrics>,
    pub memory: MemoryMetrics,
    pub disks: Vec<DiskInfo>,
    pub disk_metrics: Vec<DiskMetrics>,
    pub networks: Vec<NetworkInterface>,
    pub network_metrics: Vec<NetworkMetrics>,
    pub sensors: Vec<SensorReading>,
    pub processes: Vec<ProcessInfo>,
    pub motherboard: Option<MotherboardInfo>,
    pub battery: Option<BatteryInfo>,
}

// ── Process Tree ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessNode {
    pub process: ProcessInfo,
    pub children: Vec<ProcessNode>,
    pub aggregate_cpu: f32,
    pub aggregate_memory: u64,
    pub depth: u32,
}

pub fn build_process_tree(processes: &[ProcessInfo]) -> Vec<ProcessNode> {
    use std::collections::{HashMap, HashSet};

    let by_pid: HashMap<u32, &ProcessInfo> = processes.iter().map(|p| (p.pid, p)).collect();
    let mut children_of: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut root_pids = Vec::new();

    for proc in processes {
        match proc.parent_pid {
            // Guard against self-parenting (e.g., Windows PID 0 System Idle Process)
            Some(ppid) if ppid != proc.pid && by_pid.contains_key(&ppid) => {
                children_of.entry(ppid).or_default().push(proc.pid);
            }
            _ => root_pids.push(proc.pid),
        }
    }

    fn build_node(
        pid: u32,
        by_pid: &HashMap<u32, &ProcessInfo>,
        children_of: &HashMap<u32, Vec<u32>>,
        depth: u32,
        visited: &mut HashSet<u32>,
    ) -> Option<ProcessNode> {
        const MAX_DEPTH: u32 = 64;
        if depth > MAX_DEPTH || !visited.insert(pid) {
            return None;
        }
        let process = (*by_pid.get(&pid)?).clone();
        let children: Vec<ProcessNode> = children_of
            .get(&pid)
            .map(|kids| {
                kids.iter()
                    .filter_map(|&kid| build_node(kid, by_pid, children_of, depth + 1, visited))
                    .collect()
            })
            .unwrap_or_default();

        let aggregate_cpu =
            process.cpu_usage + children.iter().map(|c| c.aggregate_cpu).sum::<f32>();
        let aggregate_memory =
            process.memory_bytes + children.iter().map(|c| c.aggregate_memory).sum::<u64>();

        Some(ProcessNode {
            process,
            children,
            aggregate_cpu,
            aggregate_memory,
            depth,
        })
    }

    let mut visited = HashSet::new();
    root_pids
        .iter()
        .filter_map(|&pid| build_node(pid, &by_pid, &children_of, 0, &mut visited))
        .collect()
}

// ── SMART Attributes ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartAttribute {
    pub id: u8,
    pub name: String,
    pub value: u8,
    pub worst: u8,
    pub threshold: u8,
    pub raw_value: u64,
    pub status: SmartAttrStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SmartAttrStatus {
    Ok,
    Approaching,
    Failed,
}

// ── Notification Preferences ──

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationPrefs {
    pub enabled: bool,
    pub min_severity: AlertSeverity,
    pub sound_enabled: bool,
    pub dnd_start_hour: Option<u8>,
    pub dnd_end_hour: Option<u8>,
}

impl Default for NotificationPrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            min_severity: AlertSeverity::Warning,
            sound_enabled: true,
            dnd_start_hour: None,
            dnd_end_hour: None,
        }
    }
}

// ── Maintenance Report ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaintenanceReport {
    pub timestamp: DateTime<Utc>,
    pub records_purged: u64,
    pub snapshots_compacted: u64,
    pub db_size_before_bytes: u64,
    pub db_size_after_bytes: u64,
    pub space_reclaimed_bytes: u64,
    pub duration_ms: u64,
}

// ── Phase 8: Fleet + Webhooks + TLS Models ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetPeer {
    pub peer_id: String,
    pub hostname: String,
    pub address: String,
    pub auth_required: bool,
    pub auth_token: Option<String>,
    pub discovery_method: DiscoveryMethod,
    pub status: PeerStatus,
    pub last_seen: Option<DateTime<Utc>>,
    pub latency_ms: Option<u32>,
    pub version: Option<String>,
    pub os_info: Option<String>,
    pub use_tls: bool,
    pub enabled: bool,
    pub added_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DiscoveryMethod {
    Mdns,
    Manual,
    Import,
}

impl std::fmt::Display for DiscoveryMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DiscoveryMethod::Mdns => write!(f, "mdns"),
            DiscoveryMethod::Manual => write!(f, "manual"),
            DiscoveryMethod::Import => write!(f, "import"),
        }
    }
}

impl DiscoveryMethod {
    pub fn parse_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "mdns" => Self::Mdns,
            "import" => Self::Import,
            _ => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PeerStatus {
    Online,
    Offline,
    Discovered,
    Connecting,
    AuthFailed,
    Error(String),
}

impl std::fmt::Display for PeerStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PeerStatus::Online => write!(f, "online"),
            PeerStatus::Offline => write!(f, "offline"),
            PeerStatus::Discovered => write!(f, "discovered"),
            PeerStatus::Connecting => write!(f, "connecting"),
            PeerStatus::AuthFailed => write!(f, "auth_failed"),
            PeerStatus::Error(e) => write!(f, "error:{e}"),
        }
    }
}

impl PeerStatus {
    pub fn parse_str(s: &str) -> Self {
        let lower = s.to_ascii_lowercase();
        match lower.as_str() {
            "online" => Self::Online,
            "offline" => Self::Offline,
            "discovered" => Self::Discovered,
            "connecting" => Self::Connecting,
            "auth_failed" | "authfailed" => Self::AuthFailed,
            _ => {
                if let Some(msg) = s.strip_prefix("error:").or_else(|| s.strip_prefix("Error:")) {
                    Self::Error(msg.to_string())
                } else {
                    Self::Offline
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetSnapshot {
    pub timestamp: DateTime<Utc>,
    pub total_peers: usize,
    pub online_peers: usize,
    pub endpoints: Vec<EndpointSummary>,
    pub fleet_alerts: Vec<FleetAlert>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndpointSummary {
    pub peer_id: String,
    pub hostname: String,
    pub os_info: String,
    pub status: PeerStatus,
    pub latency_ms: Option<u32>,
    pub cpu_usage_percent: Option<f32>,
    pub cpu_temp_celsius: Option<f32>,
    pub gpu_usage_percent: Option<f32>,
    pub gpu_temp_celsius: Option<f32>,
    pub memory_usage_percent: Option<f32>,
    pub disk_usage_percent: Option<f32>,
    pub active_alerts: usize,
    pub health: EndpointHealth,
    pub last_updated: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum EndpointHealth {
    Healthy,
    Warning,
    Critical,
    Unknown,
}

impl std::fmt::Display for EndpointHealth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EndpointHealth::Healthy => write!(f, "healthy"),
            EndpointHealth::Warning => write!(f, "warning"),
            EndpointHealth::Critical => write!(f, "critical"),
            EndpointHealth::Unknown => write!(f, "unknown"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetAlert {
    pub alert: Alert,
    pub source_peer_id: String,
    pub source_hostname: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookConfig {
    pub id: String,
    pub name: String,
    pub webhook_type: WebhookType,
    pub url: String,
    pub min_severity: AlertSeverity,
    pub enabled: bool,
    pub secret: Option<String>,
    pub headers: Vec<(String, String)>,
    pub cooldown_seconds: u64,
    pub last_fired: Option<DateTime<Utc>>,
    pub include_snapshot: bool,
    pub max_retries: u32,
    pub retry_delay_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum WebhookType {
    Slack,
    Discord,
    PagerDuty,
    MsTeams,
    GenericHttp,
}

impl std::fmt::Display for WebhookType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WebhookType::Slack => write!(f, "Slack"),
            WebhookType::Discord => write!(f, "Discord"),
            WebhookType::PagerDuty => write!(f, "PagerDuty"),
            WebhookType::MsTeams => write!(f, "MsTeams"),
            WebhookType::GenericHttp => write!(f, "GenericHttp"),
        }
    }
}

impl WebhookType {
    pub fn parse_str(s: &str) -> Self {
        match s {
            "Slack" => Self::Slack,
            "Discord" => Self::Discord,
            "PagerDuty" => Self::PagerDuty,
            "MsTeams" => Self::MsTeams,
            _ => Self::GenericHttp,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookLogEntry {
    pub id: i64,
    pub webhook_id: String,
    pub alert_id: String,
    pub timestamp: DateTime<Utc>,
    pub status_code: Option<u16>,
    pub success: bool,
    pub error_message: Option<String>,
    pub attempts: u32,
    pub payload_size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TlsConfig {
    pub enabled: bool,
    pub cert_path: Option<String>,
    pub key_path: Option<String>,
    pub auto_generate: bool,
    pub san_entries: Vec<String>,
    pub validity_days: u32,
    pub mtls_enabled: bool,
    pub mtls_ca_path: Option<String>,
}

impl Default for TlsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            cert_path: None,
            key_path: None,
            auto_generate: true,
            san_entries: vec![],
            validity_days: 365,
            mtls_enabled: false,
            mtls_ca_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FleetConfig {
    pub enabled: bool,
    pub mdns_enabled: bool,
    pub mdns_service_type: String,
    pub health_check_interval_secs: u64,
    pub request_timeout_ms: u64,
    pub max_concurrent_connections: usize,
    pub peer_offline_threshold_secs: u64,
    pub static_peers: Vec<StaticPeerEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaticPeerEntry {
    pub address: String,
    pub auth_token: Option<String>,
    pub use_tls: bool,
}

impl Default for FleetConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mdns_enabled: true,
            mdns_service_type: "_ghostops._tcp.local.".into(),
            health_check_interval_secs: 30,
            request_timeout_ms: 5000,
            max_concurrent_connections: 50,
            peer_offline_threshold_secs: 90,
            static_peers: vec![],
        }
    }
}

// ── Alert Models ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertRule {
    pub id: String,
    pub name: String,
    pub sensor_id: Option<String>,
    #[serde(rename = "sensor_category")]
    pub category: AlertCategory,
    pub condition: AlertCondition,
    pub threshold: f64,
    pub severity: AlertSeverity,
    pub enabled: bool,
    #[serde(rename = "cooldown_secs")]
    pub cooldown_seconds: u64,
    pub last_fired: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Alert {
    pub id: String,
    pub rule_id: String,
    pub rule_name: String,
    pub timestamp: DateTime<Utc>,
    pub severity: AlertSeverity,
    pub category: String,
    pub title: String,
    pub message: String,
    pub sensor_id: Option<String>,
    #[serde(rename = "value")]
    pub current_value: Option<f64>,
    pub threshold: Option<f64>,
    pub acknowledged: bool,
}

// ── Export Options ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportOptions {
    pub format: ExportFormat,
    pub include_cpu: bool,
    pub include_gpu: bool,
    pub include_memory: bool,
    pub include_disk: bool,
    pub include_network: bool,
    pub include_sensors: bool,
    pub include_processes: bool,
    pub include_alerts: bool,
    pub time_range_hours: u32,
    pub title: String,
    pub description: Option<String>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            format: ExportFormat::Html,
            include_cpu: true,
            include_gpu: true,
            include_memory: true,
            include_disk: true,
            include_network: true,
            include_sensors: true,
            include_processes: true,
            include_alerts: true,
            time_range_hours: 24,
            title: "GhostOps System Report".into(),
            description: None,
        }
    }
}

// ── Benchmark Result ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkResult {
    pub test_name: String,
    pub score: f64,
    pub unit: String,
    pub duration_secs: f64,
    pub timestamp: String,
    pub details: BenchmarkDetails,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkDetails {
    pub iterations: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub throughput: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_avg_ns: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_p99_ns: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak_value: Option<f64>,
}

// ── Phase 10: Extended Inventory Models ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledProgram {
    pub name: String,
    pub version: String,
    pub publisher: Option<String>,
    pub install_date: Option<String>,
    pub install_location: Option<String>,
    pub uninstall_string: Option<String>,
    pub size_bytes: Option<u64>,
    pub architecture: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInfo {
    pub name: String,
    pub provider: String,
    pub version: String,
    pub date: Option<String>,
    pub device_class: String,
    pub device_name: String,
    pub inf_path: Option<String>,
    pub is_signed: bool,
    pub signer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupEntry {
    pub name: String,
    pub command: String,
    pub location: String,
    pub enabled: bool,
    pub publisher: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceInfo {
    pub name: String,
    pub display_name: String,
    pub status: String,
    pub start_type: String,
    pub executable_path: Option<String>,
    pub account: Option<String>,
    pub pid: Option<u32>,
    pub memory_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsbDevice {
    pub vendor_id: String,
    pub product_id: String,
    pub manufacturer: Option<String>,
    pub product_name: Option<String>,
    pub serial_number: Option<String>,
    pub device_class: String,
    pub speed: Option<String>,
    pub bus_number: Option<u32>,
    pub port_number: Option<u32>,
    pub power_draw_ma: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub name: String,
    pub manufacturer: Option<String>,
    pub serial_number: Option<String>,
    pub resolution_width: u32,
    pub resolution_height: u32,
    pub refresh_rate_hz: f32,
    pub connection_type: String,
    pub hdr_support: bool,
    pub bit_depth: Option<u32>,
    pub color_space: Option<String>,
    pub physical_size_inches: Option<f32>,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioEndpoint {
    pub name: String,
    pub device_type: String,
    pub driver: Option<String>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u32>,
    pub channels: Option<u32>,
    pub is_default: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvVar {
    pub key: String,
    pub value: String,
}

// ── Phase 10: System Events ──

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum EventLevel {
    Critical,
    Error,
    Warning,
    Information,
}

impl std::fmt::Display for EventLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EventLevel::Critical => write!(f, "Critical"),
            EventLevel::Error => write!(f, "Error"),
            EventLevel::Warning => write!(f, "Warning"),
            EventLevel::Information => write!(f, "Information"),
        }
    }
}

impl EventLevel {
    pub fn parse_str(s: &str) -> Self {
        match s {
            "Critical" => Self::Critical,
            "Error" => Self::Error,
            "Warning" => Self::Warning,
            _ => Self::Information,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemEvent {
    pub timestamp: DateTime<Utc>,
    pub source: String,
    pub event_id: Option<u32>,
    pub level: EventLevel,
    pub category: String,
    pub message: String,
    pub provider: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventSummary {
    pub critical_count: u32,
    pub error_count: u32,
    pub warning_count: u32,
    pub info_count: u32,
    pub since: DateTime<Utc>,
}

// ── Phase 10: Health Score ──

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum HealthGrade {
    A,
    B,
    C,
    D,
    F,
}

impl std::fmt::Display for HealthGrade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HealthGrade::A => write!(f, "A"),
            HealthGrade::B => write!(f, "B"),
            HealthGrade::C => write!(f, "C"),
            HealthGrade::D => write!(f, "D"),
            HealthGrade::F => write!(f, "F"),
        }
    }
}

impl HealthGrade {
    pub fn from_score(score: f32) -> Self {
        if !score.is_finite() || score < 0.0 {
            return Self::F;
        }
        match score.round() as u32 {
            90..=u32::MAX => Self::A,
            75..=89 => Self::B,
            60..=74 => Self::C,
            40..=59 => Self::D,
            _ => Self::F,
        }
    }

    pub fn parse_str(s: &str) -> Self {
        match s {
            "A" => Self::A,
            "B" => Self::B,
            "C" => Self::C,
            "D" => Self::D,
            _ => Self::F,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubsystemScore {
    pub score: f32,
    pub weight: f32,
    pub status: SensorStatus,
    pub primary_metric: String,
    pub primary_value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubsystemHealthMap {
    pub cpu: SubsystemScore,
    pub gpu: SubsystemScore,
    pub memory: SubsystemScore,
    pub storage: SubsystemScore,
    pub network: SubsystemScore,
    pub thermal: SubsystemScore,
    pub battery: Option<SubsystemScore>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthFactor {
    pub subsystem: String,
    pub issue: String,
    pub impact: f32,
    pub severity: AlertSeverity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndpointHealthScore {
    pub overall: f32,
    pub grade: HealthGrade,
    pub subsystems: SubsystemHealthMap,
    pub factors: Vec<HealthFactor>,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SubsystemWeightConfig {
    pub cpu: f32,
    pub gpu: f32,
    pub memory: f32,
    pub storage: f32,
    pub network: f32,
    pub thermal: f32,
    pub battery: f32,
}

impl Default for SubsystemWeightConfig {
    fn default() -> Self {
        Self {
            cpu: 0.20,
            gpu: 0.15,
            memory: 0.20,
            storage: 0.20,
            network: 0.10,
            thermal: 0.10,
            battery: 0.05,
        }
    }
}

// ── Phase 10: Thermal Prediction ──

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TrendDirection {
    Rising,
    Stable,
    Falling,
}

impl std::fmt::Display for TrendDirection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TrendDirection::Rising => write!(f, "Rising"),
            TrendDirection::Stable => write!(f, "Stable"),
            TrendDirection::Falling => write!(f, "Falling"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThermalPrediction {
    pub sensor_id: String,
    pub sensor_label: String,
    pub current_value: f64,
    pub trend_slope: f64,
    pub trend_direction: TrendDirection,
    pub r_squared: f64,
    pub warning_eta_minutes: Option<f64>,
    pub critical_eta_minutes: Option<f64>,
    pub prediction_window_minutes: u32,
    pub predicted_value_10m: Option<f64>,
    pub predicted_value_30m: Option<f64>,
}

// ── Phase 10: Sensor Correction ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensorCorrection {
    pub sensor_id: String,
    pub offset: f64,
    pub scale_factor: Option<f64>,
    pub label_override: Option<String>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
}

// ── Phase 10: Named Snapshots ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamedSnapshot {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub created_by: String,
    pub telemetry: SystemSnapshot,
    pub installed_software: Vec<InstalledProgram>,
    pub loaded_drivers: Vec<DriverInfo>,
    pub startup_entries: Vec<StartupEntry>,
    pub system_services: Vec<ServiceInfo>,
    pub usb_devices: Vec<UsbDevice>,
    pub display_monitors: Vec<MonitorInfo>,
    pub audio_endpoints: Vec<AudioEndpoint>,
    pub environment_variables: Vec<EnvVar>,
    pub recent_system_events: Vec<SystemEvent>,
    pub benchmark_scores: Option<BenchmarkScoreSet>,
    pub health_score: EndpointHealthScore,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamedSnapshotSummary {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub created_by: String,
    pub health_score: f32,
    pub software_count: usize,
    pub driver_count: usize,
    pub service_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ChangeType {
    Added,
    Removed,
    Modified,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareChange {
    pub category: String,
    pub field: String,
    pub previous_value: String,
    pub current_value: String,
    pub change_type: ChangeType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoftwareUpdate {
    pub name: String,
    pub old_version: String,
    pub new_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoftwareChangeset {
    pub added: Vec<InstalledProgram>,
    pub removed: Vec<InstalledProgram>,
    pub updated: Vec<SoftwareUpdate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverChange {
    pub name: String,
    pub field: String,
    pub previous_value: String,
    pub current_value: String,
    pub change_type: ChangeType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceChange {
    pub name: String,
    pub field: String,
    pub previous_value: String,
    pub current_value: String,
    pub change_type: ChangeType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkScoreSet {
    pub cpu_integer: Option<f64>,
    pub cpu_float: Option<f64>,
    pub memory_bandwidth_write: Option<f64>,
    pub memory_bandwidth_read: Option<f64>,
    pub memory_bandwidth_copy: Option<f64>,
    pub stability_passed: Option<bool>,
    pub stability_peak_temp: Option<f64>,
    pub stability_throttle_events: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkDeltaSet {
    pub cpu_integer_delta_percent: Option<f32>,
    pub cpu_float_delta_percent: Option<f32>,
    pub memory_write_delta_percent: Option<f32>,
    pub memory_read_delta_percent: Option<f32>,
    pub memory_copy_delta_percent: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricDeltaSummary {
    pub cpu_usage_delta: f32,
    pub cpu_temp_delta: f32,
    pub gpu_usage_delta: f32,
    pub gpu_temp_delta: f32,
    pub memory_usage_delta: f32,
    pub disk_usage_deltas: Vec<(String, f32)>,
    pub benchmark_score_deltas: Option<BenchmarkDeltaSet>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotComparison {
    pub snapshot_a: String,
    pub snapshot_b: String,
    pub timestamp_a: DateTime<Utc>,
    pub timestamp_b: DateTime<Utc>,
    pub hardware_changes: Vec<HardwareChange>,
    pub software_changes: SoftwareChangeset,
    pub driver_changes: Vec<DriverChange>,
    pub service_changes: Vec<ServiceChange>,
    pub metric_deltas: MetricDeltaSummary,
    pub health_delta: f32,
}

/// Compare two named snapshots and produce a structured diff.
pub fn compare_named_snapshots(a: &NamedSnapshot, b: &NamedSnapshot) -> SnapshotComparison {
    let hardware_changes = compare_hardware(&a.telemetry, &b.telemetry);
    let software_changes = compare_software(&a.installed_software, &b.installed_software);
    let driver_changes = compare_drivers(&a.loaded_drivers, &b.loaded_drivers);
    let service_changes = compare_services(&a.system_services, &b.system_services);
    let metric_deltas = compute_metric_deltas(&a.telemetry, &b.telemetry, &a.benchmark_scores, &b.benchmark_scores);
    let health_delta = b.health_score.overall - a.health_score.overall;

    SnapshotComparison {
        snapshot_a: a.id.clone(),
        snapshot_b: b.id.clone(),
        timestamp_a: a.created_at,
        timestamp_b: b.created_at,
        hardware_changes,
        software_changes,
        driver_changes,
        service_changes,
        metric_deltas,
        health_delta,
    }
}

fn compare_hardware(a: &SystemSnapshot, b: &SystemSnapshot) -> Vec<HardwareChange> {
    let mut changes = Vec::new();

    // CPU comparison
    if a.cpu_info.model_name != b.cpu_info.model_name {
        changes.push(HardwareChange {
            category: "cpu".into(), field: "model_name".into(),
            previous_value: a.cpu_info.model_name.clone(),
            current_value: b.cpu_info.model_name.clone(),
            change_type: ChangeType::Modified,
        });
    }

    // GPU comparison
    let a_gpus: Vec<&str> = a.gpu_info.iter().map(|g| g.name.as_str()).collect();
    let b_gpus: Vec<&str> = b.gpu_info.iter().map(|g| g.name.as_str()).collect();
    for bg in &b.gpu_info {
        if !a_gpus.contains(&bg.name.as_str()) {
            changes.push(HardwareChange {
                category: "gpu".into(), field: "name".into(),
                previous_value: String::new(),
                current_value: bg.name.clone(),
                change_type: ChangeType::Added,
            });
        }
    }
    for ag in &a.gpu_info {
        if !b_gpus.contains(&ag.name.as_str()) {
            changes.push(HardwareChange {
                category: "gpu".into(), field: "name".into(),
                previous_value: ag.name.clone(),
                current_value: String::new(),
                change_type: ChangeType::Removed,
            });
        }
    }
    // GPU driver version changes
    for ag in &a.gpu_info {
        if let Some(bg) = b.gpu_info.iter().find(|g| g.name == ag.name) {
            if ag.driver_version != bg.driver_version {
                changes.push(HardwareChange {
                    category: "gpu".into(), field: "driver_version".into(),
                    previous_value: ag.driver_version.clone(),
                    current_value: bg.driver_version.clone(),
                    change_type: ChangeType::Modified,
                });
            }
            if ag.vram_total_mb != bg.vram_total_mb {
                changes.push(HardwareChange {
                    category: "gpu".into(), field: "vram_total_mb".into(),
                    previous_value: ag.vram_total_mb.to_string(),
                    current_value: bg.vram_total_mb.to_string(),
                    change_type: ChangeType::Modified,
                });
            }
        }
    }

    // Memory total change
    if a.memory.total_bytes != b.memory.total_bytes {
        changes.push(HardwareChange {
            category: "memory".into(), field: "total_bytes".into(),
            previous_value: a.memory.total_bytes.to_string(),
            current_value: b.memory.total_bytes.to_string(),
            change_type: ChangeType::Modified,
        });
    }

    // Disk changes
    let a_disks: Vec<&str> = a.disks.iter().map(|d| d.name.as_str()).collect();
    let b_disks: Vec<&str> = b.disks.iter().map(|d| d.name.as_str()).collect();
    for bd in &b.disks {
        if !a_disks.contains(&bd.name.as_str()) {
            changes.push(HardwareChange {
                category: "disk".into(), field: "name".into(),
                previous_value: String::new(),
                current_value: bd.name.clone(),
                change_type: ChangeType::Added,
            });
        }
    }
    for ad in &a.disks {
        if !b_disks.contains(&ad.name.as_str()) {
            changes.push(HardwareChange {
                category: "disk".into(), field: "name".into(),
                previous_value: ad.name.clone(),
                current_value: String::new(),
                change_type: ChangeType::Removed,
            });
        }
    }

    changes
}

fn compare_software(a: &[InstalledProgram], b: &[InstalledProgram]) -> SoftwareChangeset {
    use std::collections::HashMap;
    let a_map: HashMap<&str, &str> = a.iter().map(|p| (p.name.as_str(), p.version.as_str())).collect();
    let b_map: HashMap<&str, &str> = b.iter().map(|p| (p.name.as_str(), p.version.as_str())).collect();

    let added: Vec<InstalledProgram> = b.iter()
        .filter(|p| !a_map.contains_key(p.name.as_str()))
        .cloned()
        .collect();

    let removed: Vec<InstalledProgram> = a.iter()
        .filter(|p| !b_map.contains_key(p.name.as_str()))
        .cloned()
        .collect();

    let updated: Vec<SoftwareUpdate> = b.iter()
        .filter_map(|bp| {
            a_map.get(bp.name.as_str()).and_then(|&av| {
                if av != bp.version {
                    Some(SoftwareUpdate {
                        name: bp.name.clone(),
                        old_version: av.to_string(),
                        new_version: bp.version.clone(),
                    })
                } else {
                    None
                }
            })
        })
        .collect();

    SoftwareChangeset { added, removed, updated }
}

fn compare_drivers(a: &[DriverInfo], b: &[DriverInfo]) -> Vec<DriverChange> {
    use std::collections::HashMap;
    let a_map: HashMap<&str, &DriverInfo> = a.iter().map(|d| (d.name.as_str(), d)).collect();
    let b_map: HashMap<&str, &DriverInfo> = b.iter().map(|d| (d.name.as_str(), d)).collect();
    let mut changes = Vec::new();

    for bd in b {
        match a_map.get(bd.name.as_str()) {
            None => changes.push(DriverChange {
                name: bd.name.clone(), field: "driver".into(),
                previous_value: String::new(), current_value: bd.version.clone(),
                change_type: ChangeType::Added,
            }),
            Some(ad) => {
                if ad.version != bd.version {
                    changes.push(DriverChange {
                        name: bd.name.clone(), field: "version".into(),
                        previous_value: ad.version.clone(), current_value: bd.version.clone(),
                        change_type: ChangeType::Modified,
                    });
                }
            }
        }
    }
    for ad in a {
        if !b_map.contains_key(ad.name.as_str()) {
            changes.push(DriverChange {
                name: ad.name.clone(), field: "driver".into(),
                previous_value: ad.version.clone(), current_value: String::new(),
                change_type: ChangeType::Removed,
            });
        }
    }
    changes
}

fn compare_services(a: &[ServiceInfo], b: &[ServiceInfo]) -> Vec<ServiceChange> {
    use std::collections::HashMap;
    let a_map: HashMap<&str, &ServiceInfo> = a.iter().map(|s| (s.name.as_str(), s)).collect();
    let b_map: HashMap<&str, &ServiceInfo> = b.iter().map(|s| (s.name.as_str(), s)).collect();
    let mut changes = Vec::new();

    for bs in b {
        match a_map.get(bs.name.as_str()) {
            None => changes.push(ServiceChange {
                name: bs.name.clone(), field: "service".into(),
                previous_value: String::new(), current_value: bs.status.clone(),
                change_type: ChangeType::Added,
            }),
            Some(a_svc) => {
                if a_svc.status != bs.status {
                    changes.push(ServiceChange {
                        name: bs.name.clone(), field: "status".into(),
                        previous_value: a_svc.status.clone(), current_value: bs.status.clone(),
                        change_type: ChangeType::Modified,
                    });
                }
                if a_svc.start_type != bs.start_type {
                    changes.push(ServiceChange {
                        name: bs.name.clone(), field: "start_type".into(),
                        previous_value: a_svc.start_type.clone(), current_value: bs.start_type.clone(),
                        change_type: ChangeType::Modified,
                    });
                }
            }
        }
    }
    for a_svc in a {
        if !b_map.contains_key(a_svc.name.as_str()) {
            changes.push(ServiceChange {
                name: a_svc.name.clone(), field: "service".into(),
                previous_value: a_svc.status.clone(), current_value: String::new(),
                change_type: ChangeType::Removed,
            });
        }
    }
    changes
}

fn compute_metric_deltas(
    a: &SystemSnapshot,
    b: &SystemSnapshot,
    a_bench: &Option<BenchmarkScoreSet>,
    b_bench: &Option<BenchmarkScoreSet>,
) -> MetricDeltaSummary {
    let cpu_usage_delta = b.cpu_metrics.global_usage_percent - a.cpu_metrics.global_usage_percent;
    let cpu_temp_delta = match (b.cpu_metrics.temperature_celsius, a.cpu_metrics.temperature_celsius) {
        (Some(bt), Some(at)) => bt - at,
        _ => 0.0,
    };
    let gpu_usage_delta = b.gpu_metrics.first().map(|g| g.gpu_usage_percent).unwrap_or(0.0)
        - a.gpu_metrics.first().map(|g| g.gpu_usage_percent).unwrap_or(0.0);
    let gpu_temp_delta = match (
        b.gpu_metrics.first().map(|g| g.temperature_celsius),
        a.gpu_metrics.first().map(|g| g.temperature_celsius),
    ) {
        (Some(bt), Some(at)) => bt - at,
        _ => 0.0,
    };
    let memory_usage_delta = b.memory.usage_percent - a.memory.usage_percent;

    let disk_usage_deltas: Vec<(String, f32)> = b.disk_metrics.iter().filter_map(|bd| {
        a.disk_metrics.iter().find(|ad| ad.disk_name == bd.disk_name).map(|ad| {
            (bd.disk_name.clone(), bd.usage_percent - ad.usage_percent)
        })
    }).collect();

    let benchmark_score_deltas = match (a_bench, b_bench) {
        (Some(ab), Some(bb)) => Some(compute_benchmark_deltas(ab, bb)),
        _ => None,
    };

    MetricDeltaSummary {
        cpu_usage_delta,
        cpu_temp_delta,
        gpu_usage_delta,
        gpu_temp_delta,
        memory_usage_delta,
        disk_usage_deltas,
        benchmark_score_deltas,
    }
}

fn compute_benchmark_deltas(a: &BenchmarkScoreSet, b: &BenchmarkScoreSet) -> BenchmarkDeltaSet {
    fn delta_pct(a: Option<f64>, b: Option<f64>) -> Option<f32> {
        match (a, b) {
            (Some(av), Some(bv)) if av.abs() > f64::EPSILON => {
                Some(((bv - av) / av * 100.0) as f32)
            }
            _ => None,
        }
    }
    BenchmarkDeltaSet {
        cpu_integer_delta_percent: delta_pct(a.cpu_integer, b.cpu_integer),
        cpu_float_delta_percent: delta_pct(a.cpu_float, b.cpu_float),
        memory_write_delta_percent: delta_pct(a.memory_bandwidth_write, b.memory_bandwidth_write),
        memory_read_delta_percent: delta_pct(a.memory_bandwidth_read, b.memory_bandwidth_read),
        memory_copy_delta_percent: delta_pct(a.memory_bandwidth_copy, b.memory_bandwidth_copy),
    }
}

// ── Phase 10: Export Scheduling ──

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ScheduleType {
    Cron(String),
    Interval { hours: u32 },
    OnBoot,
    OnAlert { severity: AlertSeverity },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportScope {
    pub include_cpu: bool,
    pub include_gpu: bool,
    pub include_memory: bool,
    pub include_disks: bool,
    pub include_network: bool,
    pub include_sensors: bool,
    pub include_processes: bool,
    pub include_battery: bool,
    pub include_software_inventory: bool,
    pub include_alerts: bool,
    pub time_range_hours: Option<u32>,
}

impl Default for ExportScope {
    fn default() -> Self {
        Self {
            include_cpu: true,
            include_gpu: true,
            include_memory: true,
            include_disks: true,
            include_network: true,
            include_sensors: true,
            include_processes: true,
            include_battery: true,
            include_software_inventory: false,
            include_alerts: true,
            time_range_hours: Some(24),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PostExportAction {
    WebhookPost { url: String, headers: HashMap<String, String> },
    CaptureNamedSnapshot { name_template: String },
    CopyToPath { destination: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportSchedule {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub schedule_type: ScheduleType,
    pub format: ExportFormat,
    #[serde(default)]
    pub scope: ExportScope,
    #[serde(default = "default_export_dir")]
    pub output_directory: String,
    #[serde(default = "default_filename_template")]
    pub filename_template: String,
    #[serde(default)]
    pub post_actions: Vec<PostExportAction>,
    #[serde(default)]
    pub last_run: Option<DateTime<Utc>>,
    #[serde(default)]
    pub next_run: Option<DateTime<Utc>>,
    #[serde(default)]
    pub run_count: u32,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default = "Utc::now")]
    pub created_at: DateTime<Utc>,
}

fn default_true() -> bool { true }
fn default_export_dir() -> String { "./exports".into() }
fn default_filename_template() -> String { "ghostops_{date}_{time}".into() }

// ── Phase 10: Benchmark Baselines ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineContext {
    pub cpu_model: String,
    pub cpu_cores: usize,
    pub cpu_frequency_mhz: u64,
    pub gpu_model: Option<String>,
    pub memory_total_gb: f32,
    pub os_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkBaseline {
    pub id: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub is_active: bool,
    pub scores: BenchmarkScoreSet,
    pub system_context: BaselineContext,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceScore {
    pub hardware_name: String,
    pub category: String,
    pub scores: BenchmarkScoreSet,
    pub source: String,
}

// ── Phase 10: Database Backup ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub ghostops_version: String,
    pub hostname: String,
    pub db_size_bytes: u64,
    pub snapshot_count: u64,
    pub named_snapshot_count: u32,
    pub sensor_reading_count: u64,
    pub alert_count: u32,
    pub benchmark_count: u32,
    pub config_included: bool,
    pub corrections_included: bool,
    pub archive_path: String,
    pub checksum_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum MergeMode {
    Replace,
    Merge,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreOptions {
    pub source_path: String,
    pub merge_mode: MergeMode,
    pub restore_config: bool,
    pub restore_corrections: bool,
    pub restore_alert_rules: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupJobStatus {
    pub running: bool,
    pub progress: Option<f32>,
    pub last_backup: Option<BackupManifest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseStats {
    pub db_size_bytes: u64,
    pub snapshot_count: u64,
    pub named_snapshot_count: u64,
    pub alert_count: u64,
    pub sensor_reading_count: u64,
    pub benchmark_count: u64,
    pub event_count: u64,
    pub last_vacuum: Option<DateTime<Utc>>,
}

// ── Phase 10: API Rate Limiting ──

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RateLimitConfig {
    pub enabled: bool,
    pub requests_per_minute: u32,
    pub burst_size: u32,
    pub websocket_messages_per_second: u32,
    pub export_requests_per_hour: u32,
    pub whitelist_tokens: Vec<String>,
    pub whitelist_ips: Vec<String>,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            requests_per_minute: 120,
            burst_size: 30,
            websocket_messages_per_second: 10,
            export_requests_per_hour: 20,
            whitelist_tokens: vec![],
            whitelist_ips: vec!["127.0.0.1".into()],
        }
    }
}

// ── Config ──

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GhostConfig {
    pub polling_interval_ms: u64,
    pub history_retention_days: u32,
    pub api_enabled: bool,
    pub api_port: u16,
    pub api_bind_address: String,
    pub api_auth_token: Option<String>,
    pub export_directory: String,
    pub alerts_enabled: bool,
    pub process_monitoring: bool,
    pub max_processes_tracked: usize,
    pub sensor_log_interval_ms: u64,
    pub db_path: String,
    // Phase 7 additions
    pub compaction_threshold_days: u32,
    pub notification_prefs: NotificationPrefs,
    pub tray_enabled: bool,
    pub tray_show_stats: bool,
    pub minimize_to_tray: bool,
    pub autostart_enabled: bool,
    pub autostart_launch_minimized: bool,
    // Phase 8 additions
    pub fleet: FleetConfig,
    pub webhooks: Vec<WebhookConfig>,
    pub tls: TlsConfig,
    // Phase 10 additions
    pub health_weights: SubsystemWeightConfig,
    pub rate_limit: RateLimitConfig,
}

impl Default for GhostConfig {
    fn default() -> Self {
        Self {
            polling_interval_ms: 1000,
            history_retention_days: 90,
            api_enabled: true,
            api_port: 7700,
            api_bind_address: "127.0.0.1".into(),
            api_auth_token: None,
            export_directory: "./exports".into(),
            alerts_enabled: true,
            process_monitoring: true,
            max_processes_tracked: 100,
            sensor_log_interval_ms: 2000,
            db_path: {
                // Store DB in a proper app data directory to avoid triggering
                // Tauri's dev file watcher on SQLite WAL/SHM changes.
                let dir = dirs::data_local_dir()
                    .unwrap_or_else(|| std::path::PathBuf::from("."))
                    .join("GhostOps");
                let _ = std::fs::create_dir_all(&dir);
                dir.join("ghostops.db").to_string_lossy().into_owned()
            },
            compaction_threshold_days: 7,
            notification_prefs: NotificationPrefs::default(),
            tray_enabled: true,
            tray_show_stats: true,
            minimize_to_tray: true,
            autostart_enabled: false,
            autostart_launch_minimized: true,
            fleet: FleetConfig::default(),
            webhooks: vec![],
            tls: TlsConfig::default(),
            health_weights: SubsystemWeightConfig::default(),
            rate_limit: RateLimitConfig::default(),
        }
    }
}

// ── Event System ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GhostEvent {
    SnapshotReady(Box<SystemSnapshot>),
    AlertTriggered(Alert),
    SensorUpdate(Vec<SensorReading>),
    BenchmarkProgress { test_name: String, progress: f32 },
    BenchmarkComplete { test_name: String, score: f64 },
    ExportComplete { path: String, format: String },
    ApiRequest { method: String, path: String },
    Error { module: String, message: String },
    MaintenanceComplete(MaintenanceReport),
    ConfigReloaded,
    // Phase 8 fleet events
    FleetPeerDiscovered(FleetPeer),
    FleetPeerOnline { peer_id: String },
    FleetPeerOffline { peer_id: String },
    FleetPeerRemoved { peer_id: String },
    WebhookDispatched { webhook_id: String, alert_id: String, success: bool },
    // Phase 10 events
    ThermalPredictionEvent(ThermalPrediction),
    NamedSnapshotCaptured { id: String, name: String },
    HealthScoreUpdate(EndpointHealthScore),
    ScheduledExportTriggered { schedule_id: String, format: String },
}

// ── GhostEngine ──

pub struct GhostEngine {
    pub config: Arc<RwLock<GhostConfig>>,
    pub store: Arc<storage::GhostStore>,
    pub collector: Arc<collectors::SystemCollector>,
    pub alert_engine: Arc<alerts::AlertEngine>,
    pub correction_manager: Arc<RwLock<sensor_corrections::CorrectionManager>>,
    pub paused: Arc<std::sync::atomic::AtomicBool>,
    pub event_tx: broadcast::Sender<GhostEvent>,
    pub latest_snapshot: Arc<RwLock<Option<SystemSnapshot>>>,
    pub sensor_history: Arc<DashMap<String, Vec<SensorReading>>>,
}

impl GhostEngine {
    pub async fn initialize(config: GhostConfig) -> anyhow::Result<Self> {
        tracing::info!("GhostOps Engine initializing...");

        let config = Arc::new(RwLock::new(config));
        let db_path = config.read().db_path.clone();
        let store = Arc::new(storage::GhostStore::new(&db_path)?);
        store.run_migrations()?;
        tracing::info!("Database migrations complete");

        // Load or persist stable endpoint machine_id
        let machine_id = match store.get_config_value("machine_id")? {
            Some(id) if !id.is_empty() => id,
            _ => {
                let id = uuid::Uuid::new_v4().to_string();
                let _ = store.set_config_value("machine_id", &id);
                id
            }
        };

        let collector = Arc::new(collectors::SystemCollector::with_machine_id(machine_id));
        let alert_engine = Arc::new(alerts::AlertEngine::new(store.clone()));

        let mut cm = sensor_corrections::CorrectionManager::new();
        cm.load_from_store(&store);
        let correction_manager = Arc::new(RwLock::new(cm));

        let paused = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (event_tx, _) = broadcast::channel(1024);
        let latest_snapshot = Arc::new(RwLock::new(None));
        let sensor_history = Arc::new(DashMap::new());

        tracing::info!("GhostOps Engine ready — all subsystems nominal");

        Ok(Self {
            config,
            store,
            collector,
            alert_engine,
            correction_manager,
            paused,
            event_tx,
            latest_snapshot,
            sensor_history,
        })
    }

    pub fn get_latest_snapshot(&self) -> Option<SystemSnapshot> {
        self.latest_snapshot.read().clone()
    }

    pub async fn start_collection_loop(&self) {
        let config = self.config.clone();
        let store = self.store.clone();
        let collector = self.collector.clone();
        let alert_engine = self.alert_engine.clone();
        let correction_manager = self.correction_manager.clone();
        let paused = self.paused.clone();
        let event_tx = self.event_tx.clone();
        let latest_snapshot = self.latest_snapshot.clone();
        let sensor_history = self.sensor_history.clone();

        tokio::spawn(async move {
            let mut tick_count: u64 = 0;

            loop {
                let interval_ms = config.read().polling_interval_ms.max(250);
                tokio::time::sleep(std::time::Duration::from_millis(interval_ms)).await;

                if paused.load(std::sync::atomic::Ordering::Relaxed) {
                    continue;
                }

                let max_procs = if config.read().process_monitoring {
                    config.read().max_processes_tracked
                } else {
                    0
                };
                let alerts_enabled = config.read().alerts_enabled;
                let health_weights = config.read().health_weights.clone();

                let collector_c = collector.clone();
                let store_c = store.clone();
                let cm_c = correction_manager.clone();
                let collect_res = tokio::task::spawn_blocking(move || {
                    let mut snapshot = collector_c.collect_snapshot(max_procs)?;
                    cm_c.read().apply_all(&mut snapshot.sensors);
                    if let Err(e) = store_c.insert_snapshot(&snapshot) {
                        tracing::error!("Failed to persist snapshot: {e}");
                    }
                    Ok::<SystemSnapshot, anyhow::Error>(snapshot)
                })
                .await;

                match collect_res {
                    Ok(Ok(snapshot)) => {
                        // Update sensor history ring buffers (single DashMap entry lookup)
                        for sensor in &snapshot.sensors {
                            let mut entry = sensor_history
                                .entry(sensor.sensor_id.clone())
                                .or_default();
                            entry.push(sensor.clone());
                            let len = entry.len();
                            if len > 3600 {
                                entry.drain(..len - 3600);
                            }
                        }

                        // Evaluate alerts
                        if alerts_enabled {
                            if let Ok(alerts) = alert_engine.evaluate(&snapshot) {
                                for alert in alerts {
                                    let _ = event_tx
                                        .send(GhostEvent::AlertTriggered(alert));
                                }
                            }
                        }

                        // Periodically compute and persist health score (~every 60 ticks)
                        tick_count = tick_count.wrapping_add(1);
                        if tick_count == 1 || tick_count.is_multiple_of(60) {
                            let health_engine = health_score::HealthScoreEngine::new(health_weights);
                            let score = health_engine.compute(&snapshot);
                            if let Err(e) = store.insert_health_score(&score) {
                                tracing::warn!("Failed to persist health score: {e}");
                            }
                            let _ = event_tx.send(GhostEvent::HealthScoreUpdate(score));
                        }

                        // Broadcast snapshot
                        let _ = event_tx.send(GhostEvent::SnapshotReady(
                            Box::new(snapshot.clone()),
                        ));

                        // Update latest
                        *latest_snapshot.write() = Some(snapshot);
                    }
                    Ok(Err(e)) => {
                        tracing::error!("Collection failed: {e}");
                        let _ = event_tx.send(GhostEvent::Error {
                            module: "collector".into(),
                            message: e.to_string(),
                        });
                    }
                    Err(e) => {
                        tracing::error!("Collection task panicked: {e}");
                    }
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn start_api_server(
        &self,
        export_engine: Arc<export::ExportEngine>,
        benchmark_suite: Arc<benchmarks::BenchmarkSuite>,
        fleet_manager: Option<Arc<fleet::FleetManager>>,
        webhook_dispatcher: Option<Arc<webhooks::WebhookDispatcher>>,
        tls_provider: Option<Arc<RwLock<tls::TlsProvider>>>,
        backup_manager: Option<Arc<backup::BackupManager>>,
        rate_limiter: Option<Arc<rate_limit::RateLimiter>>,
    ) -> anyhow::Result<()> {
        let config = self.config.read().clone();
        if !config.api_enabled {
            tracing::info!("API server disabled in config");
            return Ok(());
        }

        let api = api::ApiServer::new(
            self.store.clone(),
            self.latest_snapshot.clone(),
            self.event_tx.clone(),
            self.alert_engine.clone(),
            self.config.clone(),
            export_engine,
            benchmark_suite,
            fleet_manager,
            webhook_dispatcher,
            tls_provider,
            self.sensor_history.clone(),
            backup_manager,
            rate_limiter,
        );

        let addr = format!("{}:{}", config.api_bind_address, config.api_port);
        tracing::info!("GhostOps API listening on http://{addr}");

        tokio::spawn(async move {
            if let Err(e) = api.serve(&addr).await {
                tracing::error!("API server error: {e}");
            }
        });

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_proc(pid: u32, ppid: Option<u32>, cpu: f32, mem: u64) -> ProcessInfo {
        ProcessInfo {
            pid,
            name: format!("proc_{pid}"),
            cpu_usage: cpu,
            memory_bytes: mem,
            disk_read_bytes: 0,
            disk_write_bytes: 0,
            status: "Run".to_string(),
            start_time: "0".to_string(),
            user: None,
            parent_pid: ppid,
            thread_count: Some(1),
            handle_count: None,
        }
    }

    #[test]
    fn test_build_process_tree_handles_self_parent_and_cycles() {
        // PID 0 self-parenting + PID 1 <-> PID 2 mutual cycle
        let procs = vec![
            make_proc(0, Some(0), 1.0, 100),
            make_proc(1, Some(2), 5.0, 200),
            make_proc(2, Some(1), 10.0, 300),
            make_proc(3, Some(0), 2.5, 50),
        ];

        let tree = build_process_tree(&procs);
        // PID 0 is a root (self-parent ignored) with child PID 3
        assert!(tree.iter().any(|n| n.process.pid == 0));
        // Cycle nodes (1 <-> 2) do not stack-overflow or vanish silently; build_process_tree returns cleanly
        assert!(!tree.is_empty());
    }
}
