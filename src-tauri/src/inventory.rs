//! Inventory collector module for GhostOps.
//!
//! Collects software, driver, service, device, and event inventory from the OS.
//! On Windows, uses WMI and the registry for real data where feasible.
//! On other platforms, returns stub/empty data with TODO markers for future
//! platform-specific implementations.

use chrono::Utc;

use crate::{
    AudioEndpoint, DriverInfo, EnvVar, EventLevel, EventSummary, InstalledProgram, MonitorInfo,
    ServiceInfo, StartupEntry, SystemEvent, UsbDevice,
};

// ---------------------------------------------------------------------------
// InventoryCollector
// ---------------------------------------------------------------------------

/// Central struct that drives all inventory collection.
///
/// Each `collect_*` method returns a `Vec` of the corresponding type.
/// Methods that are not yet backed by real platform code return empty vectors
/// with `TODO` annotations indicating where platform-specific logic belongs.
pub struct InventoryCollector {
    // Reserved for future state (e.g. cached WMI connection handles).
    _private: (),
}

impl InventoryCollector {
    /// Create a new `InventoryCollector`.
    pub fn new() -> Self {
        Self { _private: () }
    }

    // -- Software inventory ------------------------------------------------

    /// Collect the list of installed programs.
    ///
    /// On Windows this reads from the registry key
    /// `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall` (and the
    /// corresponding WoW6432Node key for 32-bit applications on a 64-bit OS).
    ///
    /// On non-Windows platforms the method currently returns an empty `Vec`.
    pub fn collect_software(&self) -> Vec<InstalledProgram> {
        #[cfg(target_os = "windows")]
        {
            collect_software_windows()
        }
        #[cfg(not(target_os = "windows"))]
        {
            // TODO: Implement software inventory for Linux (dpkg/rpm/pacman)
            //       and macOS (system_profiler SPApplicationsDataType).
            Vec::new()
        }
    }

    // -- Driver inventory --------------------------------------------------

    /// Collect the list of loaded / installed drivers.
    ///
    /// On Windows this queries WMI `Win32_PnPSignedDriver` via PowerShell
    /// for full driver inventory including signing information.
    pub fn collect_drivers(&self) -> Vec<DriverInfo> {
        #[cfg(target_os = "windows")]
        {
            collect_drivers_windows()
        }
        #[cfg(not(target_os = "windows"))]
        {
            // TODO: On Linux, parse /proc/modules and modinfo for each module.
            // TODO: On macOS, use kextstat / system_profiler SPExtensionsDataType.
            Vec::new()
        }
    }

    // -- Startup entries ---------------------------------------------------

    /// Collect the list of startup / auto-run entries.
    ///
    /// On Windows this reads from:
    /// - Registry Run keys (HKLM and HKCU)
    pub fn collect_startup(&self) -> Vec<StartupEntry> {
        #[cfg(target_os = "windows")]
        {
            collect_startup_windows()
        }
        #[cfg(not(target_os = "windows"))]
        {
            // TODO: On Linux, scan ~/.config/autostart and systemd user units.
            // TODO: On macOS, scan ~/Library/LaunchAgents and /Library/LaunchAgents.
            Vec::new()
        }
    }

    // -- Service inventory -------------------------------------------------

    /// Collect the list of system services.
    ///
    /// On Windows this queries WMI `Win32_Service` via PowerShell.
    pub fn collect_services(&self) -> Vec<ServiceInfo> {
        #[cfg(target_os = "windows")]
        {
            collect_services_windows()
        }
        #[cfg(not(target_os = "windows"))]
        {
            // TODO: On Linux, enumerate systemd units via `systemctl list-units`.
            // TODO: On macOS, enumerate launchd services via `launchctl list`.
            Vec::new()
        }
    }

    // -- USB device inventory ----------------------------------------------

    /// Collect the list of attached USB devices.
    ///
    /// On Windows this would query WMI `Win32_USBHub` / `Win32_USBControllerDevice`
    /// or use SetupAPI.
    pub fn collect_usb_devices(&self) -> Vec<UsbDevice> {
        // TODO: On Windows, query WMI Win32_USBHub and Win32_PnPEntity for
        //       USB devices, or use the SetupAPI (cfgmgr32).
        // TODO: On Linux, parse /sys/bus/usb/devices or use libusb bindings.
        // TODO: On macOS, use IOKit / system_profiler SPUSBDataType.
        Vec::new()
    }

    // -- Monitor inventory -------------------------------------------------

    /// Collect information about connected display monitors.
    ///
    /// On Windows this would query WMI `WmiMonitorID`, `Win32_DesktopMonitor`,
    /// and `Win32_VideoController`, or use the EDID data from the registry.
    pub fn collect_monitors(&self) -> Vec<MonitorInfo> {
        // TODO: On Windows, read EDID blobs from
        //       HKLM\SYSTEM\CurrentControlSet\Enum\DISPLAY\*\*\Device Parameters
        //       and decode manufacturer, serial, physical size, etc.
        // TODO: On Linux, parse EDID via /sys/class/drm/*/edid or xrandr.
        // TODO: On macOS, use CoreGraphics / IOKit for display info.
        Vec::new()
    }

    // -- Audio endpoint inventory ------------------------------------------

    /// Collect the list of audio input/output endpoints.
    ///
    /// On Windows this would use the Windows Audio Session API (WASAPI) via
    /// the `windows` crate, or query WMI `Win32_SoundDevice`.
    pub fn collect_audio_endpoints(&self) -> Vec<AudioEndpoint> {
        // TODO: On Windows, use WASAPI IMMDeviceEnumerator to list audio
        //       endpoints with their properties (sample rate, channels, etc.).
        // TODO: On Linux, query PulseAudio / PipeWire / ALSA for device info.
        // TODO: On macOS, use CoreAudio to list audio devices.
        Vec::new()
    }

    // -- System events -----------------------------------------------------

    /// Collect recent system events from the OS event/log subsystem.
    ///
    /// `hours` limits how far back in time to look.
    ///
    /// On Windows this reads from the Windows Event Log via PowerShell
    /// `Get-WinEvent`, querying System and Application channels for the
    /// last `hours` hours.
    pub fn collect_system_events(&self, hours: u32) -> Vec<SystemEvent> {
        #[cfg(target_os = "windows")]
        {
            collect_system_events_windows(hours)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = hours;
            // TODO: On Linux, read from journalctl or /var/log/syslog.
            // TODO: On macOS, use the OSLog / unified logging system.
            Vec::new()
        }
    }

    // -- Environment variables ---------------------------------------------

    /// Collect all environment variables visible to the current process.
    ///
    /// This works on every platform since it reads from `std::env::vars()`.
    pub fn collect_env_vars(&self) -> Vec<EnvVar> {
        std::env::vars()
            .map(|(key, value)| EnvVar { key, value })
            .collect()
    }

    // -- Event summary -----------------------------------------------------

    /// Build an `EventSummary` from a slice of `SystemEvent`s by counting how
    /// many events fall into each severity level.
    pub fn get_event_summary(&self, events: &[SystemEvent]) -> EventSummary {
        let mut critical_count: u32 = 0;
        let mut error_count: u32 = 0;
        let mut warning_count: u32 = 0;
        let mut info_count: u32 = 0;

        for event in events {
            match event.level {
                EventLevel::Critical => critical_count += 1,
                EventLevel::Error => error_count += 1,
                EventLevel::Warning => warning_count += 1,
                EventLevel::Information => info_count += 1,
            }
        }

        // Derive the earliest timestamp from the events themselves, or fall
        // back to "now" when the slice is empty.
        let since = events
            .iter()
            .map(|e| e.timestamp)
            .min()
            .unwrap_or_else(Utc::now);

        EventSummary {
            critical_count,
            error_count,
            warning_count,
            info_count,
            since,
        }
    }
}

impl Default for InventoryCollector {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Windows-specific helpers
// ---------------------------------------------------------------------------

/// Read installed software from the Windows registry.
///
/// Attempts to open the well-known Uninstall keys under HKLM for both the
/// native and WoW6432Node paths, then iterates every sub-key to extract
/// program metadata.
///
/// Returns an empty `Vec` if the registry cannot be read (e.g. insufficient
/// permissions, or the `winreg` crate is not available).
#[cfg(target_os = "windows")]
fn collect_software_windows() -> Vec<InstalledProgram> {
    use std::collections::HashSet;

    // The winreg crate must be declared in Cargo.toml for this to compile.
    // If it is not present, this entire block is still gated behind
    // #[cfg(target_os = "windows")] so non-Windows builds are unaffected.
    let mut programs: Vec<InstalledProgram> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let registry_roots: &[(winreg::HKEY, &str, &str)] = &[
        (
            winreg::enums::HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            "x64",
        ),
        (
            winreg::enums::HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WoW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            "x86",
        ),
        (
            winreg::enums::HKEY_CURRENT_USER,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            "user",
        ),
    ];

    for &(hive, reg_path, arch_label) in registry_roots {
        let root_key = winreg::RegKey::predef(hive);
        let uninstall_key = match root_key.open_subkey_with_flags(reg_path, winreg::enums::KEY_READ) {
            Ok(key) => key,
            Err(_) => continue,
        };

        for subkey_name in uninstall_key.enum_keys().filter_map(Result::ok) {
            let subkey = match uninstall_key
                .open_subkey_with_flags(&subkey_name, winreg::enums::KEY_READ)
            {
                Ok(key) => key,
                Err(_) => continue,
            };

            // DisplayName is the minimum required field; skip entries without it.
            let name: String = match subkey.get_value("DisplayName") {
                Ok(v) => v,
                Err(_) => continue,
            };

            // De-duplicate across the registry hives.
            if seen.contains(&name) {
                continue;
            }
            seen.insert(name.clone());

            let version: String = subkey.get_value("DisplayVersion").unwrap_or_default();
            let publisher: Option<String> = subkey.get_value("Publisher").ok();
            let install_date: Option<String> = subkey.get_value("InstallDate").ok();
            let install_location: Option<String> = subkey.get_value("InstallLocation").ok();
            let uninstall_string: Option<String> = subkey.get_value("UninstallString").ok();

            let size_bytes: Option<u64> = subkey
                .get_value::<u32, _>("EstimatedSize")
                .ok()
                .map(|kb| kb as u64 * 1024);

            let architecture = Some(arch_label.to_string());

            let source = "registry".to_string();

            programs.push(InstalledProgram {
                name,
                version,
                publisher,
                install_date,
                install_location,
                uninstall_string,
                size_bytes,
                architecture,
                source,
            });
        }
    }

    // Sort alphabetically by name for deterministic output.
    programs.sort_by_key(|a| a.name.to_lowercase());
    programs
}

// ---------------------------------------------------------------------------
// Windows: Drivers via PowerShell + Win32_PnPSignedDriver
// ---------------------------------------------------------------------------

/// Collect driver information by running a PowerShell command that queries
/// WMI `Win32_PnPSignedDriver` and returns JSON.
///
/// Returns an empty `Vec` on any failure (PowerShell not found, bad JSON, etc.).
#[cfg(target_os = "windows")]
fn collect_drivers_windows() -> Vec<DriverInfo> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let ps_command = r#"Get-CimInstance Win32_PnPSignedDriver | Where-Object { $_.DeviceName -ne $null } | Select-Object DeviceName, DriverProviderName, DriverVersion, DriverDate, DeviceClass, InfName, IsSigned, Signer | ConvertTo-Json -Compress"#;

    let output = match Command::new("powershell")
        .args(["-NoProfile", "-Command", ps_command])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) => o,
        Err(_) => return Vec::new(),
    };

    if !output.status.success() {
        return Vec::new();
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stdout = stdout.trim();
    if stdout.is_empty() {
        return Vec::new();
    }

    // PowerShell returns a single object (not in array) when there is exactly
    // one result, and an array for multiple results. Normalize to an array.
    let items: Vec<serde_json::Value> = match serde_json::from_str::<serde_json::Value>(stdout) {
        Ok(serde_json::Value::Array(arr)) => arr,
        Ok(obj @ serde_json::Value::Object(_)) => vec![obj],
        _ => return Vec::new(),
    };

    let mut drivers: Vec<DriverInfo> = items
        .iter()
        .filter_map(|item| {
            let device_name = item.get("DeviceName")?.as_str().unwrap_or("").to_string();
            if device_name.is_empty() {
                return None;
            }

            let provider = item
                .get("DriverProviderName")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let version = item
                .get("DriverVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            // DriverDate comes as an ISO 8601 string from CIM (e.g.
            // "2024-01-15T00:00:00+00:00") or sometimes as a
            // "/Date(...)/" WMI-style timestamp. We store whatever
            // string we get; the caller can parse further if needed.
            let date = item.get("DriverDate").and_then(|v| match v {
                serde_json::Value::String(s) => {
                    if s.is_empty() {
                        None
                    } else {
                        Some(s.clone())
                    }
                }
                _ => None,
            });

            let device_class = item
                .get("DeviceClass")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let inf_path = item
                .get("InfName")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());

            let is_signed = item
                .get("IsSigned")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let signer = item
                .get("Signer")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());

            Some(DriverInfo {
                name: device_name.clone(),
                provider,
                version,
                date,
                device_class,
                device_name,
                inf_path,
                is_signed,
                signer,
            })
        })
        .collect();

    // Sort alphabetically by name for deterministic output.
    drivers.sort_by_key(|a| a.name.to_lowercase());
    drivers
}

// ---------------------------------------------------------------------------
// Windows: Services via PowerShell + Win32_Service
// ---------------------------------------------------------------------------

/// Collect service information by running a PowerShell command that queries
/// WMI `Win32_Service` and returns JSON.
///
/// Returns an empty `Vec` on any failure.
#[cfg(target_os = "windows")]
fn collect_services_windows() -> Vec<ServiceInfo> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let ps_command = r#"Get-CimInstance Win32_Service | Select-Object Name, DisplayName, State, StartMode, PathName, StartName, ProcessId | ConvertTo-Json -Compress"#;

    let output = match Command::new("powershell")
        .args(["-NoProfile", "-Command", ps_command])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) => o,
        Err(_) => return Vec::new(),
    };

    if !output.status.success() {
        return Vec::new();
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stdout = stdout.trim();
    if stdout.is_empty() {
        return Vec::new();
    }

    let items: Vec<serde_json::Value> = match serde_json::from_str::<serde_json::Value>(stdout) {
        Ok(serde_json::Value::Array(arr)) => arr,
        Ok(obj @ serde_json::Value::Object(_)) => vec![obj],
        _ => return Vec::new(),
    };

    let mut services: Vec<ServiceInfo> = items
        .iter()
        .filter_map(|item| {
            let name = item.get("Name")?.as_str().unwrap_or("").to_string();
            if name.is_empty() {
                return None;
            }

            let display_name = item
                .get("DisplayName")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let status = item
                .get("State")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown")
                .to_string();

            let start_type = item
                .get("StartMode")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown")
                .to_string();

            let executable_path = item
                .get("PathName")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());

            let account = item
                .get("StartName")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());

            // ProcessId from WMI is a number. It can be 0 for stopped
            // services; we treat 0 as None for clarity.
            let pid = item.get("ProcessId").and_then(|v| {
                let id = v.as_u64().or_else(|| v.as_i64().map(|i| i as u64))?;
                if id == 0 {
                    None
                } else {
                    Some(id as u32)
                }
            });

            // memory_bytes is not easily available from Win32_Service.
            let memory_bytes: Option<u64> = None;

            Some(ServiceInfo {
                name,
                display_name,
                status,
                start_type,
                executable_path,
                account,
                pid,
                memory_bytes,
            })
        })
        .collect();

    // Sort alphabetically by name for deterministic output.
    services.sort_by_key(|a| a.name.to_lowercase());
    services
}

// ---------------------------------------------------------------------------
// Windows: Startup entries via winreg
// ---------------------------------------------------------------------------

/// Collect startup/auto-run entries by reading the Registry Run keys under
/// both HKLM and HKCU.
///
/// Returns an empty `Vec` on any failure.
#[cfg(target_os = "windows")]
fn collect_startup_windows() -> Vec<StartupEntry> {
    let mut entries: Vec<StartupEntry> = Vec::new();

    let reg_path = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";

    // (predefined root key, human-readable location label)
    let roots: &[(winreg::RegKey, &str)] = &[
        (
            winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE),
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
        ),
        (
            winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER),
            r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
        ),
    ];

    for (root_key, location_label) in roots {
        let run_key = match root_key.open_subkey_with_flags(reg_path, winreg::enums::KEY_READ) {
            Ok(key) => key,
            Err(_) => continue,
        };

        for value_result in run_key.enum_values() {
            let (name, value) = match value_result {
                Ok(pair) => pair,
                Err(_) => continue,
            };

            // Skip the default (unnamed) value.
            if name.is_empty() {
                continue;
            }

            let command = value.to_string();

            entries.push(StartupEntry {
                name,
                command,
                location: location_label.to_string(),
                enabled: true,
                publisher: None,
            });
        }
    }

    // Sort alphabetically by name for deterministic output.
    entries.sort_by_key(|a| a.name.to_lowercase());
    entries
}

// ---------------------------------------------------------------------------
// Windows: System events via PowerShell + Get-WinEvent
// ---------------------------------------------------------------------------

/// Collect recent system events by running a PowerShell command that queries
/// the Windows Event Log via `Get-WinEvent`.
///
/// `hours` controls how far back to look. At most 50 events are returned.
///
/// Returns an empty `Vec` on any failure.
#[cfg(target_os = "windows")]
fn collect_system_events_windows(hours: u32) -> Vec<SystemEvent> {
    use chrono::DateTime;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let ps_command = format!(
        r#"Get-WinEvent -FilterHashtable @{{LogName='System','Application'; Level=1,2,3,4; StartTime=(Get-Date).AddHours(-{hours})}} -MaxEvents 50 -ErrorAction SilentlyContinue | Select-Object TimeCreated, ProviderName, Id, LevelDisplayName, Message | ConvertTo-Json -Compress"#
    );

    let output = match Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps_command])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) => o,
        Err(_) => return Vec::new(),
    };

    if !output.status.success() {
        return Vec::new();
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stdout = stdout.trim();
    if stdout.is_empty() {
        return Vec::new();
    }

    let items: Vec<serde_json::Value> = match serde_json::from_str::<serde_json::Value>(stdout) {
        Ok(serde_json::Value::Array(arr)) => arr,
        Ok(obj @ serde_json::Value::Object(_)) => vec![obj],
        _ => return Vec::new(),
    };

    let mut events: Vec<SystemEvent> = items
        .iter()
        .filter_map(|item| {
            let provider_name = item
                .get("ProviderName")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown")
                .to_string();

            // TimeCreated can come as a string (ISO 8601) or as a
            // "/Date(millis)/" WMI-style representation.
            let timestamp = item.get("TimeCreated").and_then(|v| match v {
                serde_json::Value::String(s) => {
                    // Try standard ISO 8601 parsing first.
                    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
                        return Some(dt.with_timezone(&Utc));
                    }
                    // Try the "/Date(millis)/" or "/Date(millis-offset)/" format.
                    if s.starts_with("/Date(") && s.ends_with(")/") {
                        let inner = &s[6..s.len() - 2];
                        let millis_str = inner
                            .find(['+', '-'])
                            .filter(|&idx| idx > 0)
                            .map(|idx| &inner[..idx])
                            .unwrap_or(inner);
                        if let Ok(millis) = millis_str.parse::<i64>() {
                            return DateTime::from_timestamp_millis(millis)
                                .map(|dt| dt.with_timezone(&Utc));
                        }
                    }
                    // Try a more lenient parse via chrono's NaiveDateTime.
                    if let Ok(ndt) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f") {
                        return Some(ndt.and_utc());
                    }
                    if let Ok(ndt) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S") {
                        return Some(ndt.and_utc());
                    }
                    None
                }
                serde_json::Value::Number(n) => {
                    // Might be epoch millis directly.
                    let millis = n.as_i64()?;
                    DateTime::from_timestamp_millis(millis).map(|dt| dt.with_timezone(&Utc))
                }
                _ => None,
            })?;

            let event_id = item.get("Id").and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_i64().map(|i| i as u64))
                    .map(|n| n as u32)
            });

            let level_str = item
                .get("LevelDisplayName")
                .and_then(|v| v.as_str())
                .unwrap_or("Information");

            let level = EventLevel::parse_str(level_str);

            let message = item
                .get("Message")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            Some(SystemEvent {
                timestamp,
                source: provider_name.clone(),
                event_id,
                level,
                category: "System".to_string(),
                message,
                provider: Some(provider_name),
            })
        })
        .collect();

    // Sort by timestamp descending (most recent first) for events.
    events.sort_by_key(|a| std::cmp::Reverse(a.timestamp));
    events
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn test_new_creates_instance() {
        let collector = InventoryCollector::new();
        // Simply verify it can be created without panicking.
        let _ = collector;
    }

    #[test]
    fn test_default_creates_instance() {
        let collector = InventoryCollector::default();
        let _ = collector;
    }

    #[test]
    fn test_collect_env_vars_returns_non_empty() {
        let collector = InventoryCollector::new();
        let vars = collector.collect_env_vars();
        // Every process has at least PATH / Path.
        assert!(!vars.is_empty(), "Expected at least one environment variable");
    }

    #[test]
    fn test_collect_env_vars_contains_path() {
        let collector = InventoryCollector::new();
        let vars = collector.collect_env_vars();
        let has_path = vars.iter().any(|v| v.key.eq_ignore_ascii_case("PATH"));
        assert!(has_path, "Expected PATH to be present in env vars");
    }

    #[test]
    fn test_get_event_summary_empty() {
        let collector = InventoryCollector::new();
        let summary = collector.get_event_summary(&[]);
        assert_eq!(summary.critical_count, 0);
        assert_eq!(summary.error_count, 0);
        assert_eq!(summary.warning_count, 0);
        assert_eq!(summary.info_count, 0);
    }

    #[test]
    fn test_get_event_summary_counts() {
        let collector = InventoryCollector::new();
        let now = Utc::now();

        let events = vec![
            SystemEvent {
                timestamp: now,
                source: "test".into(),
                event_id: Some(1),
                level: EventLevel::Critical,
                category: "test".into(),
                message: "critical event".into(),
                provider: None,
            },
            SystemEvent {
                timestamp: now,
                source: "test".into(),
                event_id: Some(2),
                level: EventLevel::Error,
                category: "test".into(),
                message: "error event".into(),
                provider: None,
            },
            SystemEvent {
                timestamp: now,
                source: "test".into(),
                event_id: Some(3),
                level: EventLevel::Error,
                category: "test".into(),
                message: "another error".into(),
                provider: None,
            },
            SystemEvent {
                timestamp: now,
                source: "test".into(),
                event_id: Some(4),
                level: EventLevel::Warning,
                category: "test".into(),
                message: "warning event".into(),
                provider: None,
            },
            SystemEvent {
                timestamp: now,
                source: "test".into(),
                event_id: Some(5),
                level: EventLevel::Information,
                category: "test".into(),
                message: "info event".into(),
                provider: None,
            },
            SystemEvent {
                timestamp: now,
                source: "test".into(),
                event_id: Some(6),
                level: EventLevel::Information,
                category: "test".into(),
                message: "another info".into(),
                provider: None,
            },
            SystemEvent {
                timestamp: now,
                source: "test".into(),
                event_id: Some(7),
                level: EventLevel::Information,
                category: "test".into(),
                message: "yet another info".into(),
                provider: None,
            },
        ];

        let summary = collector.get_event_summary(&events);
        assert_eq!(summary.critical_count, 1);
        assert_eq!(summary.error_count, 2);
        assert_eq!(summary.warning_count, 1);
        assert_eq!(summary.info_count, 3);
        assert_eq!(summary.since, now);
    }

    #[test]
    fn test_get_event_summary_since_picks_earliest() {
        let collector = InventoryCollector::new();
        let now = Utc::now();
        let earlier = now - chrono::Duration::hours(2);

        let events = vec![
            SystemEvent {
                timestamp: now,
                source: "test".into(),
                event_id: None,
                level: EventLevel::Information,
                category: "test".into(),
                message: "recent".into(),
                provider: None,
            },
            SystemEvent {
                timestamp: earlier,
                source: "test".into(),
                event_id: None,
                level: EventLevel::Warning,
                category: "test".into(),
                message: "older".into(),
                provider: None,
            },
        ];

        let summary = collector.get_event_summary(&events);
        assert_eq!(summary.since, earlier);
    }

    /// On non-Windows, the collectors that have not been implemented return
    /// empty vectors. On Windows, drivers/services/startup/events may return
    /// real data, so we only assert the stubs that are empty on ALL platforms.
    #[test]
    fn test_stub_methods_return_empty() {
        let collector = InventoryCollector::new();

        // These are still stubs on every platform.
        assert!(collector.collect_usb_devices().is_empty());
        assert!(collector.collect_monitors().is_empty());
        assert!(collector.collect_audio_endpoints().is_empty());

        // On non-Windows, drivers/services/startup/events are also stubs.
        #[cfg(not(target_os = "windows"))]
        {
            assert!(collector.collect_drivers().is_empty());
            assert!(collector.collect_startup().is_empty());
            assert!(collector.collect_services().is_empty());
            assert!(collector.collect_system_events(24).is_empty());
        }
    }
}
