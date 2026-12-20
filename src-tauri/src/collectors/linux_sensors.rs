use crate::SensorReading;
#[cfg(target_os = "linux")]
use crate::{SensorCategory, SensorStatus};
use chrono::{DateTime, Utc};

pub struct LinuxSensorCollector;

impl Default for LinuxSensorCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxSensorCollector {
    pub fn new() -> Self { Self }

    #[cfg(target_os = "linux")]
    pub fn collect_extended_sensors(&self, timestamp: DateTime<Utc>) -> Vec<SensorReading> {
        let mut sensors = Vec::new();
        let hwmon_dir = std::path::Path::new("/sys/class/hwmon");

        if let Ok(entries) = std::fs::read_dir(hwmon_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let chip_name = Self::read_file(&path.join("name"))
                    .unwrap_or_else(|| "unknown".into());

                // Voltages (inN_input, millivolts)
                for n in 0..16 {
                    let key = format!("in{n}_input");
                    if let Some(mv) = Self::read_file_f64(&path.join(&key)) {
                        let volts = mv / 1000.0;
                        let label = Self::read_file(&path.join(format!("in{n}_label")))
                            .unwrap_or_else(|| format!("{chip_name} Vin{n}"));
                        sensors.push(SensorReading {
                            timestamp,
                            sensor_id: format!("voltage_{chip_name}_{n}"),
                            label,
                            category: SensorCategory::Voltage,
                            value: volts,
                            unit: "V".into(),
                            min_value: Self::read_file_f64(&path.join(format!("in{n}_min"))).map(|v| v / 1000.0),
                            max_value: Self::read_file_f64(&path.join(format!("in{n}_max"))).map(|v| v / 1000.0),
                            critical_threshold: None,
                            status: SensorStatus::Normal,
                        });
                    }
                }

                // Fan Speeds (fanN_input, RPM)
                for n in 1..9 {
                    let key = format!("fan{n}_input");
                    if let Some(rpm) = Self::read_file_f64(&path.join(&key)) {
                        let label = Self::read_file(&path.join(format!("fan{n}_label")))
                            .unwrap_or_else(|| format!("{chip_name} Fan{n}"));
                        sensors.push(SensorReading {
                            timestamp,
                            sensor_id: format!("fan_{chip_name}_{n}"),
                            label,
                            category: SensorCategory::FanSpeed,
                            value: rpm,
                            unit: "RPM".into(),
                            min_value: Self::read_file_f64(&path.join(format!("fan{n}_min"))),
                            max_value: Self::read_file_f64(&path.join(format!("fan{n}_max"))),
                            critical_threshold: None,
                            status: SensorStatus::Normal,
                        });
                    }
                }

                // Power (powerN_input, microwatts)
                for n in 1..5 {
                    let key = format!("power{n}_input");
                    if let Some(uw) = Self::read_file_f64(&path.join(&key)) {
                        let watts = uw / 1_000_000.0;
                        let label = Self::read_file(&path.join(format!("power{n}_label")))
                            .unwrap_or_else(|| format!("{chip_name} Power{n}"));
                        sensors.push(SensorReading {
                            timestamp,
                            sensor_id: format!("power_{chip_name}_{n}"),
                            label,
                            category: SensorCategory::Power,
                            value: watts,
                            unit: "W".into(),
                            min_value: None,
                            max_value: Self::read_file_f64(&path.join(format!("power{n}_cap"))).map(|v| v / 1_000_000.0),
                            critical_threshold: None,
                            status: SensorStatus::Normal,
                        });
                    }
                }
            }
        }
        sensors
    }

    #[cfg(not(target_os = "linux"))]
    pub fn collect_extended_sensors(&self, _timestamp: DateTime<Utc>) -> Vec<SensorReading> {
        Vec::new()
    }

    #[cfg(target_os = "linux")]
    fn read_file(path: &std::path::Path) -> Option<String> {
        std::fs::read_to_string(path).ok().map(|s| s.trim().to_string())
    }

    #[cfg(target_os = "linux")]
    fn read_file_f64(path: &std::path::Path) -> Option<f64> {
        Self::read_file(path)?.parse::<f64>().ok()
    }
}
