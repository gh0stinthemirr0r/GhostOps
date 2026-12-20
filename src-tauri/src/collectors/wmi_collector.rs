// wmi_collector.rs — Windows WMI enrichment layer
use crate::{GpuInfo, MotherboardInfo};

#[cfg(all(target_os = "windows", feature = "windows-wmi"))]
use serde::Deserialize;
#[cfg(all(target_os = "windows", feature = "windows-wmi"))]
use wmi::{COMLibrary, WMIConnection};

#[cfg(all(target_os = "windows", feature = "windows-wmi"))]
pub mod disk {
    use super::WmiCollector;
    use serde::Deserialize;
    use std::collections::HashMap;
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::{Duration, Instant};

    #[derive(Clone, Deserialize)]
    #[serde(rename = "Win32_PerfFormattedData_PerfDisk_LogicalDisk")]
    pub struct Activity {
        #[serde(rename = "Name")]
        name: String,
        #[serde(rename = "DiskReadBytesPersec")]
        pub read: u64,
        #[serde(rename = "DiskWriteBytesPersec")]
        pub written: u64,
        #[serde(rename = "DiskReadsPersec")]
        pub reads: u64,
        #[serde(rename = "DiskWritesPersec")]
        pub writes: u64,
        #[serde(rename = "CurrentDiskQueueLength")]
        pub queued: u32,
    }

    // COM stays on one thread. Only the latest completed sample is kept. A
    // busy WMI provider never blocks the main collector or queues extra polls.
    #[derive(Default)]
    struct Cache {
        sample: Option<(Instant, HashMap<String, Activity>)>,
        last_poll: Option<Instant>,
    }

    pub struct Sampler {
        request: mpsc::SyncSender<()>,
        cache: Arc<Mutex<Cache>>,
    }

    impl Sampler {
        pub fn new() -> Self {
            let (request, receiver) = mpsc::sync_channel(0);
            let sampler = Self { request, cache: Arc::default() };
            let cache = Arc::clone(&sampler.cache);
            let worker = std::thread::Builder::new().name("disk-rates".into()).spawn(move || {
                let Ok(wmi) = WmiCollector::new() else { return };
                while receiver.recv().is_ok() {
                    let values: Vec<Activity> = match wmi.connection.query() {
                        Ok(values) => values,
                        Err(error) => {
                            tracing::debug!("Disk counters unavailable: {error}");
                            if let Ok(mut slot) = cache.lock() {
                                slot.sample = None;
                            }
                            std::thread::sleep(Duration::from_secs(15));
                            continue;
                        }
                    };
                    let rates = values.into_iter()
                        .map(|value| (value.name.to_ascii_uppercase(), value))
                        .collect();
                    if let Ok(mut slot) = cache.lock() {
                        slot.sample = Some((Instant::now(), rates));
                    }
                }
            });
            if let Err(error) = worker {
                tracing::debug!("Disk sampler unavailable: {error}");
            }
            sampler
        }

        pub fn poll(&self) -> HashMap<String, Activity> {
            let _ = self.request.try_send(());
            let Ok(mut slot) = self.cache.lock() else { return HashMap::new() };
            // Always accept a result that arrived since the previous poll,
            // including when the configured collection interval exceeds 5s.
            let previous = slot.last_poll.replace(Instant::now());
            slot.sample.as_ref()
                .filter(|(time, _)| previous.is_some_and(|prev| *time >= prev)
                    || time.elapsed() < Duration::from_secs(5))
                .map(|(_, rates)| rates.clone())
                .unwrap_or_default()
        }
    }
}

pub struct WmiCollector {
    #[cfg(all(target_os = "windows", feature = "windows-wmi"))]
    connection: WMIConnection,
}

impl WmiCollector {
    #[cfg(all(target_os = "windows", feature = "windows-wmi"))]
    pub fn new() -> anyhow::Result<Self> {
        let com = COMLibrary::new()?;
        let connection = WMIConnection::new(com)?;
        Ok(Self { connection })
    }

    #[cfg(not(all(target_os = "windows", feature = "windows-wmi")))]
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {})
    }

    #[cfg(all(target_os = "windows", feature = "windows-wmi"))]
    pub fn collect_motherboard(&self) -> Option<MotherboardInfo> {
        #[derive(Deserialize, Debug)]
        #[serde(rename = "Win32_BaseBoard")]
        struct WmiBaseBoard {
            #[serde(rename = "Manufacturer")]
            manufacturer: Option<String>,
            #[serde(rename = "Product")]
            product: Option<String>,
            #[serde(rename = "SerialNumber")]
            serial_number: Option<String>,
        }

        #[derive(Deserialize, Debug)]
        #[serde(rename = "Win32_BIOS")]
        struct WmiBios {
            #[serde(rename = "Manufacturer")]
            manufacturer: Option<String>,
            #[serde(rename = "SMBIOSBIOSVersion")]
            bios_version: Option<String>,
            #[serde(rename = "ReleaseDate")]
            release_date: Option<String>,
        }

        let boards: Vec<WmiBaseBoard> = self.connection.query().ok()?;
        let bios_list: Vec<WmiBios> = self.connection.query().ok()?;
        let board = boards.first()?;
        let bios = bios_list.first();

        Some(MotherboardInfo {
            manufacturer: board.manufacturer.clone().unwrap_or_default(),
            model: board.product.clone().unwrap_or_default(),
            bios_vendor: bios.and_then(|b| b.manufacturer.clone()).unwrap_or_default(),
            bios_version: bios.and_then(|b| b.bios_version.clone()).unwrap_or_default(),
            bios_date: bios.and_then(|b| b.release_date.clone()),
            chipset: None,
            serial_number: board.serial_number.clone(),
        })
    }

    #[cfg(not(all(target_os = "windows", feature = "windows-wmi")))]
    pub fn collect_motherboard(&self) -> Option<MotherboardInfo> {
        None
    }

    #[cfg(all(target_os = "windows", feature = "windows-wmi"))]
    pub fn collect_domain(&self) -> Option<String> {
        #[derive(Deserialize)]
        #[serde(rename = "Win32_ComputerSystem")]
        struct WmiComputer {
            #[serde(rename = "Domain")]
            domain: Option<String>,
            #[serde(rename = "PartOfDomain")]
            part_of_domain: Option<bool>,
        }

        let systems: Vec<WmiComputer> = self.connection.query().ok()?;
        let sys = systems.first()?;
        if sys.part_of_domain.unwrap_or(false) {
            sys.domain.clone()
        } else {
            None
        }
    }

    #[cfg(not(all(target_os = "windows", feature = "windows-wmi")))]
    pub fn collect_domain(&self) -> Option<String> {
        None
    }

    #[cfg(all(target_os = "windows", feature = "windows-wmi"))]
    pub fn collect_smart_attributes(&self, _drive_index: u32) -> Vec<crate::SmartAttribute> {
        // Query MSStorageDriver_ATAPISmartData for raw attribute bytes
        // Parse the 362-byte vendor-specific block into individual attributes
        // Each attribute: ID (1 byte), flags (2 bytes), value (1), worst (1), raw (6 bytes)
        Vec::new() // Placeholder — full implementation parses attribute table
    }

    #[cfg(not(all(target_os = "windows", feature = "windows-wmi")))]
    pub fn collect_smart_attributes(&self, _drive_index: u32) -> Vec<crate::SmartAttribute> {
        Vec::new()
    }

    /// Collect all GPUs visible via WMI Win32_VideoController.
    /// This catches Intel iGPUs and any other adapters not detected by
    /// vendor-specific backends (NVML, ADL).
    #[cfg(all(target_os = "windows", feature = "windows-wmi"))]
    pub fn collect_gpus(&self) -> Vec<GpuInfo> {
        #[derive(Deserialize, Debug)]
        #[serde(rename = "Win32_VideoController")]
        struct WmiVideoController {
            #[serde(rename = "Name")]
            name: Option<String>,
            #[serde(rename = "AdapterCompatibility")]
            adapter_compatibility: Option<String>,
            #[serde(rename = "DriverVersion")]
            driver_version: Option<String>,
            #[serde(rename = "AdapterRAM")]
            adapter_ram: Option<i64>,
        }

        let controllers: Vec<WmiVideoController> = match self.connection.query() {
            Ok(c) => c,
            Err(_) => return Vec::new(),
        };

        controllers
            .into_iter()
            .filter_map(|c| {
                let name = c.name.filter(|n| !n.is_empty())?;
                let vendor = c.adapter_compatibility.unwrap_or_default();
                let driver_version = c.driver_version.unwrap_or_default();
                // AdapterRAM is in bytes, convert to MB. WMI returns i64 (can be
                // negative for >2GB due to signed 32-bit overflow in some drivers).
                let vram_mb = c.adapter_ram
                    .map(|b| {
                        let bytes = if b < 0 {
                            (b as i32 as u32) as u64
                        } else {
                            b as u64
                        };
                        bytes / (1024 * 1024)
                    })
                    .unwrap_or(0);

                Some(GpuInfo {
                    name,
                    vendor,
                    driver_version,
                    vram_total_mb: vram_mb,
                    pcie_gen: None,
                    pcie_width: None,
                    cuda_cores: None,
                    compute_capability: None,
                })
            })
            .collect()
    }

    #[cfg(not(all(target_os = "windows", feature = "windows-wmi")))]
    pub fn collect_gpus(&self) -> Vec<GpuInfo> {
        Vec::new()
    }
}
