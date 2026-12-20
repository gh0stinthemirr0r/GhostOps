use crate::{GpuInfo, GpuMetrics};
use crate::collectors::gpu_abstraction::GpuBackend;
use anyhow::Result;
use chrono::{DateTime, Utc};

#[cfg(all(feature = "amd-gpu", target_os = "linux"))]
use amdgpu_sysfs::gpu_handle::GpuHandle;

pub struct AmdGpuCollector {
    #[cfg(all(feature = "amd-gpu", target_os = "linux"))]
    handles: Vec<(GpuHandle, std::path::PathBuf, Option<std::path::PathBuf>)>,
    #[cfg(not(all(feature = "amd-gpu", target_os = "linux")))]
    _phantom: std::marker::PhantomData<()>,
}

impl AmdGpuCollector {
    pub fn new() -> Result<Self> {
        #[cfg(all(feature = "amd-gpu", target_os = "linux"))]
        {
            let mut handles = Vec::new();
            if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
                for entry in entries.flatten() {
                    let path = entry.path().join("device");
                    if path.join("gpu_busy_percent").exists() {
                        if let Ok(handle) = GpuHandle::new_from_path(path.clone()) {
                            let hwmon = Self::find_hwmon_dir(&path);
                            handles.push((handle, path, hwmon));
                        }
                    }
                }
            }
            Ok(Self { handles })
        }
        #[cfg(not(all(feature = "amd-gpu", target_os = "linux")))]
        {
            Ok(Self { _phantom: std::marker::PhantomData })
        }
    }
}

impl GpuBackend for AmdGpuCollector {
    fn vendor(&self) -> &str { "AMD" }

    fn available(&self) -> bool {
        #[cfg(all(feature = "amd-gpu", target_os = "linux"))]
        { !self.handles.is_empty() }
        #[cfg(not(all(feature = "amd-gpu", target_os = "linux")))]
        { false }
    }

    fn enumerate(&self) -> Result<Vec<GpuInfo>> {
        #[cfg(all(feature = "amd-gpu", target_os = "linux"))]
        {
            let mut gpus = Vec::new();
            for (handle, _path, _hwmon) in &self.handles {
                let vram_total = handle.get_total_vram().unwrap_or(0) / (1024 * 1024);
                gpus.push(GpuInfo {
                    name: handle.get_driver().unwrap_or_else(|_| "AMD GPU".into()),
                    vendor: "AMD".into(),
                    driver_version: Self::read_sysfs_string(&_path.join("driver/module/version")).unwrap_or_default(),
                    vram_total_mb: vram_total as u64,
                    pcie_gen: None,
                    pcie_width: None,
                    cuda_cores: None,
                    compute_capability: None,
                });
            }
            Ok(gpus)
        }
        #[cfg(not(all(feature = "amd-gpu", target_os = "linux")))]
        { Ok(Vec::new()) }
    }

    fn collect_metrics(&self, timestamp: DateTime<Utc>) -> Result<Vec<GpuMetrics>> {
        #[cfg(all(feature = "amd-gpu", target_os = "linux"))]
        {
            let mut metrics = Vec::new();
            for (handle, path, hwmon) in &self.handles {
                let usage = handle.get_busy_percent().unwrap_or(0) as f32;
                let vram_total = handle.get_total_vram().unwrap_or(0) / (1024 * 1024);
                let vram_used = handle.get_used_vram().unwrap_or(0) / (1024 * 1024);
                let temp = hwmon.as_deref().and_then(Self::read_hwmon_temp).unwrap_or(0.0);
                let fan_speed = hwmon.as_deref().and_then(Self::read_hwmon_fan_percent);
                let power = hwmon.as_deref().and_then(Self::read_hwmon_power);
                let power_cap = hwmon.as_deref().and_then(Self::read_power_cap);
                let (clock_core, clock_mem) = Self::read_clocks(path);

                metrics.push(GpuMetrics {
                    timestamp,
                    gpu_usage_percent: usage,
                    vram_used_mb: vram_used as u64,
                    vram_total_mb: vram_total as u64,
                    temperature_celsius: temp,
                    fan_speed_percent: fan_speed,
                    power_draw_watts: power,
                    power_limit_watts: power_cap,
                    clock_core_mhz: clock_core,
                    clock_memory_mhz: clock_mem,
                    encoder_usage_percent: None,
                    decoder_usage_percent: None,
                    pcie_throughput_tx_kbps: None,
                    pcie_throughput_rx_kbps: None,
                });
            }
            Ok(metrics)
        }
        #[cfg(not(all(feature = "amd-gpu", target_os = "linux")))]
        {
            let _ = timestamp;
            Ok(Vec::new())
        }
    }
}

// Helper methods for reading sysfs/hwmon on Linux
#[cfg(all(feature = "amd-gpu", target_os = "linux"))]
impl AmdGpuCollector {
    fn read_sysfs_string(path: &std::path::Path) -> Option<String> {
        std::fs::read_to_string(path).ok().map(|s| s.trim().to_string())
    }

    fn read_sysfs_f64(path: &std::path::Path) -> Option<f64> {
        Self::read_sysfs_string(path)?.parse::<f64>().ok()
    }

    fn find_hwmon_dir(device_path: &std::path::Path) -> Option<std::path::PathBuf> {
        let hwmon_base = device_path.join("hwmon");
        std::fs::read_dir(&hwmon_base).ok()?.flatten().next().map(|e| e.path())
    }

    fn read_hwmon_temp(hwmon: &std::path::Path) -> Option<f32> {
        Self::read_sysfs_f64(&hwmon.join("temp1_input")).map(|v| (v / 1000.0) as f32)
    }

    fn read_hwmon_fan_percent(hwmon: &std::path::Path) -> Option<u32> {
        let current = Self::read_sysfs_f64(&hwmon.join("pwm1"))?;
        Some(((current / 255.0) * 100.0) as u32)
    }

    fn read_hwmon_power(hwmon: &std::path::Path) -> Option<f32> {
        Self::read_sysfs_f64(&hwmon.join("power1_average")).map(|v| (v / 1_000_000.0) as f32)
    }

    fn read_power_cap(hwmon: &std::path::Path) -> Option<f32> {
        Self::read_sysfs_f64(&hwmon.join("power1_cap")).map(|v| (v / 1_000_000.0) as f32)
    }

    fn parse_active_dpm_clock(path: &std::path::Path) -> Option<u32> {
        let content = std::fs::read_to_string(path).ok()?;
        for line in content.lines() {
            if line.contains('*') {
                for token in line.split_whitespace() {
                    let trimmed = token.trim_end_matches(|c: char| !c.is_ascii_digit());
                    if let Ok(mhz) = trimmed.parse::<u32>() {
                        if mhz > 0 {
                            return Some(mhz);
                        }
                    }
                }
            }
        }
        None
    }

    fn read_clocks(device_path: &std::path::Path) -> (u32, u32) {
        let core = Self::parse_active_dpm_clock(&device_path.join("pp_dpm_sclk")).unwrap_or(0);
        let mem = Self::parse_active_dpm_clock(&device_path.join("pp_dpm_mclk")).unwrap_or(0);
        (core, mem)
    }
}
