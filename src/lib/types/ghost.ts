// Endpoint Identity
export interface EndpointIdentity {
  hostname: string;
  os_name: string;
  os_version: string;
  os_arch: string;
  kernel_version: string;
  machine_id: string;
  boot_time: string;
  local_ip: string;
  domain: string | null;
}

// CPU
export interface CpuInfo {
  model_name: string;
  vendor: string;
  physical_cores: number;
  logical_cores: number;
  base_frequency_mhz: number;
  architecture: string;
  cache_l1: number | null;
  cache_l2: number | null;
  cache_l3: number | null;
  instruction_sets: string[];
  microcode_version: string | null;
}

export interface CpuMetrics {
  timestamp: string;
  global_usage_percent: number;
  per_core_usage: number[];
  per_core_frequency_mhz: number[];
  temperature_celsius: number | null;
  per_core_temperature: number[];
  voltage: number | null;
  power_draw_watts: number | null;
  throttle_detected: boolean;
}

// GPU
export interface GpuInfo {
  name: string;
  vendor: string;
  driver_version: string;
  vram_total_mb: number;
  pcie_gen: number | null;
  pcie_width: number | null;
  cuda_cores: number | null;
  compute_capability: string | null;
}

export interface GpuMetrics {
  timestamp: string;
  gpu_usage_percent: number;
  vram_used_mb: number;
  vram_total_mb: number;
  temperature_celsius: number;
  fan_speed_percent: number | null;
  power_draw_watts: number | null;
  power_limit_watts: number | null;
  clock_core_mhz: number;
  clock_memory_mhz: number;
  encoder_usage_percent: number | null;
  decoder_usage_percent: number | null;
  pcie_throughput_tx_kbps: number | null;
  pcie_throughput_rx_kbps: number | null;
}

// Memory
export interface MemoryMetrics {
  timestamp: string;
  total_bytes: number;
  used_bytes: number;
  available_bytes: number;
  swap_total_bytes: number;
  swap_used_bytes: number;
  usage_percent: number;
  swap_usage_percent: number;
  page_faults_per_sec: number | null;
  commit_charge_bytes: number | null;
  commit_limit_bytes: number | null;
}

// Disk
export type DiskType = 'SSD' | 'HDD' | 'NVMe' | 'Unknown';
export type SmartStatus = 'Healthy' | 'Warning' | 'Critical' | 'Unknown';

export interface DiskInfo {
  name: string;
  mount_point: string;
  file_system: string;
  disk_type: DiskType;
  total_bytes: number;
  available_bytes: number;
  is_removable: boolean;
  serial_number: string | null;
  model: string | null;
}

export interface DiskMetrics {
  timestamp: string;
  disk_name: string;
  read_bytes_per_sec: number;
  write_bytes_per_sec: number;
  iops_read: number;
  iops_write: number;
  latency_read_ms: number | null;
  latency_write_ms: number | null;
  queue_depth: number | null;
  usage_percent: number;
  temperature_celsius: number | null;
  smart_status: SmartStatus | null;
}

// Network
export interface NetworkInterface {
  name: string;
  mac_address: string;
  ip_addresses: string[];
  speed_mbps: number | null;
  interface_type: string;
  is_up: boolean;
}

export interface NetworkMetrics {
  timestamp: string;
  interface_name: string;
  bytes_sent: number;
  bytes_received: number;
  packets_sent: number;
  packets_received: number;
  errors_in: number;
  errors_out: number;
  bandwidth_usage_percent: number | null;
}

// Sensors
export type SensorCategory = 'Temperature' | 'Voltage' | 'FanSpeed' | 'Power' | 'Clock' | 'Utilization' | 'Current' | 'Frequency';
export type SensorStatus = 'Normal' | 'Warning' | 'Critical' | 'Unknown';

export interface SensorReading {
  timestamp: string;
  sensor_id: string;
  label: string;
  category: SensorCategory;
  value: number;
  unit: string;
  min_value: number | null;
  max_value: number | null;
  critical_threshold: number | null;
  status: SensorStatus;
}

// Processes
export interface ProcessInfo {
  pid: number;
  name: string;
  cpu_usage: number;
  memory_bytes: number;
  disk_read_bytes: number;
  disk_write_bytes: number;
  status: string;
  start_time: string;
  user: string | null;
  parent_pid: number | null;
  thread_count: number | null;
  handle_count: number | null;
}

// Motherboard
export interface MotherboardInfo {
  manufacturer: string;
  model: string;
  bios_vendor: string;
  bios_version: string;
  bios_date: string | null;
  chipset: string | null;
  serial_number: string | null;
}

// Battery
export interface BatteryInfo {
  state: string;
  charge_percent: number;
  voltage: number | null;
  temperature_celsius: number | null;
  time_to_empty_mins: number | null;
  time_to_full_mins: number | null;
  cycle_count: number | null;
  health_percent: number | null;
  technology: string;
  design_capacity_wh: number | null;
  full_charge_capacity_wh: number | null;
}

// Unified Snapshot
export interface SystemSnapshot {
  timestamp: string;
  identity: EndpointIdentity;
  cpu_info: CpuInfo;
  cpu_metrics: CpuMetrics;
  gpu_info: GpuInfo[];
  gpu_metrics: GpuMetrics[];
  memory: MemoryMetrics;
  disks: DiskInfo[];
  disk_metrics: DiskMetrics[];
  networks: NetworkInterface[];
  network_metrics: NetworkMetrics[];
  sensors: SensorReading[];
  processes: ProcessInfo[];
  motherboard: MotherboardInfo | null;
  battery: BatteryInfo | null;
}

// Alerts
export type AlertSeverity = 'Info' | 'Warning' | 'Critical' | 'Emergency';

export interface AlertRule {
  id: string;
  name: string;
  sensor_category: string;
  condition: string;
  threshold: number;
  severity: AlertSeverity;
  enabled: boolean;
  cooldown_secs: number;
}

export interface Alert {
  id: string;
  rule_id: string;
  rule_name: string;
  severity: AlertSeverity;
  category?: string;
  title?: string;
  message: string;
  sensor_id?: string | null;
  value: number | null;
  threshold: number | null;
  timestamp: string;
  acknowledged: boolean;
}

// API Status
export interface ApiStatus {
  enabled: boolean;
  port: number;
  address: string;
  authenticated: boolean;
}

// Benchmark Results
export interface BenchmarkResult {
  test_name: string;
  score: number;
  unit: string;
  duration_secs: number;
  details: Record<string, number>;
  timestamp: string;
}

// Config
export interface TlsConfig {
  enabled: boolean;
  cert_path: string | null;
  key_path: string | null;
  auto_generate: boolean;
  san_entries: string[];
  validity_days: number;
  mtls_enabled: boolean;
  mtls_ca_path: string | null;
}

export interface GhostConfig {
  polling_interval_ms: number;
  history_retention_days: number;
  api_enabled: boolean;
  api_port: number;
  api_bind_address: string;
  api_auth_token: string | null;
  export_directory: string;
  alerts_enabled: boolean;
  process_monitoring: boolean;
  max_processes_tracked: number;
  sensor_log_interval_ms: number;
  // Phase 7 additions
  compaction_threshold_days: number;
  notification_prefs: NotificationPrefs;
  tray_enabled: boolean;
  tray_show_stats: boolean;
  minimize_to_tray: boolean;
  autostart_enabled: boolean;
  autostart_launch_minimized: boolean;
  db_path: string;
  fleet: FleetConfig;
  webhooks: WebhookConfig[];
  tls: TlsConfig;
  health_weights?: SubsystemWeightConfig;
  rate_limit?: RateLimitConfig;
}

// Export Record
export interface ExportRecord {
  id: string;
  format: string;
  title: string;
  file_path: string;
  file_size_bytes: number;
  record_count: number;
  timestamp: string;
}

// Database Stats
export interface DbStats {
  file_size_bytes: number;
  snapshot_count: number;
  sensor_reading_count: number;
  alert_count: number;
  benchmark_count: number;
  oldest_record: string | null;
  newest_record: string | null;
}

// Process Tree (Phase 7)
export interface ProcessNode {
  process: ProcessInfo;
  children: ProcessNode[];
  aggregate_cpu: number;
  aggregate_memory: number;
  depth: number;
}

// Notification Preferences (Phase 7)
export interface NotificationPrefs {
  enabled: boolean;
  min_severity: AlertSeverity;
  sound_enabled: boolean;
  dnd_start_hour: number | null;
  dnd_end_hour: number | null;
}

// Maintenance Report (Phase 7)
export interface MaintenanceReport {
  timestamp: string;
  records_purged: number;
  snapshots_compacted: number;
  db_size_before_bytes: number;
  db_size_after_bytes: number;
  space_reclaimed_bytes: number;
  duration_ms: number;
}

// Sensor Panel Layout
export interface SensorPanelWidget {
  sensor_id: string;
  position: { row: number; col: number };
  size: 'sm' | 'md' | 'lg';
  chart_type: 'value' | 'gauge' | 'sparkline';
}

export interface SensorPanelLayout {
  name: string;
  columns: number;
  widgets: SensorPanelWidget[];
}

// Phase 8: Fleet Types

export type DiscoveryMethod = 'Mdns' | 'Manual' | 'Import';
export type PeerStatus =
  | 'Online'
  | 'Offline'
  | 'Discovered'
  | 'Connecting'
  | 'AuthFailed'
  | { Error: string };
export type EndpointHealth = 'Healthy' | 'Warning' | 'Critical' | 'Unknown';
export type WebhookType = 'Slack' | 'Discord' | 'PagerDuty' | 'MsTeams' | 'GenericHttp';

export interface FleetPeer {
  peer_id: string;
  hostname: string;
  address: string;
  auth_required: boolean;
  auth_token: string | null;
  discovery_method: DiscoveryMethod;
  status: PeerStatus;
  last_seen: string | null;
  latency_ms: number | null;
  version: string | null;
  os_info: string | null;
  use_tls: boolean;
  enabled: boolean;
  added_at: string;
}

export interface EndpointSummary {
  peer_id: string;
  hostname: string;
  os_info: string;
  status: PeerStatus;
  latency_ms: number | null;
  cpu_usage_percent: number | null;
  cpu_temp_celsius: number | null;
  gpu_usage_percent: number | null;
  gpu_temp_celsius: number | null;
  memory_usage_percent: number | null;
  disk_usage_percent: number | null;
  active_alerts: number;
  health: EndpointHealth;
  last_updated: string | null;
}

export interface FleetSnapshot {
  timestamp: string;
  total_peers: number;
  online_peers: number;
  endpoints: EndpointSummary[];
  fleet_alerts: FleetAlert[];
}

export interface FleetAlert {
  alert: Alert;
  source_peer_id: string;
  source_hostname: string;
}

export interface WebhookConfig {
  id: string;
  name: string;
  url: string;
  webhook_type: WebhookType;
  enabled: boolean;
  secret: string | null;
  headers: [string, string][];
  min_severity: AlertSeverity;
  cooldown_seconds: number;
  last_fired: string | null;
  include_snapshot: boolean;
  max_retries: number;
  retry_delay_ms: number;
}

export interface FleetConfig {
  enabled: boolean;
  mdns_enabled: boolean;
  mdns_service_type: string;
  health_check_interval_secs: number;
  request_timeout_ms: number;
  max_concurrent_connections: number;
  peer_offline_threshold_secs: number;
  static_peers: StaticPeerEntry[];
}

export interface StaticPeerEntry {
  address: string;
  auth_token: string | null;
  use_tls: boolean;
}

export interface WebhookLogEntry {
  id: number;
  webhook_id: string;
  alert_id: string;
  timestamp: string;
  status_code: number | null;
  success: boolean;
  error_message: string | null;
  attempts: number;
  payload_size: number | null;
}

export interface TlsStatus {
  enabled: boolean;
  auto_generate: boolean;
  cert_path: string | null;
  key_path: string | null;
  san_entries: string[];
  validity_days: number;
  mtls_enabled: boolean;
  cert_expiry: string | null;
  needs_renewal: boolean;
}

// ── Phase 10: Named Snapshots ──

export interface NamedSnapshot {
  id: string;
  name: string;
  description: string | null;
  tags: string[];
  created_at: string;
  created_by: string;
  telemetry: SystemSnapshot;
  installed_software: InstalledProgram[];
  loaded_drivers: DriverInfo[];
  startup_entries: StartupEntry[];
  system_services: ServiceInfo[];
  usb_devices: UsbDevice[];
  display_monitors: MonitorInfo[];
  audio_endpoints: AudioEndpoint[];
  environment_variables: EnvVar[];
  recent_system_events: SystemEvent[];
  benchmark_scores: BenchmarkScoreSet | null;
  health_score: EndpointHealthScore;
}

export interface NamedSnapshotSummary {
  id: string;
  name: string;
  description: string | null;
  tags: string[];
  created_at: string;
  created_by: string;
  health_score: number;
  software_count: number;
  driver_count: number;
  service_count: number;
}

export type ChangeType = 'Added' | 'Removed' | 'Modified';

export interface HardwareChange {
  category: string;
  field: string;
  previous_value: string;
  current_value: string;
  change_type: ChangeType;
}

export interface SoftwareUpdate {
  name: string;
  old_version: string;
  new_version: string;
}

export interface SoftwareChangeset {
  added: InstalledProgram[];
  removed: InstalledProgram[];
  updated: SoftwareUpdate[];
}

export interface DriverChange {
  name: string;
  field: string;
  previous_value: string;
  current_value: string;
  change_type: ChangeType;
}

export interface ServiceChange {
  name: string;
  field: string;
  previous_value: string;
  current_value: string;
  change_type: ChangeType;
}

export interface MetricDeltaSummary {
  cpu_usage_delta: number;
  cpu_temp_delta: number;
  gpu_usage_delta: number;
  gpu_temp_delta: number;
  memory_usage_delta: number;
  disk_usage_deltas: [string, number][];
  benchmark_score_deltas: BenchmarkDeltaSet | null;
}

export interface SnapshotComparison {
  snapshot_a: string;
  snapshot_b: string;
  timestamp_a: string;
  timestamp_b: string;
  hardware_changes: HardwareChange[];
  software_changes: SoftwareChangeset;
  driver_changes: DriverChange[];
  service_changes: ServiceChange[];
  metric_deltas: MetricDeltaSummary;
  health_delta: number;
}

// ── Phase 10: Health Score ──

export type HealthGrade = 'A' | 'B' | 'C' | 'D' | 'F';

export interface SubsystemScore {
  score: number;
  weight: number;
  status: SensorStatus;
  primary_metric: string;
  primary_value: number;
}

export interface SubsystemHealthMap {
  cpu: SubsystemScore;
  gpu: SubsystemScore;
  memory: SubsystemScore;
  storage: SubsystemScore;
  network: SubsystemScore;
  thermal: SubsystemScore;
  battery: SubsystemScore | null;
}

export interface HealthFactor {
  subsystem: string;
  issue: string;
  impact: number;
  severity: AlertSeverity;
}

export interface EndpointHealthScore {
  overall: number;
  grade: HealthGrade;
  subsystems: SubsystemHealthMap;
  factors: HealthFactor[];
  timestamp: string;
}

export interface SubsystemWeightConfig {
  cpu: number;
  gpu: number;
  memory: number;
  storage: number;
  network: number;
  thermal: number;
  battery: number;
}

// ── Phase 10: Software & Driver Inventory ──

export interface InstalledProgram {
  name: string;
  version: string;
  publisher: string | null;
  install_date: string | null;
  install_location: string | null;
  uninstall_string: string | null;
  size_bytes: number | null;
  architecture: string | null;
  source: string;
}

export interface DriverInfo {
  name: string;
  provider: string;
  version: string;
  date: string | null;
  device_class: string;
  device_name: string;
  inf_path: string | null;
  is_signed: boolean;
  signer: string | null;
}

export interface StartupEntry {
  name: string;
  command: string;
  location: string;
  enabled: boolean;
  publisher: string | null;
}

export interface ServiceInfo {
  name: string;
  display_name: string;
  status: string;
  start_type: string;
  executable_path: string | null;
  account: string | null;
  pid: number | null;
  memory_bytes: number | null;
}

// ── Phase 10: USB & Peripheral Devices ──

export interface UsbDevice {
  vendor_id: string;
  product_id: string;
  manufacturer: string | null;
  product_name: string | null;
  serial_number: string | null;
  device_class: string;
  speed: string | null;
  bus_number: number | null;
  port_number: number | null;
  power_draw_ma: number | null;
}

export interface MonitorInfo {
  name: string;
  manufacturer: string | null;
  serial_number: string | null;
  resolution_width: number;
  resolution_height: number;
  refresh_rate_hz: number;
  connection_type: string;
  hdr_support: boolean;
  bit_depth: number | null;
  color_space: string | null;
  physical_size_inches: number | null;
  is_primary: boolean;
}

export interface AudioEndpoint {
  name: string;
  device_type: string;
  driver: string | null;
  sample_rate: number | null;
  bit_depth: number | null;
  channels: number | null;
  is_default: boolean;
  is_active: boolean;
}

export interface EnvVar {
  key: string;
  value: string;
}

// ── Phase 10: System Events ──

export type EventLevel = 'Critical' | 'Error' | 'Warning' | 'Information';

export interface SystemEvent {
  timestamp: string;
  source: string;
  event_id: number | null;
  level: EventLevel;
  category: string;
  message: string;
  provider: string | null;
}

export interface EventSummary {
  critical_count: number;
  error_count: number;
  warning_count: number;
  info_count: number;
  since: string;
}

// ── Phase 10: Thermal Prediction ──

export type TrendDirection = 'Rising' | 'Stable' | 'Falling';

export interface ThermalPrediction {
  sensor_id: string;
  sensor_label: string;
  current_value: number;
  trend_slope: number;
  trend_direction: TrendDirection;
  r_squared: number;
  warning_eta_minutes: number | null;
  critical_eta_minutes: number | null;
  prediction_window_minutes: number;
  predicted_value_10m: number | null;
  predicted_value_30m: number | null;
}

// ── Phase 10: Sensor Correction ──

export interface SensorCorrection {
  sensor_id: string;
  offset: number;
  scale_factor: number | null;
  label_override: string | null;
  notes: string | null;
  created_at: string;
}

// ── Phase 10: Export Scheduling ──

export type ScheduleType =
  | { Cron: string }
  | { Interval: { hours: number } }
  | 'OnBoot'
  | { OnAlert: { severity: AlertSeverity } };

export interface ExportScope {
  include_cpu: boolean;
  include_gpu: boolean;
  include_memory: boolean;
  include_disks: boolean;
  include_network: boolean;
  include_sensors: boolean;
  include_processes: boolean;
  include_battery: boolean;
  include_software_inventory: boolean;
  include_alerts: boolean;
  time_range_hours: number | null;
}

export type PostExportAction =
  | { WebhookPost: { url: string; headers: Record<string, string> } }
  | { CaptureNamedSnapshot: { name_template: string } }
  | { CopyToPath: { destination: string } };

export interface ExportSchedule {
  id: string;
  name: string;
  enabled: boolean;
  schedule_type: ScheduleType;
  format: string;
  scope: ExportScope;
  output_directory: string;
  filename_template: string;
  post_actions: PostExportAction[];
  last_run: string | null;
  next_run: string | null;
  run_count: number;
  last_error: string | null;
  created_at: string;
}

// ── Phase 10: Benchmark Baselines ──

export interface BenchmarkScoreSet {
  cpu_integer: number | null;
  cpu_float: number | null;
  memory_bandwidth_write: number | null;
  memory_bandwidth_read: number | null;
  memory_bandwidth_copy: number | null;
  stability_passed: boolean | null;
  stability_peak_temp: number | null;
  stability_throttle_events: number | null;
}

export interface BenchmarkDeltaSet {
  cpu_integer_delta_percent: number | null;
  cpu_float_delta_percent: number | null;
  memory_write_delta_percent: number | null;
  memory_read_delta_percent: number | null;
  memory_copy_delta_percent: number | null;
}

export interface BaselineContext {
  cpu_model: string;
  cpu_cores: number;
  cpu_frequency_mhz: number;
  gpu_model: string | null;
  memory_total_gb: number;
  os_version: string;
}

export interface BenchmarkBaseline {
  id: string;
  name: string;
  created_at: string;
  is_active: boolean;
  scores: BenchmarkScoreSet;
  system_context: BaselineContext;
}

export interface ReferenceScore {
  hardware_name: string;
  category: string;
  scores: BenchmarkScoreSet;
  source: string;
}

// ── Phase 10: Database Backup ──

export interface BackupManifest {
  id: string;
  created_at: string;
  ghostops_version: string;
  hostname: string;
  db_size_bytes: number;
  snapshot_count: number;
  named_snapshot_count: number;
  sensor_reading_count: number;
  alert_count: number;
  benchmark_count: number;
  config_included: boolean;
  corrections_included: boolean;
  archive_path: string;
  checksum_sha256: string;
}

export type MergeMode = 'Replace' | 'Merge';

export interface RestoreOptions {
  source_path: string;
  merge_mode: MergeMode;
  restore_config: boolean;
  restore_corrections: boolean;
  restore_alert_rules: boolean;
}

export interface BackupJobStatus {
  running: boolean;
  progress: number | null;
  last_backup: BackupManifest | null;
}

export interface DatabaseStats {
  db_size_bytes: number;
  snapshot_count: number;
  named_snapshot_count: number;
  alert_count: number;
  sensor_reading_count: number;
  benchmark_count: number;
  event_count: number;
  last_vacuum: string | null;
}

// ── Phase 10: API Rate Limiting ──

export interface RateLimitConfig {
  enabled: boolean;
  requests_per_minute: number;
  burst_size: number;
  websocket_messages_per_second: number;
  export_requests_per_hour: number;
  whitelist_tokens: string[];
  whitelist_ips: string[];
}

// UI Helpers
export type NavRoute =
  | 'dashboard' | 'hardware' | 'cpu' | 'gpu' | 'memory' | 'storage'
  | 'network' | 'sensors' | 'processes' | 'software' | 'security'
  | 'benchmarks' | 'profiler' | 'snapshots' | 'reports' | 'alerts' | 'api' | 'settings' | 'fleet';

export interface NavItem {
  route: NavRoute;
  label: string;
  icon: string;
  group: 'monitoring' | 'system' | 'tools';
  shortcut?: string;
}

export interface TimeWindow {
  label: string;
  hours: number;
}

export const TIME_WINDOWS: TimeWindow[] = [
  { label: '1H', hours: 1 },
  { label: '6H', hours: 6 },
  { label: '24H', hours: 24 },
  { label: '7D', hours: 168 },
  { label: '30D', hours: 720 },
];

// ── Live OS Security Posture ──

export interface FirewallPosture {
  domain_enabled: boolean | null;
  private_enabled: boolean | null;
  public_enabled: boolean | null;
  inbound_rules: number | null;
  outbound_rules: number | null;
  provider: string;
  status_label: string;
}

export interface AntivirusPosture {
  products: string[];
  primary_product: string;
  real_time_protection: boolean | null;
  definition_version: string | null;
  last_updated: string | null;
  last_scan: string | null;
  threats_detected: number | null;
  status_label: string;
}

export interface DriveEncryptionStatus {
  drive: string;
  method: string;
  status: string;
  protection: string;
  percentage: number | null;
}

export interface ListeningPort {
  port: number;
  protocol: string;
  process_name: string;
  pid: number;
  bind_address: string;
  service: string;
  flagged: boolean;
  flag_reason: string | null;
}

export interface UserAccountPosture {
  name: string;
  account_type: string;
  enabled: boolean;
  last_logon: string | null;
  password_age_days: number | null;
  password_required: boolean | null;
}

export interface SecurityRecommendation {
  severity: string;
  category: string;
  title: string;
  recommendation: string;
  impact: string;
}

export interface SecurityPosture {
  timestamp: string;
  score: number;
  grade: string;
  platform: string;
  elevated: boolean;
  firewall: FirewallPosture;
  antivirus: AntivirusPosture;
  encryption: DriveEncryptionStatus[];
  listening_ports: ListeningPort[];
  user_accounts: UserAccountPosture[];
  recommendations: SecurityRecommendation[];
}
