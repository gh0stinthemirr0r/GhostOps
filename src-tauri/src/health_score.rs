use crate::*;
use chrono::Utc;

/// Engine that computes a composite endpoint health score (0-100)
/// from live system telemetry, broken down by subsystem.
pub struct HealthScoreEngine {
    weights: SubsystemWeightConfig,
}

impl HealthScoreEngine {
    pub fn new(weights: SubsystemWeightConfig) -> Self {
        Self { weights }
    }

    pub fn update_weights(&mut self, weights: SubsystemWeightConfig) {
        self.weights = weights;
    }

    /// Compute a full endpoint health score from the given snapshot.
    pub fn compute(&self, snapshot: &SystemSnapshot) -> EndpointHealthScore {
        let mut factors: Vec<HealthFactor> = Vec::new();

        // ── CPU ──
        let cpu = self.score_cpu(&snapshot.cpu_metrics, &mut factors);

        // ── GPU ──
        let gpu = self.score_gpu(&snapshot.gpu_metrics, &mut factors);

        // ── Memory ──
        let memory = self.score_memory(&snapshot.memory, &mut factors);

        // ── Storage ──
        let storage = self.score_storage(&snapshot.disk_metrics, &mut factors);

        // ── Network ──
        let network = self.score_network(&snapshot.network_metrics, &mut factors);

        // ── Thermal (sensors) ──
        let thermal = self.score_thermal(&snapshot.sensors, &mut factors);

        // ── Battery (optional) ──
        let battery = snapshot
            .battery
            .as_ref()
            .map(|b| self.score_battery(b, &mut factors));

        // ── Weighted aggregate ──
        let (overall, subsystem_map) =
            self.aggregate(cpu, gpu, memory, storage, network, thermal, battery);

        let grade = HealthGrade::from_score(overall);

        EndpointHealthScore {
            overall,
            grade,
            subsystems: subsystem_map,
            factors,
            timestamp: Utc::now(),
        }
    }

    // ────────────────────────────────────────────────────────────────────
    // Subsystem scorers
    // ────────────────────────────────────────────────────────────────────

    fn score_cpu(
        &self,
        cpu: &CpuMetrics,
        factors: &mut Vec<HealthFactor>,
    ) -> SubsystemScore {
        let mut score: f32 = 100.0;
        let usage = cpu.global_usage_percent;

        // Usage penalty: ramp from 0 at 50% to 40 at 100%
        if usage > 50.0 {
            let penalty = ((usage - 50.0) / 50.0) * 55.0;
            score -= penalty;
            if usage > 80.0 {
                factors.push(HealthFactor {
                    subsystem: "cpu".into(),
                    issue: format!("High CPU usage: {usage:.1}%"),
                    impact: penalty,
                    severity: if usage > 95.0 {
                        AlertSeverity::Critical
                    } else {
                        AlertSeverity::Warning
                    },
                });
            }
        }

        // Temperature penalty
        if let Some(temp) = cpu.temperature_celsius {
            if temp > 90.0 {
                let penalty = 15.0 + ((temp - 90.0) / 20.0).min(1.0) * 30.0;
                score -= penalty;
                factors.push(HealthFactor {
                    subsystem: "cpu".into(),
                    issue: format!("Critical CPU temperature: {temp:.0}\u{00b0}C"),
                    impact: penalty,
                    severity: AlertSeverity::Critical,
                });
            } else if temp > 80.0 {
                let penalty = ((temp - 80.0) / 10.0) * 15.0;
                score -= penalty;
                factors.push(HealthFactor {
                    subsystem: "cpu".into(),
                    issue: format!("Elevated CPU temperature: {temp:.0}\u{00b0}C"),
                    impact: penalty,
                    severity: AlertSeverity::Warning,
                });
            }
        }

        // Throttle penalty
        if cpu.throttle_detected {
            score -= 15.0;
            factors.push(HealthFactor {
                subsystem: "cpu".into(),
                issue: "CPU thermal throttling detected".into(),
                impact: 15.0,
                severity: AlertSeverity::Critical,
            });
        }

        score = score.clamp(0.0, 100.0);
        let status = score_to_status(score);

        SubsystemScore {
            score,
            weight: self.weights.cpu,
            status,
            primary_metric: "global_usage_percent".into(),
            primary_value: usage as f64,
        }
    }

    fn score_gpu(
        &self,
        gpus: &[GpuMetrics],
        factors: &mut Vec<HealthFactor>,
    ) -> SubsystemScore {
        if gpus.is_empty() {
            // No GPU data — report a neutral score
            return SubsystemScore {
                score: 100.0,
                weight: self.weights.gpu,
                status: SensorStatus::Normal,
                primary_metric: "gpu_usage_percent".into(),
                primary_value: 0.0,
            };
        }

        // Score against the worst-case GPU
        let mut worst_score: f32 = 100.0;
        let mut worst_usage: f32 = 0.0;

        for gpu in gpus {
            let mut s: f32 = 100.0;
            let usage = gpu.gpu_usage_percent;
            if usage > worst_usage {
                worst_usage = usage;
            }

            // Usage penalty: ramp from 0 at 50% to 35 at 100%
            if usage > 50.0 {
                let penalty = ((usage - 50.0) / 50.0) * 35.0;
                s -= penalty;
                if usage > 90.0 {
                    factors.push(HealthFactor {
                        subsystem: "gpu".into(),
                        issue: format!("High GPU usage: {usage:.1}%"),
                        impact: penalty,
                        severity: AlertSeverity::Warning,
                    });
                }
            }

            // Temperature penalty
            let temp = gpu.temperature_celsius;
            if temp > 90.0 {
                let penalty = ((temp - 90.0) / 20.0).min(1.0) * 30.0;
                s -= penalty;
                factors.push(HealthFactor {
                    subsystem: "gpu".into(),
                    issue: format!("Critical GPU temperature: {temp:.0}\u{00b0}C"),
                    impact: penalty,
                    severity: AlertSeverity::Critical,
                });
            } else if temp > 80.0 {
                let penalty = ((temp - 80.0) / 10.0) * 15.0;
                s -= penalty;
                factors.push(HealthFactor {
                    subsystem: "gpu".into(),
                    issue: format!("Elevated GPU temperature: {temp:.0}\u{00b0}C"),
                    impact: penalty,
                    severity: AlertSeverity::Warning,
                });
            }

            // VRAM pressure penalty (>90% utilization)
            if gpu.vram_total_mb > 0 {
                let vram_pct = (gpu.vram_used_mb as f32 / gpu.vram_total_mb as f32) * 100.0;
                if vram_pct > 90.0 {
                    let penalty = ((vram_pct - 90.0) / 10.0) * 20.0;
                    s -= penalty;
                    factors.push(HealthFactor {
                        subsystem: "gpu".into(),
                        issue: format!("VRAM pressure: {vram_pct:.1}% used"),
                        impact: penalty,
                        severity: if vram_pct > 97.0 {
                            AlertSeverity::Critical
                        } else {
                            AlertSeverity::Warning
                        },
                    });
                }
            }

            if s < worst_score {
                worst_score = s;
            }
        }

        worst_score = worst_score.clamp(0.0, 100.0);
        let status = score_to_status(worst_score);

        SubsystemScore {
            score: worst_score,
            weight: self.weights.gpu,
            status,
            primary_metric: "gpu_usage_percent".into(),
            primary_value: worst_usage as f64,
        }
    }

    fn score_memory(
        &self,
        mem: &MemoryMetrics,
        factors: &mut Vec<HealthFactor>,
    ) -> SubsystemScore {
        let mut score: f32 = 100.0;
        let usage = mem.usage_percent;

        // Usage penalty: ramp starting at 60%, steeper past 85%
        if usage > 60.0 {
            let base_penalty = ((usage - 60.0) / 40.0) * 25.0;
            score -= base_penalty;

            if usage > 85.0 {
                let extra = ((usage - 85.0) / 15.0) * 25.0;
                score -= extra;
                factors.push(HealthFactor {
                    subsystem: "memory".into(),
                    issue: format!("High memory usage: {usage:.1}%"),
                    impact: base_penalty + extra,
                    severity: if usage > 95.0 {
                        AlertSeverity::Critical
                    } else {
                        AlertSeverity::Warning
                    },
                });
            }
        }

        // Swap usage penalty
        let swap = mem.swap_usage_percent;
        if swap > 10.0 {
            let penalty = ((swap - 10.0) / 90.0) * 20.0;
            score -= penalty;
            factors.push(HealthFactor {
                subsystem: "memory".into(),
                issue: format!("Swap usage elevated: {swap:.1}%"),
                impact: penalty,
                severity: if swap > 50.0 {
                    AlertSeverity::Warning
                } else {
                    AlertSeverity::Info
                },
            });
        }

        score = score.clamp(0.0, 100.0);
        let status = score_to_status(score);

        SubsystemScore {
            score,
            weight: self.weights.memory,
            status,
            primary_metric: "usage_percent".into(),
            primary_value: usage as f64,
        }
    }

    fn score_storage(
        &self,
        disks: &[DiskMetrics],
        factors: &mut Vec<HealthFactor>,
    ) -> SubsystemScore {
        if disks.is_empty() {
            return SubsystemScore {
                score: 100.0,
                weight: self.weights.storage,
                status: SensorStatus::Normal,
                primary_metric: "disk_usage_percent".into(),
                primary_value: 0.0,
            };
        }

        let mut worst_score: f32 = 100.0;
        let mut worst_usage: f32 = 0.0;

        for disk in disks {
            let mut s: f32 = 100.0;
            let usage = disk.usage_percent;
            if usage > worst_usage {
                worst_usage = usage;
            }

            // Capacity penalty: ramp from 0 at 70% to 50 at 100%
            if usage > 70.0 {
                let penalty = ((usage - 70.0) / 30.0) * 50.0;
                s -= penalty;

                if usage > 90.0 {
                    factors.push(HealthFactor {
                        subsystem: "storage".into(),
                        issue: format!(
                            "Disk '{}' critically full: {usage:.1}%",
                            disk.disk_name
                        ),
                        impact: penalty,
                        severity: AlertSeverity::Critical,
                    });
                } else if usage > 80.0 {
                    factors.push(HealthFactor {
                        subsystem: "storage".into(),
                        issue: format!(
                            "Disk '{}' usage high: {usage:.1}%",
                            disk.disk_name
                        ),
                        impact: penalty,
                        severity: AlertSeverity::Warning,
                    });
                }
            }

            // Temperature penalty for disks that report it
            if let Some(temp) = disk.temperature_celsius {
                if temp > 55.0 {
                    let penalty = ((temp - 55.0) / 15.0).min(1.0) * 15.0;
                    s -= penalty;
                    factors.push(HealthFactor {
                        subsystem: "storage".into(),
                        issue: format!(
                            "Disk '{}' temperature elevated: {temp:.0}\u{00b0}C",
                            disk.disk_name
                        ),
                        impact: penalty,
                        severity: if temp > 65.0 {
                            AlertSeverity::Critical
                        } else {
                            AlertSeverity::Warning
                        },
                    });
                }
            }

            // SMART status penalty
            if let Some(ref smart) = disk.smart_status {
                match smart {
                    SmartStatus::Warning => {
                        s -= 15.0;
                        factors.push(HealthFactor {
                            subsystem: "storage".into(),
                            issue: format!(
                                "Disk '{}' SMART warning",
                                disk.disk_name
                            ),
                            impact: 15.0,
                            severity: AlertSeverity::Warning,
                        });
                    }
                    SmartStatus::Critical => {
                        s -= 35.0;
                        factors.push(HealthFactor {
                            subsystem: "storage".into(),
                            issue: format!(
                                "Disk '{}' SMART critical — imminent failure risk",
                                disk.disk_name
                            ),
                            impact: 35.0,
                            severity: AlertSeverity::Critical,
                        });
                    }
                    _ => {}
                }
            }

            if s < worst_score {
                worst_score = s;
            }
        }

        worst_score = worst_score.clamp(0.0, 100.0);
        let status = score_to_status(worst_score);

        SubsystemScore {
            score: worst_score,
            weight: self.weights.storage,
            status,
            primary_metric: "disk_usage_percent".into(),
            primary_value: worst_usage as f64,
        }
    }

    fn score_network(
        &self,
        nets: &[NetworkMetrics],
        factors: &mut Vec<HealthFactor>,
    ) -> SubsystemScore {
        if nets.is_empty() {
            return SubsystemScore {
                score: 100.0,
                weight: self.weights.network,
                status: SensorStatus::Normal,
                primary_metric: "error_rate".into(),
                primary_value: 0.0,
            };
        }

        let mut worst_score: f32 = 100.0;
        let mut worst_error_rate: f64 = 0.0;

        for net in nets {
            let mut s: f32 = 100.0;

            // Error rate: (errors_in + errors_out) / max(1, packets_sent + packets_received)
            let total_packets = net.packets_sent.saturating_add(net.packets_received).max(1) as f64;
            let total_errors = net.errors_in.saturating_add(net.errors_out) as f64;
            let error_rate = (total_errors / total_packets) * 100.0;

            if error_rate > worst_error_rate {
                worst_error_rate = error_rate;
            }

            // Error rate penalty: ramp from 0 at 0.1% to 50 at 5%+
            if error_rate > 0.1 {
                let penalty = ((error_rate - 0.1) / 4.9).min(1.0) as f32 * 50.0;
                s -= penalty;
                factors.push(HealthFactor {
                    subsystem: "network".into(),
                    issue: format!(
                        "Network errors on '{}': {error_rate:.2}%",
                        net.interface_name
                    ),
                    impact: penalty,
                    severity: if error_rate > 2.0 {
                        AlertSeverity::Critical
                    } else {
                        AlertSeverity::Warning
                    },
                });
            }

            // Bandwidth saturation penalty (if reported)
            if let Some(bw) = net.bandwidth_usage_percent {
                if bw > 85.0 {
                    let penalty = ((bw - 85.0) / 15.0) * 20.0;
                    s -= penalty;
                    factors.push(HealthFactor {
                        subsystem: "network".into(),
                        issue: format!(
                            "Bandwidth saturation on '{}': {bw:.1}%",
                            net.interface_name
                        ),
                        impact: penalty,
                        severity: AlertSeverity::Warning,
                    });
                }
            }

            if s < worst_score {
                worst_score = s;
            }
        }

        worst_score = worst_score.clamp(0.0, 100.0);
        let status = score_to_status(worst_score);

        SubsystemScore {
            score: worst_score,
            weight: self.weights.network,
            status,
            primary_metric: "error_rate".into(),
            primary_value: worst_error_rate,
        }
    }

    fn score_thermal(
        &self,
        sensors: &[SensorReading],
        factors: &mut Vec<HealthFactor>,
    ) -> SubsystemScore {
        // Only consider temperature sensors
        let temp_sensors: Vec<&SensorReading> = sensors
            .iter()
            .filter(|s| s.category == SensorCategory::Temperature)
            .collect();

        if temp_sensors.is_empty() {
            return SubsystemScore {
                score: 100.0,
                weight: self.weights.thermal,
                status: SensorStatus::Normal,
                primary_metric: "worst_sensor_ratio".into(),
                primary_value: 0.0,
            };
        }

        let mut worst_score: f32 = 100.0;
        let mut worst_ratio: f64 = 0.0;

        for sensor in &temp_sensors {
            let mut s: f32 = 100.0;

            // If we have a critical threshold, score relative to it
            if let Some(crit) = sensor.critical_threshold {
                if crit > 0.0 {
                    let ratio = sensor.value / crit;
                    if ratio > worst_ratio {
                        worst_ratio = ratio;
                    }

                    // Penalty ramps from 0 at 70% of critical to 50 at 100%+
                    if ratio > 0.7 {
                        let penalty = ((ratio - 0.7) / 0.3).min(1.0) as f32 * 50.0;
                        s -= penalty;

                        if ratio >= 1.0 {
                            factors.push(HealthFactor {
                                subsystem: "thermal".into(),
                                issue: format!(
                                    "Sensor '{}' at/above critical: {:.1}\u{00b0}C (threshold {:.0}\u{00b0}C)",
                                    sensor.label, sensor.value, crit
                                ),
                                impact: penalty,
                                severity: AlertSeverity::Critical,
                            });
                        } else if ratio > 0.85 {
                            factors.push(HealthFactor {
                                subsystem: "thermal".into(),
                                issue: format!(
                                    "Sensor '{}' approaching critical: {:.1}\u{00b0}C (threshold {:.0}\u{00b0}C)",
                                    sensor.label, sensor.value, crit
                                ),
                                impact: penalty,
                                severity: AlertSeverity::Warning,
                            });
                        }
                    }
                }
            } else {
                // No critical threshold defined — fall back to absolute thresholds
                let temp = sensor.value;
                if temp > 95.0 {
                    let penalty = ((temp - 95.0) / 15.0).min(1.0) as f32 * 40.0;
                    s -= penalty;
                    factors.push(HealthFactor {
                        subsystem: "thermal".into(),
                        issue: format!(
                            "Sensor '{}' very hot: {temp:.1}\u{00b0}C (no threshold defined)",
                            sensor.label
                        ),
                        impact: penalty,
                        severity: AlertSeverity::Critical,
                    });
                } else if temp > 80.0 {
                    let penalty = ((temp - 80.0) / 15.0) as f32 * 15.0;
                    s -= penalty;
                    factors.push(HealthFactor {
                        subsystem: "thermal".into(),
                        issue: format!(
                            "Sensor '{}' warm: {temp:.1}\u{00b0}C",
                            sensor.label
                        ),
                        impact: penalty,
                        severity: AlertSeverity::Warning,
                    });
                }
            }

            // Also penalise sensors already marked Critical / Warning by the collector
            match sensor.status {
                SensorStatus::Critical => {
                    s -= 20.0;
                }
                SensorStatus::Warning => {
                    s -= 8.0;
                }
                _ => {}
            }

            if s < worst_score {
                worst_score = s;
            }
        }

        worst_score = worst_score.clamp(0.0, 100.0);
        let status = score_to_status(worst_score);

        SubsystemScore {
            score: worst_score,
            weight: self.weights.thermal,
            status,
            primary_metric: "worst_sensor_ratio".into(),
            primary_value: worst_ratio,
        }
    }

    fn score_battery(
        &self,
        bat: &BatteryInfo,
        factors: &mut Vec<HealthFactor>,
    ) -> SubsystemScore {
        let mut score: f32 = 100.0;
        let charge = bat.charge_percent;

        // Low charge penalty: ramp from 0 at 30% to 50 at 0%
        if charge < 30.0 {
            let penalty = ((30.0 - charge) / 30.0) * 50.0;
            score -= penalty;
            factors.push(HealthFactor {
                subsystem: "battery".into(),
                issue: format!("Low battery charge: {charge:.0}%"),
                impact: penalty,
                severity: if charge < 10.0 {
                    AlertSeverity::Critical
                } else {
                    AlertSeverity::Warning
                },
            });
        }

        // Degraded health penalty: ramp from 0 at 80% health to 30 at 0% health
        if let Some(health) = bat.health_percent {
            if health < 80.0 {
                let penalty = ((80.0 - health) / 80.0) * 30.0;
                score -= penalty;
                factors.push(HealthFactor {
                    subsystem: "battery".into(),
                    issue: format!("Degraded battery health: {health:.0}%"),
                    impact: penalty,
                    severity: if health < 50.0 {
                        AlertSeverity::Critical
                    } else {
                        AlertSeverity::Warning
                    },
                });
            }
        }

        // High cycle count penalty
        if let Some(cycles) = bat.cycle_count {
            if cycles > 800 {
                let penalty = ((cycles as f32 - 800.0) / 200.0).min(1.0) * 10.0;
                score -= penalty;
                factors.push(HealthFactor {
                    subsystem: "battery".into(),
                    issue: format!("High battery cycle count: {cycles}"),
                    impact: penalty,
                    severity: if cycles > 1000 {
                        AlertSeverity::Warning
                    } else {
                        AlertSeverity::Info
                    },
                });
            }
        }

        score = score.clamp(0.0, 100.0);
        let status = score_to_status(score);

        SubsystemScore {
            score,
            weight: self.weights.battery,
            status,
            primary_metric: "charge_percent".into(),
            primary_value: charge as f64,
        }
    }

    // ────────────────────────────────────────────────────────────────────
    // Aggregation
    // ────────────────────────────────────────────────────────────────────

    #[allow(clippy::too_many_arguments)]
    fn aggregate(
        &self,
        mut cpu: SubsystemScore,
        mut gpu: SubsystemScore,
        mut memory: SubsystemScore,
        mut storage: SubsystemScore,
        mut network: SubsystemScore,
        mut thermal: SubsystemScore,
        battery: Option<SubsystemScore>,
    ) -> (f32, SubsystemHealthMap) {
        // Collect active weights and scores
        let mut weighted_sum: f32 = 0.0;
        let mut total_weight: f32 = 0.0;

        let entries: Vec<(f32, f32)> = if let Some(ref bat) = battery {
            vec![
                (cpu.score, self.weights.cpu),
                (gpu.score, self.weights.gpu),
                (memory.score, self.weights.memory),
                (storage.score, self.weights.storage),
                (network.score, self.weights.network),
                (thermal.score, self.weights.thermal),
                (bat.score, self.weights.battery),
            ]
        } else {
            // No battery — redistribute battery weight proportionally across other subsystems
            let non_battery_total = self.weights.cpu
                + self.weights.gpu
                + self.weights.memory
                + self.weights.storage
                + self.weights.network
                + self.weights.thermal;

            let scale = if non_battery_total > 0.0 {
                (non_battery_total + self.weights.battery) / non_battery_total
            } else {
                1.0
            };

            cpu.weight = self.weights.cpu * scale;
            gpu.weight = self.weights.gpu * scale;
            memory.weight = self.weights.memory * scale;
            storage.weight = self.weights.storage * scale;
            network.weight = self.weights.network * scale;
            thermal.weight = self.weights.thermal * scale;

            vec![
                (cpu.score, cpu.weight),
                (gpu.score, gpu.weight),
                (memory.score, memory.weight),
                (storage.score, storage.weight),
                (network.score, network.weight),
                (thermal.score, thermal.weight),
            ]
        };

        for (score, weight) in &entries {
            let safe_score = if score.is_finite() { *score } else { 0.0 };
            let safe_weight = if weight.is_finite() && *weight > 0.0 { *weight } else { 0.0 };
            weighted_sum += safe_score * safe_weight;
            total_weight += safe_weight;
        }

        let overall = if total_weight > 0.0 {
            let raw = weighted_sum / total_weight;
            if raw.is_finite() { raw.clamp(0.0, 100.0) } else { 0.0 }
        } else {
            0.0
        };

        let subsystems = SubsystemHealthMap {
            cpu,
            gpu,
            memory,
            storage,
            network,
            thermal,
            battery,
        };

        (overall, subsystems)
    }
}

// ────────────────────────────────────────────────────────────────────────
// Helpers
// ────────────────────────────────────────────────────────────────────────

/// Map a 0-100 score to a SensorStatus for quick triage.
fn score_to_status(score: f32) -> SensorStatus {
    match score as u32 {
        75..=100 => SensorStatus::Normal,
        40..=74 => SensorStatus::Warning,
        0..=39 => SensorStatus::Critical,
        _ => SensorStatus::Unknown,
    }
}

// ────────────────────────────────────────────────────────────────────────
// Tests
// ────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn default_cpu_metrics() -> CpuMetrics {
        CpuMetrics {
            timestamp: Utc::now(),
            global_usage_percent: 25.0,
            per_core_usage: vec![20.0, 30.0],
            per_core_frequency_mhz: vec![3600, 3600],
            temperature_celsius: Some(55.0),
            per_core_temperature: vec![54.0, 56.0],
            voltage: Some(1.2),
            power_draw_watts: Some(65.0),
            throttle_detected: false,
        }
    }

    fn default_memory_metrics() -> MemoryMetrics {
        MemoryMetrics {
            timestamp: Utc::now(),
            total_bytes: 16 * 1024 * 1024 * 1024,
            used_bytes: 8 * 1024 * 1024 * 1024,
            available_bytes: 8 * 1024 * 1024 * 1024,
            swap_total_bytes: 4 * 1024 * 1024 * 1024,
            swap_used_bytes: 0,
            usage_percent: 50.0,
            swap_usage_percent: 0.0,
            page_faults_per_sec: None,
            commit_charge_bytes: None,
            commit_limit_bytes: None,
        }
    }

    fn minimal_snapshot() -> SystemSnapshot {
        SystemSnapshot {
            timestamp: Utc::now(),
            identity: EndpointIdentity {
                hostname: "test-host".into(),
                os_name: "Linux".into(),
                os_version: "6.1".into(),
                os_arch: "x86_64".into(),
                kernel_version: "6.1.0".into(),
                machine_id: "abc123".into(),
                boot_time: "2026-01-01T00:00:00Z".into(),
                local_ip: "192.168.1.100".into(),
                domain: None,
            },
            cpu_info: CpuInfo {
                model_name: "Test CPU".into(),
                vendor: "TestVendor".into(),
                physical_cores: 4,
                logical_cores: 8,
                base_frequency_mhz: 3600,
                architecture: "x86_64".into(),
                cache_l1: None,
                cache_l2: None,
                cache_l3: None,
                instruction_sets: vec![],
                microcode_version: None,
            },
            cpu_metrics: default_cpu_metrics(),
            gpu_info: vec![],
            gpu_metrics: vec![],
            memory: default_memory_metrics(),
            disks: vec![],
            disk_metrics: vec![],
            networks: vec![],
            network_metrics: vec![],
            sensors: vec![],
            processes: vec![],
            motherboard: None,
            battery: None,
        }
    }

    #[test]
    fn test_healthy_system_scores_high() {
        let engine = HealthScoreEngine::new(SubsystemWeightConfig::default());
        let snapshot = minimal_snapshot();
        let result = engine.compute(&snapshot);

        assert!(
            result.overall >= 85.0,
            "Healthy system should score >= 85, got {}",
            result.overall
        );
        assert_eq!(result.grade, HealthGrade::A);
        assert!(result.factors.is_empty());
    }

    #[test]
    fn test_high_cpu_usage_penalises() {
        let engine = HealthScoreEngine::new(SubsystemWeightConfig::default());
        let mut snapshot = minimal_snapshot();
        snapshot.cpu_metrics.global_usage_percent = 95.0;

        let result = engine.compute(&snapshot);
        assert!(result.overall < 90.0);
        assert!(result.subsystems.cpu.score < 70.0);
        assert!(!result.factors.is_empty());
    }

    #[test]
    fn test_critical_cpu_temp() {
        let engine = HealthScoreEngine::new(SubsystemWeightConfig::default());
        let mut snapshot = minimal_snapshot();
        snapshot.cpu_metrics.temperature_celsius = Some(100.0);

        let result = engine.compute(&snapshot);
        assert!(result.subsystems.cpu.score < 80.0);
    }

    #[test]
    fn test_throttle_detected() {
        let engine = HealthScoreEngine::new(SubsystemWeightConfig::default());
        let mut snapshot = minimal_snapshot();
        snapshot.cpu_metrics.throttle_detected = true;

        let result = engine.compute(&snapshot);
        assert!(result.subsystems.cpu.score <= 85.0);
        assert!(result.factors.iter().any(|f| f.issue.contains("throttling")));
    }

    #[test]
    fn test_high_memory_usage() {
        let engine = HealthScoreEngine::new(SubsystemWeightConfig::default());
        let mut snapshot = minimal_snapshot();
        snapshot.memory.usage_percent = 92.0;

        let result = engine.compute(&snapshot);
        assert!(result.subsystems.memory.score < 70.0);
    }

    #[test]
    fn test_battery_low_charge() {
        let engine = HealthScoreEngine::new(SubsystemWeightConfig::default());
        let mut snapshot = minimal_snapshot();
        snapshot.battery = Some(BatteryInfo {
            state: "discharging".into(),
            charge_percent: 8.0,
            voltage: Some(11.4),
            temperature_celsius: None,
            time_to_empty_mins: Some(15),
            time_to_full_mins: None,
            cycle_count: Some(200),
            health_percent: Some(90.0),
            technology: "Li-ion".into(),
            design_capacity_wh: Some(50.0),
            full_charge_capacity_wh: Some(45.0),
        });

        let result = engine.compute(&snapshot);
        assert!(result.subsystems.battery.is_some());
        let bat_score = result.subsystems.battery.as_ref().unwrap().score;
        assert!(bat_score < 70.0, "Low battery should penalise, got {bat_score}");
    }

    #[test]
    fn test_no_battery_redistributes_weight() {
        let engine = HealthScoreEngine::new(SubsystemWeightConfig::default());
        let snapshot = minimal_snapshot();
        let result = engine.compute(&snapshot);

        // Without battery, the overall should still be computed from the other subsystems
        // and battery field should be None
        assert!(result.subsystems.battery.is_none());
        assert!(result.overall > 0.0);
    }

    #[test]
    fn test_score_clamped_to_0_100() {
        let engine = HealthScoreEngine::new(SubsystemWeightConfig::default());
        let mut snapshot = minimal_snapshot();
        // Max out everything bad
        snapshot.cpu_metrics.global_usage_percent = 100.0;
        snapshot.cpu_metrics.temperature_celsius = Some(110.0);
        snapshot.cpu_metrics.throttle_detected = true;
        snapshot.memory.usage_percent = 99.0;
        snapshot.memory.swap_usage_percent = 80.0;

        let result = engine.compute(&snapshot);
        assert!(result.overall >= 0.0 && result.overall <= 100.0);
        assert!(result.subsystems.cpu.score >= 0.0);
        assert!(result.subsystems.memory.score >= 0.0);
    }

    #[test]
    fn test_update_weights() {
        let mut engine = HealthScoreEngine::new(SubsystemWeightConfig::default());
        let new_weights = SubsystemWeightConfig {
            cpu: 0.50,
            gpu: 0.10,
            memory: 0.15,
            storage: 0.10,
            network: 0.05,
            thermal: 0.05,
            battery: 0.05,
        };
        engine.update_weights(new_weights.clone());
        assert!((engine.weights.cpu - 0.50).abs() < f32::EPSILON);
    }

    #[test]
    fn test_grade_boundaries() {
        assert_eq!(HealthGrade::from_score(95.0), HealthGrade::A);
        assert_eq!(HealthGrade::from_score(80.0), HealthGrade::B);
        assert_eq!(HealthGrade::from_score(65.0), HealthGrade::C);
        assert_eq!(HealthGrade::from_score(45.0), HealthGrade::D);
        assert_eq!(HealthGrade::from_score(20.0), HealthGrade::F);
    }
}
