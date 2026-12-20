pub mod gpu_abstraction;
pub mod amd_gpu;
pub mod wmi_collector;
pub mod linux_sensors;

use crate::*;
use crate::collectors::gpu_abstraction::GpuBackend;
use chrono::{DateTime, Utc};
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
use raw_cpuid::CpuId;
use std::collections::HashMap;
use std::sync::Mutex;
use sysinfo::{Components, CpuRefreshKind, Disks, Networks, System};

#[cfg(feature = "nvidia-gpu")]
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
#[cfg(feature = "nvidia-gpu")]
use nvml_wrapper::Nvml;

use battery::Manager as BatteryManager;

// ── NVIDIA GpuBackend Implementation ──

#[cfg(feature = "nvidia-gpu")]
pub struct NvidiaGpuCollector {
    nvml: Nvml,
}

#[cfg(feature = "nvidia-gpu")]
impl NvidiaGpuCollector {
    pub fn new() -> anyhow::Result<Self> {
        let nvml = Nvml::init()?;
        Ok(Self { nvml })
    }
}

#[cfg(feature = "nvidia-gpu")]
impl GpuBackend for NvidiaGpuCollector {
    fn vendor(&self) -> &str { "NVIDIA" }

    fn available(&self) -> bool {
        self.nvml.device_count().unwrap_or(0) > 0
    }

    fn enumerate(&self) -> anyhow::Result<Vec<GpuInfo>> {
        let device_count = self.nvml.device_count().unwrap_or(0);
        let mut gpu_infos = Vec::new();

        for idx in 0..device_count {
            let device = match self.nvml.device_by_index(idx) {
                Ok(d) => d,
                Err(_) => continue,
            };

            let name = device.name().unwrap_or_else(|_| "Unknown GPU".into());
            let driver_version = self.nvml
                .sys_driver_version()
                .unwrap_or_else(|_| "Unknown".into());

            let memory_info = device.memory_info().ok();
            let vram_total_mb = memory_info
                .as_ref()
                .map(|m| m.total / (1024 * 1024))
                .unwrap_or(0);

            let pcie_gen = device.current_pcie_link_gen().ok();
            let pcie_width = device.current_pcie_link_width().ok();
            let cuda_cores = device.num_cores().ok();

            let compute_cap = device
                .cuda_compute_capability()
                .ok()
                .map(|cc| format!("{}.{}", cc.major, cc.minor));

            gpu_infos.push(GpuInfo {
                name,
                vendor: "NVIDIA".to_string(),
                driver_version,
                vram_total_mb,
                pcie_gen,
                pcie_width,
                cuda_cores,
                compute_capability: compute_cap,
            });
        }

        Ok(gpu_infos)
    }

    fn collect_metrics(&self, timestamp: DateTime<Utc>) -> anyhow::Result<Vec<GpuMetrics>> {
        let device_count = self.nvml.device_count().unwrap_or(0);
        let mut gpu_metrics = Vec::new();

        for idx in 0..device_count {
            let device = match self.nvml.device_by_index(idx) {
                Ok(d) => d,
                Err(_) => continue,
            };

            let memory_info = device.memory_info().ok();
            let vram_used_mb = memory_info.as_ref().map(|m| m.used / (1024 * 1024)).unwrap_or(0);
            let vram_total_mb = memory_info.as_ref().map(|m| m.total / (1024 * 1024)).unwrap_or(0);

            let utilization = device.utilization_rates().ok();
            let gpu_usage = utilization.as_ref().map(|u| u.gpu as f32).unwrap_or(0.0);

            let temp = device
                .temperature(TemperatureSensor::Gpu)
                .ok()
                .map(|t| t as f32)
                .unwrap_or(0.0);

            let fan_speed = device.fan_speed(0).ok();
            let power_draw = device.power_usage().ok().map(|p| p as f32 / 1000.0);
            let power_limit = device.enforced_power_limit().ok().map(|p| p as f32 / 1000.0);

            let clock_core = device.clock_info(Clock::Graphics).unwrap_or(0);
            let clock_mem = device.clock_info(Clock::Memory).unwrap_or(0);

            let encoder_usage = device.encoder_utilization().ok().map(|e| e.utilization);
            let decoder_usage = device.decoder_utilization().ok().map(|d| d.utilization);

            let pcie_tx = device.pcie_throughput(
                nvml_wrapper::enum_wrappers::device::PcieUtilCounter::Send,
            ).ok().map(|v| v as u64);
            let pcie_rx = device.pcie_throughput(
                nvml_wrapper::enum_wrappers::device::PcieUtilCounter::Receive,
            ).ok().map(|v| v as u64);

            gpu_metrics.push(GpuMetrics {
                timestamp,
                gpu_usage_percent: gpu_usage,
                vram_used_mb,
                vram_total_mb,
                temperature_celsius: temp,
                fan_speed_percent: fan_speed,
                power_draw_watts: power_draw,
                power_limit_watts: power_limit,
                clock_core_mhz: clock_core,
                clock_memory_mhz: clock_mem,
                encoder_usage_percent: encoder_usage,
                decoder_usage_percent: decoder_usage,
                pcie_throughput_tx_kbps: pcie_tx,
                pcie_throughput_rx_kbps: pcie_rx,
            });
        }

        Ok(gpu_metrics)
    }
}

// ── SystemCollector ──

// SAFETY: All non-Send/Sync fields (sysinfo types and battery::Manager with raw pointers)
// are protected by Mutex, ensuring exclusive access. The GpuBackend trait requires Send + Sync.
unsafe impl Send for SystemCollector {}
unsafe impl Sync for SystemCollector {}

type PreviousNetMap = HashMap<String, (u64, u64, DateTime<Utc>)>;

pub struct SystemCollector {
    system: Mutex<System>,
    components: Mutex<Components>,
    disks: Mutex<Disks>,
    #[cfg(all(target_os = "windows", feature = "windows-wmi"))]
    disk_activity: wmi_collector::disk::Sampler,
    networks: Mutex<Networks>,
    cached_identity: EndpointIdentity,
    cached_cpu_info: CpuInfo,
    cached_gpu_info: Vec<GpuInfo>,
    cached_motherboard: Option<MotherboardInfo>,
    battery_manager: Mutex<Option<BatteryManager>>,
    // Phase 7: GPU backend abstraction
    gpu_backends: Vec<Box<dyn GpuBackend>>,
    // Phase 7: Network bandwidth delta state
    previous_net: Mutex<PreviousNetMap>,
    // Phase 7: Linux extended sensor collector
    linux_sensors: linux_sensors::LinuxSensorCollector,
}

impl Default for SystemCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemCollector {
    pub fn new() -> Self {
        Self::with_machine_id(uuid::Uuid::new_v4().to_string())
    }

    pub fn with_machine_id(machine_id: String) -> Self {
        let mut sys = System::new_all();
        sys.refresh_all();

        let components = Components::new_with_refreshed_list();
        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();

        let mut cached_identity = Self::collect_identity_inner(&sys, machine_id);
        let cached_cpu_info = Self::collect_cpu_info_inner(&sys);

        // Phase 7: Initialize GPU backends via trait
        let mut gpu_backends: Vec<Box<dyn GpuBackend>> = Vec::new();

        #[cfg(feature = "nvidia-gpu")]
        {
            match NvidiaGpuCollector::new() {
                Ok(nvidia) => {
                    if nvidia.available() {
                        tracing::info!("NVIDIA GPU backend initialized ({} GPUs)", nvidia.enumerate().map(|g| g.len()).unwrap_or(0));
                        gpu_backends.push(Box::new(nvidia));
                    }
                }
                Err(e) => tracing::debug!("NVIDIA GPU backend unavailable: {e}"),
            }
        }

        #[cfg(feature = "amd-gpu")]
        {
            match amd_gpu::AmdGpuCollector::new() {
                Ok(amd) => {
                    if amd.available() {
                        tracing::info!("AMD GPU backend initialized");
                        gpu_backends.push(Box::new(amd));
                    }
                }
                Err(e) => tracing::debug!("AMD GPU backend unavailable: {e}"),
            }
        }

        // Collect cached GPU info from all backends
        let mut cached_gpu_info = Vec::new();
        for backend in &gpu_backends {
            if let Ok(infos) = backend.enumerate() {
                cached_gpu_info.extend(infos);
            }
        }

        // Collect static WMI info once on the init thread, then drop WMIConnection
        // so COM apartment-bound pointers are never accessed across worker threads.
        let mut cached_motherboard = None;
        if let Ok(wmi) = wmi_collector::WmiCollector::new() {
            cached_motherboard = wmi.collect_motherboard();
            if cached_identity.domain.is_none() {
                cached_identity.domain = wmi.collect_domain();
            }
            for wmi_gpu in wmi.collect_gpus() {
                let already_found = cached_gpu_info.iter().any(|existing| {
                    existing.name.to_lowercase().contains(&wmi_gpu.name.to_lowercase())
                        || wmi_gpu.name.to_lowercase().contains(&existing.name.to_lowercase())
                });
                if !already_found {
                    tracing::info!("WMI discovered additional GPU: {}", wmi_gpu.name);
                    cached_gpu_info.push(wmi_gpu);
                }
            }
        }

        let battery_manager = Mutex::new(BatteryManager::new().ok());
        let linux_sensors = linux_sensors::LinuxSensorCollector::new();

        Self {
            system: Mutex::new(sys),
            components: Mutex::new(components),
            disks: Mutex::new(disks),
            #[cfg(all(target_os = "windows", feature = "windows-wmi"))]
            disk_activity: wmi_collector::disk::Sampler::new(),
            networks: Mutex::new(networks),
            cached_identity,
            cached_cpu_info,
            cached_gpu_info,
            cached_motherboard,
            battery_manager,
            gpu_backends,
            previous_net: Mutex::new(HashMap::new()),
            linux_sensors,
        }
    }

    pub fn machine_id(&self) -> &str {
        &self.cached_identity.machine_id
    }

    // ── Snapshot Collection ──

    pub fn collect_snapshot(&self, max_processes: usize) -> anyhow::Result<SystemSnapshot> {
        let now = Utc::now();

        // ── Refresh system state ──
        let mut sys = self.system.lock().map_err(|e| anyhow::anyhow!("system lock: {e}"))?;
        sys.refresh_cpu_specifics(CpuRefreshKind::everything());
        sys.refresh_memory();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

        let mut components = self
            .components
            .lock()
            .map_err(|e| anyhow::anyhow!("components lock: {e}"))?;
        components.refresh_list();

        let mut disks = self
            .disks
            .lock()
            .map_err(|e| anyhow::anyhow!("disks lock: {e}"))?;
        disks.refresh_list();

        let mut networks = self
            .networks
            .lock()
            .map_err(|e| anyhow::anyhow!("networks lock: {e}"))?;
        networks.refresh_list();

        // ── CPU Metrics ──
        let global_usage = sys.global_cpu_usage();
        let per_core_usage: Vec<f32> = sys.cpus().iter().map(|c| c.cpu_usage()).collect();
        let per_core_freq: Vec<u64> = sys.cpus().iter().map(|c| c.frequency()).collect();

        let mut cpu_temps: Vec<f32> = Vec::new();
        for comp in components.iter() {
            let label = comp.label().to_lowercase();
            if label.contains("cpu") || label.contains("core") || label.contains("package") {
                let temp = comp.temperature();
                if temp.is_finite() {
                    cpu_temps.push(temp);
                }
            }
        }

        let avg_cpu_temp = if cpu_temps.is_empty() {
            None
        } else {
            Some(cpu_temps.iter().sum::<f32>() / cpu_temps.len() as f32)
        };

        let cpu_metrics = CpuMetrics {
            timestamp: now,
            global_usage_percent: global_usage,
            per_core_usage,
            per_core_frequency_mhz: per_core_freq,
            temperature_celsius: avg_cpu_temp,
            per_core_temperature: cpu_temps,
            voltage: None,
            power_draw_watts: None,
            throttle_detected: false,
        };

        // ── GPU Data (Phase 7: via backend trait) ──
        let gpu_info_vec = self.cached_gpu_info.clone();
        let mut gpu_metrics_vec = Vec::new();
        for backend in &self.gpu_backends {
            if let Ok(metrics) = backend.collect_metrics(now) {
                gpu_metrics_vec.extend(metrics);
            }
        }

        // ── Memory Metrics ──
        let total_mem = sys.total_memory();
        let used_mem = sys.used_memory();
        let available_mem = sys.available_memory();
        let swap_total = sys.total_swap();
        let swap_used = sys.used_swap();

        let mem_usage_pct = if total_mem > 0 {
            (used_mem as f32 / total_mem as f32) * 100.0
        } else {
            0.0
        };
        let swap_usage_pct = if swap_total > 0 {
            (swap_used as f32 / swap_total as f32) * 100.0
        } else {
            0.0
        };

        let memory = MemoryMetrics {
            timestamp: now,
            total_bytes: total_mem,
            used_bytes: used_mem,
            available_bytes: available_mem,
            swap_total_bytes: swap_total,
            swap_used_bytes: swap_used,
            usage_percent: mem_usage_pct,
            swap_usage_percent: swap_usage_pct,
            page_faults_per_sec: None,
            commit_charge_bytes: None,
            commit_limit_bytes: None,
        };

        // ── Disk Info + Metrics ──
        let mut disk_infos: Vec<DiskInfo> = Vec::new();
        let mut disk_metrics_vec: Vec<DiskMetrics> = Vec::new();
        #[cfg(all(target_os = "windows", feature = "windows-wmi"))]
        let disk_activity = self.disk_activity.poll();

        for disk in disks.iter() {
            let name = disk.name().to_string_lossy().to_string();
            let mount = disk.mount_point().to_string_lossy().to_string();
            let fs = String::from_utf8_lossy(disk.file_system().as_encoded_bytes()).to_string();
            let total = disk.total_space();
            let available = disk.available_space();
            let used = total.saturating_sub(available);

            let dtype = match disk.kind() {
                sysinfo::DiskKind::SSD => DiskType::SSD,
                sysinfo::DiskKind::HDD => DiskType::HDD,
                _ => {
                    if name.to_lowercase().contains("nvme") {
                        DiskType::NVMe
                    } else {
                        DiskType::Unknown
                    }
                }
            };

            let usage_pct = if total > 0 {
                (used as f32 / total as f32) * 100.0
            } else {
                0.0
            };

            #[cfg(all(target_os = "windows", feature = "windows-wmi"))]
            let activity = disk_activity.get(&mount.trim_end_matches('\\').to_ascii_uppercase());
            #[cfg(all(target_os = "windows", feature = "windows-wmi"))]
            let (read, written, reads, writes, queued) = activity
                .map(|v| (v.read, v.written, v.reads, v.writes, Some(v.queued)))
                .unwrap_or_default();
            #[cfg(not(all(target_os = "windows", feature = "windows-wmi")))]
            let (read, written, reads, writes, queued) = (0, 0, 0, 0, None);

            disk_infos.push(DiskInfo {
                name: name.clone(),
                mount_point: mount,
                file_system: fs,
                disk_type: dtype,
                total_bytes: total,
                available_bytes: available,
                is_removable: disk.is_removable(),
                serial_number: None,
                model: None,
            });

            disk_metrics_vec.push(DiskMetrics {
                timestamp: now,
                disk_name: name,
                read_bytes_per_sec: read,
                write_bytes_per_sec: written,
                iops_read: reads,
                iops_write: writes,
                latency_read_ms: None,
                latency_write_ms: None,
                queue_depth: queued,
                usage_percent: usage_pct,
                temperature_celsius: None,
                smart_status: None,
            });
        }

        // ── Network Interfaces + Metrics (Phase 7: bandwidth delta) ──
        let mut net_ifaces: Vec<NetworkInterface> = Vec::new();
        let mut net_metrics_vec: Vec<NetworkMetrics> = Vec::new();

        {
            let mut prev_net = self.previous_net.lock()
                .map_err(|e| anyhow::anyhow!("prev_net lock: {e}"))?;

            for (iface_name, data) in networks.iter() {
                let mac = data.mac_address().to_string();

                net_ifaces.push(NetworkInterface {
                    name: iface_name.clone(),
                    mac_address: mac,
                    ip_addresses: Vec::new(),
                    speed_mbps: None,
                    interface_type: "Ethernet".to_string(),
                    is_up: true,
                });

                let cumulative_tx = data.total_transmitted();
                let cumulative_rx = data.total_received();

                // Phase 7: Compute delta bandwidth
                let bandwidth = if let Some((prev_tx, prev_rx, prev_ts)) = prev_net.get(iface_name) {
                    let elapsed_secs = (now - *prev_ts).num_milliseconds() as f64 / 1000.0;
                    if elapsed_secs > 0.0 {
                        let tx_rate = cumulative_tx.saturating_sub(*prev_tx) as f64 / elapsed_secs;
                        let rx_rate = cumulative_rx.saturating_sub(*prev_rx) as f64 / elapsed_secs;

                        let speed_bps = net_ifaces.iter()
                            .find(|i| &i.name == iface_name)
                            .and_then(|i| i.speed_mbps)
                            .map(|mbps| mbps as f64 * 1_000_000.0 / 8.0);

                        let usage_percent = speed_bps.map(|max_bps| {
                            ((tx_rate + rx_rate) / max_bps * 100.0).min(100.0) as f32
                        });

                        Some((tx_rate as u64, rx_rate as u64, usage_percent))
                    } else {
                        None
                    }
                } else {
                    None
                };

                // Update previous state
                prev_net.insert(iface_name.to_string(), (cumulative_tx, cumulative_rx, now));

                net_metrics_vec.push(NetworkMetrics {
                    timestamp: now,
                    interface_name: iface_name.clone(),
                    bytes_sent: bandwidth.map(|(tx, _, _)| tx).unwrap_or(0),
                    bytes_received: bandwidth.map(|(_, rx, _)| rx).unwrap_or(0),
                    packets_sent: data.total_packets_transmitted(),
                    packets_received: data.total_packets_received(),
                    errors_in: data.total_errors_on_received(),
                    errors_out: data.total_errors_on_transmitted(),
                    bandwidth_usage_percent: bandwidth.and_then(|(_, _, pct)| pct),
                });
            }
        }

        // ── Sensors (Phase 7: merge platform-specific sensors) ──
        let mut sensors = Self::collect_all_sensors_inner(&components);
        let extended = self.linux_sensors.collect_extended_sensors(now);
        // Merge: platform backend sensors take precedence (by sensor_id)
        let existing_ids: std::collections::HashSet<String> =
            sensors.iter().map(|s| s.sensor_id.clone()).collect();
        for ext_sensor in extended {
            if !existing_ids.contains(&ext_sensor.sensor_id) {
                sensors.push(ext_sensor);
            }
        }

        // ── Processes (top N by CPU) ──
        let processes = Self::collect_top_processes(&sys, max_processes);

        // ── Battery ──
        let battery = self.collect_battery_info_cached();

        // ── Synthesize live hardware sensors from active telemetry backends ──
        // On Windows (where sysinfo::Components often yields zero sensors without
        // admin/WMI thermal zones), this ensures GPU/CPU/Memory/Disk/Battery
        // readings are always live and accurate.
        let synthetic = Self::synthesize_live_sensors(
            now,
            &sensors,
            &gpu_info_vec,
            &gpu_metrics_vec,
            &cpu_metrics,
            Some(&memory),
            &disk_infos,
            &disk_metrics_vec,
            battery.as_ref(),
        );
        sensors.extend(synthetic);

        // ── Motherboard & Domain (cached from init) ──
        let motherboard = self.cached_motherboard.clone();
        let identity = self.cached_identity.clone();

        // ── Assemble Snapshot ──
        Ok(SystemSnapshot {
            timestamp: now,
            identity,
            cpu_info: self.cached_cpu_info.clone(),
            cpu_metrics,
            gpu_info: gpu_info_vec,
            gpu_metrics: gpu_metrics_vec,
            memory,
            disks: disk_infos,
            disk_metrics: disk_metrics_vec,
            networks: net_ifaces,
            network_metrics: net_metrics_vec,
            sensors,
            processes,
            motherboard,
            battery,
        })
    }

    // ── Identity Collection ──

    fn collect_identity_inner(_sys: &System, machine_id: String) -> EndpointIdentity {
        let hostname = System::host_name().unwrap_or_else(|| "unknown".into());
        let os_name = System::name().unwrap_or_else(|| "unknown".into());
        let os_version = System::os_version().unwrap_or_else(|| "unknown".into());
        let kernel_version = System::kernel_version().unwrap_or_else(|| "unknown".into());
        let os_arch = std::env::consts::ARCH.to_string();
        let boot_time = {
            let bt = System::boot_time();
            chrono::DateTime::from_timestamp(bt as i64, 0)
                .map(|dt| dt.to_rfc3339())
                .unwrap_or_else(|| "unknown".into())
        };

        let local_ip = local_ip_address::local_ip()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|_| "127.0.0.1".into());

        EndpointIdentity {
            hostname,
            os_name,
            os_version,
            os_arch,
            kernel_version,
            machine_id,
            boot_time,
            local_ip,
            domain: None,
        }
    }

    pub fn collect_identity(&self) -> EndpointIdentity {
        self.cached_identity.clone()
    }

    // ── CPU Info Collection ──

    fn collect_cpu_info_inner(sys: &System) -> CpuInfo {
        let cpus = sys.cpus();

        let model_name = if cpus.is_empty() {
            "Unknown".to_string()
        } else {
            cpus[0].brand().to_string()
        };

        let vendor = if cpus.is_empty() {
            "Unknown".to_string()
        } else {
            cpus[0].vendor_id().to_string()
        };

        let logical_cores = cpus.len() as u32;
        let physical_cores = sys.physical_core_count().unwrap_or(logical_cores as usize) as u32;

        let base_freq = if cpus.is_empty() {
            0
        } else {
            cpus[0].frequency()
        };

        let architecture = std::env::consts::ARCH.to_string();

        let mut instruction_sets: Vec<String> = Vec::new();
        let mut cache_l1: Option<u64> = None;
        let mut cache_l2: Option<u64> = None;
        let mut cache_l3: Option<u64> = None;

        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        {
            let cpuid = CpuId::new();
            if let Some(features) = cpuid.get_feature_info() {
                if features.has_sse() { instruction_sets.push("SSE".into()); }
                if features.has_sse2() { instruction_sets.push("SSE2".into()); }
                if features.has_sse3() { instruction_sets.push("SSE3".into()); }
                if features.has_ssse3() { instruction_sets.push("SSSE3".into()); }
                if features.has_sse41() { instruction_sets.push("SSE4.1".into()); }
                if features.has_sse42() { instruction_sets.push("SSE4.2".into()); }
                if features.has_avx() { instruction_sets.push("AVX".into()); }
            }

            if let Some(ext_features) = cpuid.get_extended_feature_info() {
                if ext_features.has_avx2() { instruction_sets.push("AVX2".into()); }
                if ext_features.has_avx512f() { instruction_sets.push("AVX-512".into()); }
            }

            if let Some(cparams) = cpuid.get_cache_parameters() {
                for cache in cparams {
                    let level = cache.level();
                    let sets = cache.sets() as u64;
                    let line_size = cache.coherency_line_size() as u64;
                    let partitions = cache.physical_line_partitions() as u64;
                    let ways = cache.associativity() as u64;
                    let size_bytes = sets * line_size * partitions * ways;
                    let size_kb = size_bytes / 1024;

                    match level {
                        1 => { cache_l1 = Some(cache_l1.unwrap_or(0) + size_kb); }
                        2 => { cache_l2 = Some(size_kb); }
                        3 => { cache_l3 = Some(size_kb); }
                        _ => {}
                    }
                }
            }
        }

        CpuInfo {
            model_name,
            vendor,
            physical_cores,
            logical_cores,
            base_frequency_mhz: base_freq,
            architecture,
            cache_l1,
            cache_l2,
            cache_l3,
            instruction_sets,
            microcode_version: None,
        }
    }

    pub fn collect_cpu_info(&self) -> CpuInfo {
        self.cached_cpu_info.clone()
    }

    pub fn collect_gpu_info(&self) -> Vec<GpuInfo> {
        self.cached_gpu_info.clone()
    }

    // ── Sensor Collection ──

    fn collect_all_sensors_inner(components: &Components) -> Vec<SensorReading> {
        let now = Utc::now();
        let mut readings: Vec<SensorReading> = Vec::new();

        for comp in components.iter() {
            let label = comp.label().to_string();

            let sensor_id = format!(
                "thermal_{}",
                label
                    .to_lowercase()
                    .replace([' ', '/', '\\', '-'], "_")
            );

            let value = comp.temperature() as f64;
            if !value.is_finite() {
                continue;
            }
            let critical = comp.critical().map(|c| c as f64).filter(|c| c.is_finite());
            let max_val = comp.max() as f64;

            let status = match critical {
                Some(crit) => {
                    if value >= crit {
                        SensorStatus::Critical
                    } else if value >= crit * 0.85 {
                        SensorStatus::Warning
                    } else {
                        SensorStatus::Normal
                    }
                }
                None => SensorStatus::Unknown,
            };

            readings.push(SensorReading {
                timestamp: now,
                sensor_id,
                label,
                category: SensorCategory::Temperature,
                value,
                unit: "\u{00B0}C".to_string(),
                min_value: None,
                max_value: if max_val > 0.0 { Some(max_val) } else { None },
                critical_threshold: critical,
                status,
            });
        }

        readings
    }

    fn eval_sensor_status(value: f64, warning: f64, critical: f64) -> SensorStatus {
        if !value.is_finite() {
            SensorStatus::Unknown
        } else if value >= critical {
            SensorStatus::Critical
        } else if value >= warning {
            SensorStatus::Warning
        } else {
            SensorStatus::Normal
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn synthesize_live_sensors(
        now: DateTime<Utc>,
        existing: &[SensorReading],
        gpu_info: &[GpuInfo],
        gpu_metrics: &[GpuMetrics],
        cpu_metrics: &CpuMetrics,
        memory: Option<&MemoryMetrics>,
        disks: &[DiskInfo],
        disk_metrics: &[DiskMetrics],
        battery: Option<&BatteryInfo>,
    ) -> Vec<SensorReading> {
        let mut out = Vec::new();
        let existing_ids: std::collections::HashSet<&str> =
            existing.iter().map(|s| s.sensor_id.as_str()).collect();
        let has_cpu_temp = existing.iter().any(|s| {
            s.category == SensorCategory::Temperature
                && (s.label.to_lowercase().contains("cpu")
                    || s.sensor_id.to_lowercase().contains("cpu"))
        });

        let mut push_unique = |reading: SensorReading| {
            if reading.value.is_finite() && !existing_ids.contains(reading.sensor_id.as_str()) {
                out.push(reading);
            }
        };

        // Per-GPU live sensors
        for (i, m) in gpu_metrics.iter().enumerate() {
            let gpu_name = gpu_info
                .get(i)
                .map(|g| g.name.clone())
                .unwrap_or_else(|| format!("GPU {i}"));

            let temp = m.temperature_celsius as f64;
            if temp > 0.0 {
                push_unique(SensorReading {
                    timestamp: now,
                    sensor_id: format!("gpu_{i}_temp"),
                    label: format!("{gpu_name} Core Temp"),
                    category: SensorCategory::Temperature,
                    value: temp,
                    unit: "\u{00B0}C".to_string(),
                    min_value: None,
                    max_value: Some(100.0),
                    critical_threshold: Some(90.0),
                    status: Self::eval_sensor_status(temp, 75.0, 90.0),
                });
            }

            let load = m.gpu_usage_percent as f64;
            push_unique(SensorReading {
                timestamp: now,
                sensor_id: format!("gpu_{i}_usage"),
                label: format!("{gpu_name} Core Load"),
                category: SensorCategory::Utilization,
                value: load,
                unit: "%".to_string(),
                min_value: Some(0.0),
                max_value: Some(100.0),
                critical_threshold: Some(95.0),
                status: Self::eval_sensor_status(load, 85.0, 95.0),
            });

            if m.vram_total_mb > 0 {
                let vram_pct = (m.vram_used_mb as f64 / m.vram_total_mb as f64) * 100.0;
                push_unique(SensorReading {
                    timestamp: now,
                    sensor_id: format!("gpu_{i}_vram"),
                    label: format!("{gpu_name} VRAM Usage"),
                    category: SensorCategory::Utilization,
                    value: vram_pct,
                    unit: "%".to_string(),
                    min_value: Some(0.0),
                    max_value: Some(100.0),
                    critical_threshold: Some(95.0),
                    status: Self::eval_sensor_status(vram_pct, 85.0, 95.0),
                });
            }

            if m.clock_core_mhz > 0 {
                push_unique(SensorReading {
                    timestamp: now,
                    sensor_id: format!("gpu_{i}_clock_core"),
                    label: format!("{gpu_name} Core Clock"),
                    category: SensorCategory::Clock,
                    value: m.clock_core_mhz as f64,
                    unit: "MHz".to_string(),
                    min_value: None,
                    max_value: None,
                    critical_threshold: None,
                    status: SensorStatus::Normal,
                });
            }

            if m.clock_memory_mhz > 0 {
                push_unique(SensorReading {
                    timestamp: now,
                    sensor_id: format!("gpu_{i}_clock_mem"),
                    label: format!("{gpu_name} Memory Clock"),
                    category: SensorCategory::Clock,
                    value: m.clock_memory_mhz as f64,
                    unit: "MHz".to_string(),
                    min_value: None,
                    max_value: None,
                    critical_threshold: None,
                    status: SensorStatus::Normal,
                });
            }

            if let Some(power) = m.power_draw_watts {
                let p = power as f64;
                let limit = m.power_limit_watts.map(|v| v as f64);
                let status = match limit {
                    Some(lim) if lim > 0.0 => Self::eval_sensor_status(p, lim * 0.9, lim),
                    _ => SensorStatus::Normal,
                };
                push_unique(SensorReading {
                    timestamp: now,
                    sensor_id: format!("gpu_{i}_power"),
                    label: format!("{gpu_name} Power Draw"),
                    category: SensorCategory::Power,
                    value: p,
                    unit: "W".to_string(),
                    min_value: Some(0.0),
                    max_value: limit,
                    critical_threshold: limit,
                    status,
                });
            }

            if let Some(fan) = m.fan_speed_percent {
                let f = fan as f64;
                push_unique(SensorReading {
                    timestamp: now,
                    sensor_id: format!("gpu_{i}_fan"),
                    label: format!("{gpu_name} Fan Speed"),
                    category: SensorCategory::FanSpeed,
                    value: f,
                    unit: "%".to_string(),
                    min_value: Some(0.0),
                    max_value: Some(100.0),
                    critical_threshold: None,
                    status: SensorStatus::Normal,
                });
            }
        }

        // CPU live sensors
        let cpu_load = cpu_metrics.global_usage_percent as f64;
        push_unique(SensorReading {
            timestamp: now,
            sensor_id: "cpu_usage_total".to_string(),
            label: "CPU Package Load".to_string(),
            category: SensorCategory::Utilization,
            value: cpu_load,
            unit: "%".to_string(),
            min_value: Some(0.0),
            max_value: Some(100.0),
            critical_threshold: Some(95.0),
            status: Self::eval_sensor_status(cpu_load, 80.0, 95.0),
        });

        let nz_freqs: Vec<u64> = cpu_metrics
            .per_core_frequency_mhz
            .iter()
            .copied()
            .filter(|&f| f > 0)
            .collect();
        if !nz_freqs.is_empty() {
            let avg_mhz = nz_freqs.iter().sum::<u64>() as f64 / nz_freqs.len() as f64;
            push_unique(SensorReading {
                timestamp: now,
                sensor_id: "cpu_clock_avg".to_string(),
                label: "CPU Core Clock (Avg)".to_string(),
                category: SensorCategory::Clock,
                value: avg_mhz,
                unit: "MHz".to_string(),
                min_value: None,
                max_value: None,
                critical_threshold: None,
                status: SensorStatus::Normal,
            });
        }

        if !has_cpu_temp {
            if let Some(temp) = cpu_metrics.temperature_celsius {
                let t = temp as f64;
                push_unique(SensorReading {
                    timestamp: now,
                    sensor_id: "cpu_temp_pkg".to_string(),
                    label: "CPU Package Temp".to_string(),
                    category: SensorCategory::Temperature,
                    value: t,
                    unit: "\u{00B0}C".to_string(),
                    min_value: None,
                    max_value: Some(100.0),
                    critical_threshold: Some(95.0),
                    status: Self::eval_sensor_status(t, 80.0, 95.0),
                });
            }
        }

        // Memory live sensors
        if let Some(mem) = memory {
            let mem_pct = mem.usage_percent as f64;
            push_unique(SensorReading {
                timestamp: now,
                sensor_id: "mem_usage_pct".to_string(),
                label: "System Memory Usage".to_string(),
                category: SensorCategory::Utilization,
                value: mem_pct,
                unit: "%".to_string(),
                min_value: Some(0.0),
                max_value: Some(100.0),
                critical_threshold: Some(95.0),
                status: Self::eval_sensor_status(mem_pct, 85.0, 95.0),
            });

            if mem.swap_total_bytes > 0 {
                let swap_pct = mem.swap_usage_percent as f64;
                push_unique(SensorReading {
                    timestamp: now,
                    sensor_id: "swap_usage_pct".to_string(),
                    label: "Swap Usage".to_string(),
                    category: SensorCategory::Utilization,
                    value: swap_pct,
                    unit: "%".to_string(),
                    min_value: Some(0.0),
                    max_value: Some(100.0),
                    critical_threshold: Some(90.0),
                    status: Self::eval_sensor_status(swap_pct, 75.0, 90.0),
                });
            }
        }

        // Storage live sensors
        for (i, disk) in disks.iter().enumerate() {
            if disk.total_bytes > 0 {
                let used = disk.total_bytes.saturating_sub(disk.available_bytes);
                let pct = (used as f64 / disk.total_bytes as f64) * 100.0;
                push_unique(SensorReading {
                    timestamp: now,
                    sensor_id: format!("disk_{i}_usage"),
                    label: format!("Disk {} Usage", disk.mount_point),
                    category: SensorCategory::Utilization,
                    value: pct,
                    unit: "%".to_string(),
                    min_value: Some(0.0),
                    max_value: Some(100.0),
                    critical_threshold: Some(95.0),
                    status: Self::eval_sensor_status(pct, 85.0, 95.0),
                });
            }
        }
        for (i, dm) in disk_metrics.iter().enumerate() {
            if let Some(temp) = dm.temperature_celsius {
                let t = temp as f64;
                push_unique(SensorReading {
                    timestamp: now,
                    sensor_id: format!("disk_{i}_temp"),
                    label: format!("Disk {} Temp", dm.disk_name),
                    category: SensorCategory::Temperature,
                    value: t,
                    unit: "\u{00B0}C".to_string(),
                    min_value: None,
                    max_value: Some(80.0),
                    critical_threshold: Some(70.0),
                    status: Self::eval_sensor_status(t, 55.0, 70.0),
                });
            }
        }

        // Battery live sensors
        if let Some(bat) = battery {
            let pct = bat.charge_percent as f64;
            let bat_status = if pct <= 10.0 {
                SensorStatus::Critical
            } else if pct <= 20.0 {
                SensorStatus::Warning
            } else {
                SensorStatus::Normal
            };
            push_unique(SensorReading {
                timestamp: now,
                sensor_id: "battery_charge".to_string(),
                label: "Battery Charge".to_string(),
                category: SensorCategory::Utilization,
                value: pct,
                unit: "%".to_string(),
                min_value: Some(0.0),
                max_value: Some(100.0),
                critical_threshold: None,
                status: bat_status,
            });
            if let Some(v) = bat.voltage {
                push_unique(SensorReading {
                    timestamp: now,
                    sensor_id: "battery_voltage".to_string(),
                    label: "Battery Voltage".to_string(),
                    category: SensorCategory::Voltage,
                    value: v as f64,
                    unit: "V".to_string(),
                    min_value: None,
                    max_value: None,
                    critical_threshold: None,
                    status: SensorStatus::Normal,
                });
            }
            if let Some(t) = bat.temperature_celsius {
                let tv = t as f64;
                push_unique(SensorReading {
                    timestamp: now,
                    sensor_id: "battery_temp".to_string(),
                    label: "Battery Temp".to_string(),
                    category: SensorCategory::Temperature,
                    value: tv,
                    unit: "\u{00B0}C".to_string(),
                    min_value: None,
                    max_value: Some(60.0),
                    critical_threshold: Some(50.0),
                    status: Self::eval_sensor_status(tv, 40.0, 50.0),
                });
            }
        }

        out
    }

    pub fn collect_all_sensors(&self) -> Vec<SensorReading> {
        let now = Utc::now();
        let mut readings = {
            let mut components = match self.components.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            components.refresh_list();
            Self::collect_all_sensors_inner(&components)
        };

        let mut gpu_metrics_vec = Vec::new();
        for backend in &self.gpu_backends {
            if let Ok(metrics) = backend.collect_metrics(now) {
                gpu_metrics_vec.extend(metrics);
            }
        }

        let (cpu_metrics, mem_metrics) = {
            let mut sys = match self.system.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            sys.refresh_cpu_specifics(CpuRefreshKind::everything());
            sys.refresh_memory();
            let total_mem = sys.total_memory();
            let used_mem = sys.used_memory();
            let avail_mem = sys.available_memory();
            let swap_total = sys.total_swap();
            let swap_used = sys.used_swap();
            let cpu = CpuMetrics {
                timestamp: now,
                global_usage_percent: sys.global_cpu_usage(),
                per_core_usage: sys.cpus().iter().map(|c| c.cpu_usage()).collect(),
                per_core_frequency_mhz: sys.cpus().iter().map(|c| c.frequency()).collect(),
                temperature_celsius: None,
                per_core_temperature: Vec::new(),
                voltage: None,
                power_draw_watts: None,
                throttle_detected: false,
            };
            let mem = MemoryMetrics {
                timestamp: now,
                total_bytes: total_mem,
                used_bytes: used_mem,
                available_bytes: avail_mem,
                usage_percent: if total_mem > 0 {
                    (used_mem as f32 / total_mem as f32) * 100.0
                } else {
                    0.0
                },
                swap_total_bytes: swap_total,
                swap_used_bytes: swap_used,
                swap_usage_percent: if swap_total > 0 {
                    (swap_used as f32 / swap_total as f32) * 100.0
                } else {
                    0.0
                },
                commit_charge_bytes: None,
                commit_limit_bytes: None,
                page_faults_per_sec: None,
            };
            (cpu, mem)
        };

        let battery = self.collect_battery_info_cached();
        let synthetic = Self::synthesize_live_sensors(
            now,
            &readings,
            &self.cached_gpu_info,
            &gpu_metrics_vec,
            &cpu_metrics,
            Some(&mem_metrics),
            &[],
            &[],
            battery.as_ref(),
        );
        readings.extend(synthetic);
        readings
    }

    // ── Process Collection ──

    fn collect_top_processes(sys: &System, max_processes: usize) -> Vec<ProcessInfo> {
        let mut procs: Vec<ProcessInfo> = sys
            .processes()
            .iter()
            .map(|(pid, proc_data)| {
                let start_time = {
                    let ts = proc_data.start_time();
                    chrono::DateTime::from_timestamp(ts as i64, 0)
                        .map(|dt| dt.to_rfc3339())
                        .unwrap_or_else(|| "unknown".into())
                };

                let parent_pid = proc_data.parent().map(|p| p.as_u32());

                ProcessInfo {
                    pid: pid.as_u32(),
                    name: proc_data.name().to_string_lossy().to_string(),
                    cpu_usage: proc_data.cpu_usage(),
                    memory_bytes: proc_data.memory(),
                    disk_read_bytes: proc_data.disk_usage().read_bytes,
                    disk_write_bytes: proc_data.disk_usage().written_bytes,
                    status: format!("{:?}", proc_data.status()),
                    start_time,
                    user: proc_data.user_id().map(|uid| uid.to_string()),
                    parent_pid,
                    thread_count: None,
                    handle_count: None,
                }
            })
            .collect();

        procs.sort_by(|a, b| {
            b.cpu_usage
                .partial_cmp(&a.cpu_usage)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        procs.truncate(max_processes);
        procs
    }

    // ── Battery Collection ──

    fn collect_battery_info_cached(&self) -> Option<BatteryInfo> {
        let guard = match self.battery_manager.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        let manager = guard.as_ref()?;
        Self::read_battery_from_manager(manager)
    }

    pub fn collect_battery_info() -> Option<BatteryInfo> {
        let manager = BatteryManager::new().ok()?;
        Self::read_battery_from_manager(&manager)
    }

    fn read_battery_from_manager(manager: &BatteryManager) -> Option<BatteryInfo> {
        let mut batteries = manager.batteries().ok()?;
        let battery = batteries.next()?.ok()?;

        let state = format!("{:?}", battery.state());
        let charge_pct = battery.state_of_charge().get::<battery::units::ratio::percent>();

        let voltage = Some(
            battery.voltage().get::<battery::units::electric_potential::volt>(),
        );

        let temperature = battery.temperature().map(|t| {
            t.get::<battery::units::thermodynamic_temperature::degree_celsius>()
        });

        let time_to_empty = battery.time_to_empty().map(|t| {
            let secs = t.get::<battery::units::time::second>();
            (secs / 60.0) as u64
        });

        let time_to_full = battery.time_to_full().map(|t| {
            let secs = t.get::<battery::units::time::second>();
            (secs / 60.0) as u64
        });

        let cycle_count = battery.cycle_count();

        let health_pct = Some(
            battery.state_of_health().get::<battery::units::ratio::percent>(),
        );

        let technology = format!("{:?}", battery.technology());

        let design_cap = Some(
            battery.energy_full_design().get::<battery::units::energy::watt_hour>(),
        );
        let full_charge_cap = Some(
            battery.energy_full().get::<battery::units::energy::watt_hour>(),
        );

        Some(BatteryInfo {
            state,
            charge_percent: charge_pct,
            voltage,
            temperature_celsius: temperature,
            time_to_empty_mins: time_to_empty,
            time_to_full_mins: time_to_full,
            cycle_count,
            health_percent: health_pct,
            technology,
            design_capacity_wh: design_cap,
            full_charge_capacity_wh: full_charge_cap,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_synthesize_live_sensors_populates_when_os_components_empty() {
        let now = Utc::now();
        let gpu_info = vec![GpuInfo {
            name: "NVIDIA RTX 4090".into(),
            vendor: "NVIDIA".into(),
            driver_version: "560.0".into(),
            vram_total_mb: 24576,
            pcie_gen: Some(4),
            pcie_width: Some(16),
            cuda_cores: None,
            compute_capability: None,
        }];
        let gpu_metrics = vec![GpuMetrics {
            timestamp: now,
            gpu_usage_percent: 42.0,
            vram_used_mb: 4096,
            vram_total_mb: 24576,
            temperature_celsius: 58.0,
            fan_speed_percent: Some(35),
            power_draw_watts: Some(180.0),
            power_limit_watts: Some(450.0),
            clock_core_mhz: 2520,
            clock_memory_mhz: 10500,
            encoder_usage_percent: None,
            decoder_usage_percent: None,
            pcie_throughput_tx_kbps: None,
            pcie_throughput_rx_kbps: None,
        }];
        let cpu = CpuMetrics {
            timestamp: now,
            global_usage_percent: 25.0,
            per_core_usage: vec![25.0],
            per_core_frequency_mhz: vec![4200],
            temperature_celsius: Some(61.0),
            per_core_temperature: vec![61.0],
            voltage: None,
            power_draw_watts: None,
            throttle_detected: false,
        };
        let mem = MemoryMetrics {
            timestamp: now,
            total_bytes: 32 * 1024 * 1024 * 1024,
            used_bytes: 16 * 1024 * 1024 * 1024,
            available_bytes: 16 * 1024 * 1024 * 1024,
            usage_percent: 50.0,
            swap_total_bytes: 0,
            swap_used_bytes: 0,
            swap_usage_percent: 0.0,
            commit_charge_bytes: None,
            commit_limit_bytes: None,
            page_faults_per_sec: None,
        };
        let out = SystemCollector::synthesize_live_sensors(
            now,
            &[],
            &gpu_info,
            &gpu_metrics,
            &cpu,
            Some(&mem),
            &[],
            &[],
            None,
        );
        assert!(out.len() >= 10, "expected >= 10 live sensors, got {}", out.len());
        assert!(out.iter().any(|s| s.sensor_id == "gpu_0_temp"));
        assert!(out.iter().any(|s| s.sensor_id == "cpu_usage_total"));
        assert!(out.iter().any(|s| s.sensor_id == "mem_usage_pct"));
    }
}
