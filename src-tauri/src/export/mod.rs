// ── GhostOps Export Engine ──
// CSV, XLSX, PDF, HTML report generation for system telemetry snapshots.

use crate::storage::GhostStore;
use crate::*;
use chrono::Utc;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;

// ── Export Engine ──

pub struct ExportEngine {
    pub store: Arc<GhostStore>,
    pub output_dir: PathBuf,
    pub event_tx: broadcast::Sender<GhostEvent>,
}

impl ExportEngine {
    /// Create a new ExportEngine, ensuring the output directory exists.
    pub fn new(
        store: Arc<GhostStore>,
        output_dir: &str,
        event_tx: broadcast::Sender<GhostEvent>,
    ) -> Self {
        let output_dir = PathBuf::from(output_dir);
        if let Err(e) = std::fs::create_dir_all(&output_dir) {
            tracing::error!("Failed to create export directory {:?}: {}", output_dir, e);
        }
        Self {
            store,
            output_dir,
            event_tx,
        }
    }

    /// Dispatch to the format-specific export method based on options.format.
    /// Emits a `GhostEvent::ExportComplete` event on success.
    pub fn export(
        &self,
        snapshot: &SystemSnapshot,
        options: &ExportOptions,
    ) -> anyhow::Result<PathBuf> {
        let path = match options.format {
            ExportFormat::Csv => self.export_csv(snapshot, options),
            ExportFormat::Xlsx => self.export_xlsx(snapshot, options),
            ExportFormat::Pdf => self.export_pdf(snapshot, options),
            ExportFormat::Html => self.export_html(snapshot, options),
            ExportFormat::Json => self.export_json(snapshot, options),
        }?;

        let format_str = match options.format {
            ExportFormat::Csv => "csv",
            ExportFormat::Xlsx => "xlsx",
            ExportFormat::Pdf => "pdf",
            ExportFormat::Html => "html",
            ExportFormat::Json => "json",
        };

        let size_bytes = std::fs::metadata(&path).map(|m| m.len() as i64).unwrap_or(0);
        let record_count = (snapshot.sensors.len() + snapshot.processes.len() + snapshot.disks.len()) as i64;
        if let Err(e) = self.store.insert_export_record(
            &Utc::now().to_rfc3339(),
            format_str,
            &path.to_string_lossy(),
            size_bytes,
            record_count,
        ) {
            tracing::warn!("Failed to record export history: {e}");
        }

        let _ = self.event_tx.send(GhostEvent::ExportComplete {
            path: path.to_string_lossy().to_string(),
            format: format_str.to_string(),
        });

        Ok(path)
    }

    // ── CSV Export ──

    pub fn export_csv(
        &self,
        snapshot: &SystemSnapshot,
        options: &ExportOptions,
    ) -> anyhow::Result<PathBuf> {
        let filename = generate_filename("csv");
        let path = self.output_dir.join(&filename);
        let mut wtr = csv::Writer::from_path(&path)?;

        // Header row
        wtr.write_record(["Category", "Metric", "Value", "Unit", "Status", "Timestamp"])?;

        let ts = snapshot.timestamp.to_rfc3339();

        // ── CPU Metrics ──
        if options.include_cpu {
            wtr.write_record([
                "CPU",
                "Model",
                &snapshot.cpu_info.model_name,
                "",
                "OK",
                &ts,
            ])?;
            wtr.write_record([
                "CPU",
                "Usage",
                &format!("{:.1}", snapshot.cpu_metrics.global_usage_percent),
                "%",
                if snapshot.cpu_metrics.global_usage_percent > 90.0 {
                    "Critical"
                } else if snapshot.cpu_metrics.global_usage_percent > 75.0 {
                    "Warning"
                } else {
                    "OK"
                },
                &ts,
            ])?;
            wtr.write_record([
                "CPU",
                "Physical Cores",
                &snapshot.cpu_info.physical_cores.to_string(),
                "cores",
                "OK",
                &ts,
            ])?;
            wtr.write_record([
                "CPU",
                "Logical Cores",
                &snapshot.cpu_info.logical_cores.to_string(),
                "cores",
                "OK",
                &ts,
            ])?;
            if let Some(temp) = snapshot.cpu_metrics.temperature_celsius {
                wtr.write_record([
                    "CPU",
                    "Temperature",
                    &format!("{:.1}", temp),
                    "\u{00B0}C",
                    if temp > 90.0 {
                        "Critical"
                    } else if temp > 75.0 {
                        "Warning"
                    } else {
                        "OK"
                    },
                    &ts,
                ])?;
            }
        }

        // ── GPU Metrics ──
        if options.include_gpu {
            for (i, gpu) in snapshot.gpu_info.iter().enumerate() {
                let metrics = snapshot.gpu_metrics.get(i);
                wtr.write_record([
                    "GPU",
                    &format!("GPU {} Name", i),
                    &gpu.name,
                    "",
                    "OK",
                    &ts,
                ])?;
                if let Some(m) = metrics {
                    wtr.write_record([
                        "GPU",
                        &format!("GPU {} Usage", i),
                        &format!("{:.1}", m.gpu_usage_percent),
                        "%",
                        if m.gpu_usage_percent > 95.0 {
                            "Critical"
                        } else if m.gpu_usage_percent > 80.0 {
                            "Warning"
                        } else {
                            "OK"
                        },
                        &ts,
                    ])?;
                    wtr.write_record([
                        "GPU",
                        &format!("GPU {} VRAM Used", i),
                        &format!("{}/{} MB", m.vram_used_mb, m.vram_total_mb),
                        "MB",
                        "OK",
                        &ts,
                    ])?;
                    wtr.write_record([
                        "GPU",
                        &format!("GPU {} Temperature", i),
                        &format!("{:.1}", m.temperature_celsius),
                        "\u{00B0}C",
                        if m.temperature_celsius > 90.0 {
                            "Critical"
                        } else if m.temperature_celsius > 80.0 {
                            "Warning"
                        } else {
                            "OK"
                        },
                        &ts,
                    ])?;
                }
            }
        }

        // ── Memory Metrics ──
        if options.include_memory {
            wtr.write_record([
                "Memory",
                "Total",
                &format_bytes(snapshot.memory.total_bytes),
                "",
                "OK",
                &ts,
            ])?;
            wtr.write_record([
                "Memory",
                "Used",
                &format_bytes(snapshot.memory.used_bytes),
                "",
                "OK",
                &ts,
            ])?;
            wtr.write_record([
                "Memory",
                "Usage",
                &format!("{:.1}", snapshot.memory.usage_percent),
                "%",
                if snapshot.memory.usage_percent > 90.0 {
                    "Critical"
                } else if snapshot.memory.usage_percent > 75.0 {
                    "Warning"
                } else {
                    "OK"
                },
                &ts,
            ])?;
        }

        // ── Sensor Readings ──
        if options.include_sensors {
            for sensor in &snapshot.sensors {
                wtr.write_record([
                    "Sensor",
                    &sensor.label,
                    &format!("{:.2}", sensor.value),
                    &sensor.unit,
                    &sensor.status.to_string(),
                    &ts,
                ])?;
            }
        }

        // ── Disk Info ──
        if options.include_disk {
            for disk in &snapshot.disks {
                let used = disk.total_bytes.saturating_sub(disk.available_bytes);
                let usage_pct = if disk.total_bytes > 0 {
                    (used as f64 / disk.total_bytes as f64) * 100.0
                } else {
                    0.0
                };
                wtr.write_record([
                    "Disk",
                    &format!("{} ({})", disk.name, disk.mount_point),
                    &format!(
                        "{} / {} ({:.1}%)",
                        format_bytes(used),
                        format_bytes(disk.total_bytes),
                        usage_pct
                    ),
                    "",
                    if usage_pct > 90.0 {
                        "Critical"
                    } else if usage_pct > 75.0 {
                        "Warning"
                    } else {
                        "OK"
                    },
                    &ts,
                ])?;
            }
        }

        // ── Top 25 Processes ──
        if options.include_processes {
            let mut procs = snapshot.processes.clone();
            procs.sort_by(|a, b| {
                b.cpu_usage
                    .partial_cmp(&a.cpu_usage)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            for proc in procs.iter().take(25) {
                wtr.write_record([
                    "Process",
                    &format!("{} (PID {})", proc.name, proc.pid),
                    &format!(
                        "CPU: {:.1}% | MEM: {}",
                        proc.cpu_usage,
                        format_bytes(proc.memory_bytes)
                    ),
                    "",
                    &proc.status,
                    &ts,
                ])?;
            }
        }

        wtr.flush()?;
        tracing::info!("CSV export complete: {:?}", path);
        Ok(path)
    }

    // ── XLSX Export ──

    pub fn export_xlsx(
        &self,
        snapshot: &SystemSnapshot,
        options: &ExportOptions,
    ) -> anyhow::Result<PathBuf> {
        let filename = generate_filename("xlsx");
        let path = self.output_dir.join(&filename);

        let mut workbook = rust_xlsxwriter::Workbook::new();

        // Header format: bold, dark background (#0D1117), cyan text (#00FFD4)
        let header_fmt = rust_xlsxwriter::Format::new()
            .set_bold()
            .set_background_color(rust_xlsxwriter::Color::RGB(0x0D1117))
            .set_font_color(rust_xlsxwriter::Color::RGB(0x00FFD4));

        let bold_fmt = rust_xlsxwriter::Format::new().set_bold();

        // ── Sheet 1: System Overview ──
        {
            let sheet = workbook.add_worksheet();
            sheet.set_name("System Overview")?;
            sheet.write_string_with_format(0, 0, "Property", &header_fmt)?;
            sheet.write_string_with_format(0, 1, "Value", &header_fmt)?;
            sheet.set_column_width(0, 30.0)?;
            sheet.set_column_width(1, 50.0)?;

            let mut row: u32 = 1;

            let kv_pairs: Vec<(&str, String)> = vec![
                ("Report Title", options.title.clone()),
                (
                    "Generated At",
                    snapshot
                        .timestamp
                        .format("%Y-%m-%d %H:%M:%S UTC")
                        .to_string(),
                ),
                ("Hostname", snapshot.identity.hostname.clone()),
                (
                    "Operating System",
                    format!(
                        "{} {} ({})",
                        snapshot.identity.os_name,
                        snapshot.identity.os_version,
                        snapshot.identity.os_arch
                    ),
                ),
                ("Kernel", snapshot.identity.kernel_version.clone()),
                ("Machine ID", snapshot.identity.machine_id.clone()),
                ("Local IP", snapshot.identity.local_ip.clone()),
                ("Boot Time", snapshot.identity.boot_time.clone()),
                ("CPU Model", snapshot.cpu_info.model_name.clone()),
                (
                    "CPU Cores",
                    format!(
                        "{} physical / {} logical",
                        snapshot.cpu_info.physical_cores, snapshot.cpu_info.logical_cores
                    ),
                ),
                (
                    "CPU Usage",
                    format!("{:.1}%", snapshot.cpu_metrics.global_usage_percent),
                ),
                (
                    "Memory Total",
                    format_bytes(snapshot.memory.total_bytes),
                ),
                (
                    "Memory Used",
                    format!(
                        "{} ({:.1}%)",
                        format_bytes(snapshot.memory.used_bytes),
                        snapshot.memory.usage_percent
                    ),
                ),
                (
                    "GPUs Detected",
                    snapshot.gpu_info.len().to_string(),
                ),
                (
                    "Disks Detected",
                    snapshot.disks.len().to_string(),
                ),
                (
                    "Network Interfaces",
                    snapshot.networks.len().to_string(),
                ),
                (
                    "Sensor Readings",
                    snapshot.sensors.len().to_string(),
                ),
                (
                    "Running Processes",
                    snapshot.processes.len().to_string(),
                ),
            ];

            for (key, value) in &kv_pairs {
                sheet.write_string_with_format(row, 0, *key, &bold_fmt)?;
                sheet.write_string(row, 1, value)?;
                row += 1;
            }

            // GPU details
            for (i, gpu) in snapshot.gpu_info.iter().enumerate() {
                sheet.write_string_with_format(row, 0, format!("GPU {} Name", i), &bold_fmt)?;
                sheet.write_string(row, 1, &gpu.name)?;
                row += 1;

                if let Some(m) = snapshot.gpu_metrics.get(i) {
                    sheet.write_string_with_format(
                        row,
                        0,
                        format!("GPU {} Usage", i),
                        &bold_fmt,
                    )?;
                    sheet.write_string(
                        row,
                        1,
                        format!(
                            "{:.1}% | VRAM {}/{} MB | {:.0}\u{00B0}C",
                            m.gpu_usage_percent,
                            m.vram_used_mb,
                            m.vram_total_mb,
                            m.temperature_celsius
                        ),
                    )?;
                    row += 1;
                }
            }
        }

        // ── Sheet 2: CPU Metrics (per-core) ──
        if options.include_cpu {
            let sheet = workbook.add_worksheet();
            sheet.set_name("CPU Metrics")?;
            let headers = ["Core", "Usage %", "Frequency MHz", "Temperature \u{00B0}C"];
            for (col, h) in headers.iter().enumerate() {
                sheet.write_string_with_format(0, col as u16, *h, &header_fmt)?;
                sheet.set_column_width(col as u16, 18.0)?;
            }

            for (i, usage) in snapshot.cpu_metrics.per_core_usage.iter().enumerate() {
                let row = (i + 1) as u32;
                sheet.write_string(row, 0, format!("Core {}", i))?;
                sheet.write_number(row, 1, *usage as f64)?;
                if let Some(freq) = snapshot.cpu_metrics.per_core_frequency_mhz.get(i) {
                    sheet.write_number(row, 2, *freq as f64)?;
                }
                if let Some(temp) = snapshot.cpu_metrics.per_core_temperature.get(i) {
                    sheet.write_number(row, 3, *temp as f64)?;
                }
            }
        }

        // ── Sheet 3: Sensors ──
        if options.include_sensors {
            let sheet = workbook.add_worksheet();
            sheet.set_name("Sensors")?;
            let headers = [
                "Sensor ID",
                "Label",
                "Category",
                "Value",
                "Unit",
                "Min",
                "Max",
                "Critical",
                "Status",
            ];
            for (col, h) in headers.iter().enumerate() {
                sheet.write_string_with_format(0, col as u16, *h, &header_fmt)?;
            }
            sheet.set_column_width(0, 20.0)?;
            sheet.set_column_width(1, 25.0)?;
            sheet.set_column_width(2, 15.0)?;
            for col in 3..=8 {
                sheet.set_column_width(col, 12.0)?;
            }

            for (i, sensor) in snapshot.sensors.iter().enumerate() {
                let row = (i + 1) as u32;
                sheet.write_string(row, 0, &sensor.sensor_id)?;
                sheet.write_string(row, 1, &sensor.label)?;
                sheet.write_string(row, 2, sensor.category.to_string())?;
                sheet.write_number(row, 3, sensor.value)?;
                sheet.write_string(row, 4, &sensor.unit)?;
                if let Some(min) = sensor.min_value {
                    sheet.write_number(row, 5, min)?;
                }
                if let Some(max) = sensor.max_value {
                    sheet.write_number(row, 6, max)?;
                }
                if let Some(crit) = sensor.critical_threshold {
                    sheet.write_number(row, 7, crit)?;
                }
                sheet.write_string(row, 8, sensor.status.to_string())?;
            }
        }

        // ── Sheet 4: Top Processes ──
        if options.include_processes {
            let sheet = workbook.add_worksheet();
            sheet.set_name("Top Processes")?;
            let headers = [
                "PID",
                "Name",
                "CPU %",
                "Memory",
                "Disk Read/s",
                "Disk Write/s",
                "Status",
                "Threads",
            ];
            for (col, h) in headers.iter().enumerate() {
                sheet.write_string_with_format(0, col as u16, *h, &header_fmt)?;
            }
            sheet.set_column_width(0, 10.0)?;
            sheet.set_column_width(1, 30.0)?;
            for col in 2..=7 {
                sheet.set_column_width(col, 15.0)?;
            }

            let mut procs = snapshot.processes.clone();
            procs.sort_by(|a, b| {
                b.cpu_usage
                    .partial_cmp(&a.cpu_usage)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            for (i, proc) in procs.iter().take(50).enumerate() {
                let row = (i + 1) as u32;
                sheet.write_number(row, 0, proc.pid as f64)?;
                sheet.write_string(row, 1, &proc.name)?;
                sheet.write_number(row, 2, proc.cpu_usage as f64)?;
                sheet.write_string(row, 3, format_bytes(proc.memory_bytes))?;
                sheet.write_string(row, 4, format_bytes(proc.disk_read_bytes))?;
                sheet.write_string(row, 5, format_bytes(proc.disk_write_bytes))?;
                sheet.write_string(row, 6, &proc.status)?;
                if let Some(threads) = proc.thread_count {
                    sheet.write_number(row, 7, threads as f64)?;
                }
            }
        }

        workbook.save(&path)?;
        tracing::info!("XLSX export complete: {:?}", path);
        Ok(path)
    }

    // ── PDF Export ──

    pub fn export_pdf(
        &self,
        snapshot: &SystemSnapshot,
        options: &ExportOptions,
    ) -> anyhow::Result<PathBuf> {
        use printpdf::*;

        let filename = generate_filename("pdf");
        let path = self.output_dir.join(&filename);

        // A4 dimensions in mm
        let a4_width = Mm(210.0);
        let a4_height = Mm(297.0);

        let (doc, page1, layer1) =
            PdfDocument::new(&options.title, a4_width, a4_height, "Layer 1");

        let font_bold = doc.add_builtin_font(BuiltinFont::HelveticaBold)?;
        let font_regular = doc.add_builtin_font(BuiltinFont::Helvetica)?;

        let current_layer = doc.get_page(page1).get_layer(layer1);

        let mut y_pos: f32 = 275.0; // Start near top of A4
        let left_margin: f32 = 15.0;
        let line_height: f32 = 5.0;

        // ── Title ──
        current_layer.use_text(
            &options.title,
            20.0,
            Mm(left_margin),
            Mm(y_pos),
            &font_bold,
        );
        y_pos -= 10.0;

        // Subtitle: timestamp
        current_layer.use_text(
            format!(
                "Generated: {}",
                snapshot
                    .timestamp
                    .format("%Y-%m-%d %H:%M:%S UTC")
            ),
            10.0,
            Mm(left_margin),
            Mm(y_pos),
            &font_regular,
        );
        y_pos -= 8.0;

        // Separator
        y_pos -= 3.0;

        // ── System Overview ──
        current_layer.use_text(
            "System Overview",
            14.0,
            Mm(left_margin),
            Mm(y_pos),
            &font_bold,
        );
        y_pos -= 7.0;

        let overview_lines = vec![
            format!("Hostname: {}", snapshot.identity.hostname),
            format!(
                "OS: {} {} ({})",
                snapshot.identity.os_name,
                snapshot.identity.os_version,
                snapshot.identity.os_arch
            ),
            format!("Kernel: {}", snapshot.identity.kernel_version),
            format!("Local IP: {}", snapshot.identity.local_ip),
            format!("Boot Time: {}", snapshot.identity.boot_time),
            format!("CPU: {}", snapshot.cpu_info.model_name),
            format!(
                "CPU Usage: {:.1}% ({}/{} cores)",
                snapshot.cpu_metrics.global_usage_percent,
                snapshot.cpu_info.physical_cores,
                snapshot.cpu_info.logical_cores
            ),
            format!(
                "Memory: {} / {} ({:.1}%)",
                format_bytes(snapshot.memory.used_bytes),
                format_bytes(snapshot.memory.total_bytes),
                snapshot.memory.usage_percent
            ),
            format!(
                "Swap: {} / {} ({:.1}%)",
                format_bytes(snapshot.memory.swap_used_bytes),
                format_bytes(snapshot.memory.swap_total_bytes),
                snapshot.memory.swap_usage_percent
            ),
        ];

        for line in &overview_lines {
            if y_pos < 20.0 {
                break;
            }
            current_layer.use_text(line, 10.0, Mm(left_margin + 3.0), Mm(y_pos), &font_regular);
            y_pos -= line_height;
        }
        y_pos -= 5.0;

        // ── GPU Section ──
        if options.include_gpu && !snapshot.gpu_info.is_empty() && y_pos > 20.0 {
            current_layer.use_text(
                "GPU Information",
                14.0,
                Mm(left_margin),
                Mm(y_pos),
                &font_bold,
            );
            y_pos -= 7.0;

            for (i, gpu) in snapshot.gpu_info.iter().enumerate() {
                if y_pos < 20.0 {
                    break;
                }
                current_layer.use_text(
                    format!("GPU {}: {}", i, gpu.name),
                    9.0,
                    Mm(left_margin + 3.0),
                    Mm(y_pos),
                    &font_regular,
                );
                y_pos -= line_height;

                if let Some(m) = snapshot.gpu_metrics.get(i) {
                    if y_pos < 15.0 {
                        break;
                    }
                    current_layer.use_text(
                        format!(
                            "  Usage: {:.1}% | VRAM: {}/{} MB | Temp: {:.0}\u{00B0}C",
                            m.gpu_usage_percent,
                            m.vram_used_mb,
                            m.vram_total_mb,
                            m.temperature_celsius
                        ),
                        9.0,
                        Mm(left_margin + 3.0),
                        Mm(y_pos),
                        &font_regular,
                    );
                    y_pos -= line_height;

                    if let Some(pwr) = m.power_draw_watts {
                        if y_pos < 15.0 {
                            break;
                        }
                        current_layer.use_text(
                            format!(
                                "  Power: {:.1}W | Core: {} MHz | Mem: {} MHz",
                                pwr, m.clock_core_mhz, m.clock_memory_mhz
                            ),
                            9.0,
                            Mm(left_margin + 3.0),
                            Mm(y_pos),
                            &font_regular,
                        );
                        y_pos -= line_height;
                    }
                }
            }
            y_pos -= 5.0;
        }

        // ── Sensor Readings (up to 20) ──
        if options.include_sensors && !snapshot.sensors.is_empty() && y_pos > 20.0 {
            current_layer.use_text(
                "Sensor Readings",
                14.0,
                Mm(left_margin),
                Mm(y_pos),
                &font_bold,
            );
            y_pos -= 7.0;

            for sensor in snapshot.sensors.iter().take(20) {
                if y_pos < 20.0 {
                    break;
                }
                current_layer.use_text(
                    format!(
                        "{}: {:.2} {} [{}]",
                        sensor.label, sensor.value, sensor.unit, sensor.status
                    ),
                    9.0,
                    Mm(left_margin + 3.0),
                    Mm(y_pos),
                    &font_regular,
                );
                y_pos -= line_height;
            }
            y_pos -= 5.0;
        }

        // ── Disk Overview ──
        if options.include_disk && !snapshot.disks.is_empty() && y_pos > 20.0 {
            current_layer.use_text(
                "Storage",
                14.0,
                Mm(left_margin),
                Mm(y_pos),
                &font_bold,
            );
            y_pos -= 7.0;

            for disk in &snapshot.disks {
                if y_pos < 20.0 {
                    break;
                }
                let used = disk.total_bytes.saturating_sub(disk.available_bytes);
                let pct = if disk.total_bytes > 0 {
                    (used as f64 / disk.total_bytes as f64) * 100.0
                } else {
                    0.0
                };
                current_layer.use_text(
                    format!(
                        "{} ({}): {} / {} ({:.1}%) [{}]",
                        disk.name,
                        disk.mount_point,
                        format_bytes(used),
                        format_bytes(disk.total_bytes),
                        pct,
                        disk.file_system
                    ),
                    9.0,
                    Mm(left_margin + 3.0),
                    Mm(y_pos),
                    &font_regular,
                );
                y_pos -= line_height;
            }
            y_pos -= 5.0;
        }

        // ── Footer ──
        if y_pos > 10.0 {
            current_layer.use_text(
                "GhostOps - Unified Endpoint Intelligence",
                8.0,
                Mm(left_margin),
                Mm(8.0),
                &font_regular,
            );
        }

        doc.save(&mut std::io::BufWriter::new(std::fs::File::create(&path)?))?;
        tracing::info!("PDF export complete: {:?}", path);
        Ok(path)
    }

    // ── HTML Export ──

    pub fn export_html(
        &self,
        snapshot: &SystemSnapshot,
        options: &ExportOptions,
    ) -> anyhow::Result<PathBuf> {
        let filename = generate_filename("html");
        let path = self.output_dir.join(&filename);
        let ts = snapshot
            .timestamp
            .format("%Y-%m-%d %H:%M:%S UTC")
            .to_string();

        // ── Build GPU Table Rows ──
        let mut gpu_rows = String::new();
        if options.include_gpu {
            for (i, gpu) in snapshot.gpu_info.iter().enumerate() {
                let metrics = snapshot.gpu_metrics.get(i);
                let (usage, vram, temp, power) = if let Some(m) = metrics {
                    (
                        format!("{:.1}%", m.gpu_usage_percent),
                        format!("{} / {} MB", m.vram_used_mb, m.vram_total_mb),
                        format!("{:.0}\u{00B0}C", m.temperature_celsius),
                        m.power_draw_watts
                            .map(|p| format!("{:.1}W", p))
                            .unwrap_or_else(|| "N/A".to_string()),
                    )
                } else {
                    (
                        "N/A".into(),
                        "N/A".into(),
                        "N/A".into(),
                        "N/A".into(),
                    )
                };
                gpu_rows.push_str(&format!(
                    r#"<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
                    i, html_escape(&gpu.name), usage, vram, temp, power
                ));
            }
        }

        // ── Build Storage Rows with Progress Bars ──
        let mut storage_rows = String::new();
        if options.include_disk {
            for disk in &snapshot.disks {
                let used = disk.total_bytes.saturating_sub(disk.available_bytes);
                let pct = if disk.total_bytes > 0 {
                    (used as f64 / disk.total_bytes as f64) * 100.0
                } else {
                    0.0
                };
                let status_class = if pct > 90.0 {
                    "status-crit"
                } else if pct > 75.0 {
                    "status-warn"
                } else {
                    "status-ok"
                };
                storage_rows.push_str(&format!(
                    r#"<tr>
                        <td>{}</td>
                        <td>{}</td>
                        <td>{}</td>
                        <td>{} / {}</td>
                        <td>
                            <div class="progress-bar">
                                <div class="progress-fill {}" style="width: {:.1}%"></div>
                            </div>
                            <span class="{}">{:.1}%</span>
                        </td>
                    </tr>"#,
                    html_escape(&disk.name),
                    html_escape(&disk.mount_point),
                    html_escape(&disk.file_system),
                    format_bytes(used),
                    format_bytes(disk.total_bytes),
                    status_class,
                    pct,
                    status_class,
                    pct
                ));
            }
        }

        // ── Build Sensor Table Rows ──
        let mut sensor_rows = String::new();
        if options.include_sensors {
            for sensor in &snapshot.sensors {
                let status_class = match sensor.status {
                    SensorStatus::Normal => "status-ok",
                    SensorStatus::Warning => "status-warn",
                    SensorStatus::Critical => "status-crit",
                    SensorStatus::Unknown => "",
                };
                sensor_rows.push_str(&format!(
                    r#"<tr>
                        <td>{}</td>
                        <td>{}</td>
                        <td>{:.2} {}</td>
                        <td>{}</td>
                        <td>{}</td>
                        <td class="{}">{}</td>
                    </tr>"#,
                    html_escape(&sensor.label),
                    sensor.category,
                    sensor.value,
                    html_escape(&sensor.unit),
                    sensor
                        .min_value
                        .map(|v| format!("{:.1}", v))
                        .unwrap_or_else(|| "-".into()),
                    sensor
                        .max_value
                        .map(|v| format!("{:.1}", v))
                        .unwrap_or_else(|| "-".into()),
                    status_class,
                    sensor.status
                ));
            }
        }

        // ── Build Process Table Rows ──
        let mut process_rows = String::new();
        if options.include_processes {
            let mut procs = snapshot.processes.clone();
            procs.sort_by(|a, b| {
                b.cpu_usage
                    .partial_cmp(&a.cpu_usage)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            for proc in procs.iter().take(25) {
                process_rows.push_str(&format!(
                    r#"<tr>
                        <td>{}</td>
                        <td>{}</td>
                        <td>{:.1}%</td>
                        <td>{}</td>
                        <td>{}</td>
                        <td>{}</td>
                    </tr>"#,
                    proc.pid,
                    html_escape(&proc.name),
                    proc.cpu_usage,
                    format_bytes(proc.memory_bytes),
                    html_escape(&proc.status),
                    proc.thread_count
                        .map(|t| t.to_string())
                        .unwrap_or_else(|| "-".into())
                ));
            }
        }

        // ── CPU temperature status ──
        let cpu_temp_str = snapshot
            .cpu_metrics
            .temperature_celsius
            .map(|t| format!("{:.1}\u{00B0}C", t))
            .unwrap_or_else(|| "N/A".into());

        let cpu_status_class = {
            let usage = snapshot.cpu_metrics.global_usage_percent;
            if usage > 90.0 {
                "status-crit"
            } else if usage > 75.0 {
                "status-warn"
            } else {
                "status-ok"
            }
        };

        let mem_status_class = {
            let usage = snapshot.memory.usage_percent;
            if usage > 90.0 {
                "status-crit"
            } else if usage > 75.0 {
                "status-warn"
            } else {
                "status-ok"
            }
        };

        let mem_pct = snapshot.memory.usage_percent;

        // ── GPU Section (conditional) ──
        let gpu_section = if options.include_gpu && !snapshot.gpu_info.is_empty() {
            format!(
                r#"<section class="card">
                    <h2>GPU</h2>
                    <table>
                        <thead>
                            <tr>
                                <th>#</th>
                                <th>Name</th>
                                <th>Usage</th>
                                <th>VRAM</th>
                                <th>Temperature</th>
                                <th>Power</th>
                            </tr>
                        </thead>
                        <tbody>{}</tbody>
                    </table>
                </section>"#,
                gpu_rows
            )
        } else {
            String::new()
        };

        // ── Description ──
        let description_html = options
            .description
            .as_ref()
            .map(|d| format!(r#"<p class="description">{}</p>"#, html_escape(d)))
            .unwrap_or_default();

        // ── Assemble Full HTML ──
        let html = format!(
            r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>{title}</title>
    <style>
        * {{ margin: 0; padding: 0; box-sizing: border-box; }}

        body {{
            background: #0a0e17;
            color: #c9d1d9;
            font-family: 'Segoe UI', 'Inter', -apple-system, sans-serif;
            line-height: 1.6;
            padding: 2rem;
        }}

        h1 {{
            background: linear-gradient(135deg, #00ffd4, #00b4d8, #7b2ff7);
            -webkit-background-clip: text;
            -webkit-text-fill-color: transparent;
            background-clip: text;
            font-size: 2.2rem;
            margin-bottom: 0.25rem;
        }}

        h2 {{
            color: #00ffd4;
            font-size: 1.3rem;
            margin-bottom: 1rem;
            padding-bottom: 0.5rem;
            border-bottom: 1px solid #1a2332;
        }}

        .header {{
            text-align: center;
            margin-bottom: 2rem;
            padding: 2rem;
            background: linear-gradient(180deg, #0d1520 0%, #0a0e17 100%);
            border: 1px solid #1a2332;
            border-radius: 12px;
        }}

        .header .timestamp {{
            color: #00ffd4;
            font-size: 0.9rem;
            opacity: 0.8;
        }}

        .description {{
            color: #8b949e;
            margin-top: 0.5rem;
        }}

        .card {{
            background: #0d1520;
            border: 1px solid #1a2332;
            border-radius: 12px;
            padding: 1.5rem;
            margin-bottom: 1.5rem;
        }}

        .card:hover {{
            border-color: #00ffd4;
            box-shadow: 0 0 20px rgba(0, 255, 212, 0.05);
        }}

        .grid {{
            display: grid;
            grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
            gap: 1rem;
            margin-bottom: 1rem;
        }}

        .metric-box {{
            background: #111927;
            border: 1px solid #1a2332;
            border-radius: 8px;
            padding: 1rem;
        }}

        .metric-box .label {{
            color: #8b949e;
            font-size: 0.85rem;
            text-transform: uppercase;
            letter-spacing: 0.5px;
        }}

        .metric-box .value {{
            font-size: 1.5rem;
            font-weight: 700;
            color: #e6edf3;
        }}

        table {{
            width: 100%;
            border-collapse: collapse;
            font-size: 0.9rem;
        }}

        th {{
            background: #111927;
            color: #00ffd4;
            padding: 0.75rem 1rem;
            text-align: left;
            font-weight: 600;
            text-transform: uppercase;
            font-size: 0.8rem;
            letter-spacing: 0.5px;
        }}

        td {{
            padding: 0.6rem 1rem;
            border-bottom: 1px solid #1a2332;
        }}

        tr:hover td {{
            background: rgba(0, 255, 212, 0.03);
        }}

        .progress-bar {{
            width: 100%;
            height: 8px;
            background: #111927;
            border-radius: 4px;
            overflow: hidden;
            margin-bottom: 4px;
        }}

        .progress-fill {{
            height: 100%;
            border-radius: 4px;
            transition: width 0.3s;
        }}

        .progress-fill.status-ok {{
            background: linear-gradient(90deg, #00ffd4, #00b4d8);
        }}

        .progress-fill.status-warn {{
            background: linear-gradient(90deg, #f0a500, #ff6b35);
        }}

        .progress-fill.status-crit {{
            background: linear-gradient(90deg, #ff4444, #cc0000);
        }}

        .status-ok {{ color: #00ffd4; }}
        .status-warn {{ color: #f0a500; }}
        .status-crit {{ color: #ff4444; }}

        .footer {{
            text-align: center;
            margin-top: 3rem;
            padding: 1.5rem;
            border-top: 1px solid #1a2332;
            color: #484f58;
            font-size: 0.85rem;
        }}

        .footer a {{
            color: #00ffd4;
            text-decoration: none;
        }}

        @media print {{
            body {{ background: #fff; color: #000; padding: 1rem; }}
            .header {{ background: none; border: 1px solid #ccc; }}
            h1 {{ background: none; -webkit-text-fill-color: #000; color: #000; }}
            h2 {{ color: #333; border-bottom-color: #ccc; }}
            .card {{ background: #fff; border-color: #ccc; }}
            .card:hover {{ border-color: #ccc; box-shadow: none; }}
            .metric-box {{ background: #f5f5f5; border-color: #ccc; }}
            .metric-box .value {{ color: #000; }}
            .metric-box .label {{ color: #666; }}
            th {{ background: #f0f0f0; color: #333; }}
            td {{ border-bottom-color: #ddd; }}
            tr:hover td {{ background: none; }}
            .status-ok {{ color: #00a86b; }}
            .status-warn {{ color: #cc8800; }}
            .status-crit {{ color: #cc0000; }}
            .footer {{ border-top-color: #ccc; color: #999; }}
            .footer a {{ color: #333; }}
            .progress-fill.status-ok {{ background: #00a86b; }}
            .progress-fill.status-warn {{ background: #cc8800; }}
            .progress-fill.status-crit {{ background: #cc0000; }}
            .header .timestamp {{ color: #333; }}
        }}
    </style>
</head>
<body>
    <div class="header">
        <h1>{title}</h1>
        <p class="timestamp">Generated: {timestamp}</p>
        {description}
    </div>

    <section class="card">
        <h2>Endpoint Identity</h2>
        <div class="grid">
            <div class="metric-box">
                <div class="label">Hostname</div>
                <div class="value">{hostname}</div>
            </div>
            <div class="metric-box">
                <div class="label">Operating System</div>
                <div class="value">{os_name} {os_version}</div>
            </div>
            <div class="metric-box">
                <div class="label">Architecture</div>
                <div class="value">{os_arch}</div>
            </div>
            <div class="metric-box">
                <div class="label">Kernel</div>
                <div class="value">{kernel}</div>
            </div>
            <div class="metric-box">
                <div class="label">Local IP</div>
                <div class="value">{local_ip}</div>
            </div>
            <div class="metric-box">
                <div class="label">Boot Time</div>
                <div class="value">{boot_time}</div>
            </div>
        </div>
    </section>

    <section class="card">
        <h2>CPU</h2>
        <div class="grid">
            <div class="metric-box">
                <div class="label">Model</div>
                <div class="value">{cpu_model}</div>
            </div>
            <div class="metric-box">
                <div class="label">Usage</div>
                <div class="value {cpu_status_class}">{cpu_usage:.1}%</div>
            </div>
            <div class="metric-box">
                <div class="label">Cores</div>
                <div class="value">{cpu_phys} / {cpu_logical}</div>
            </div>
            <div class="metric-box">
                <div class="label">Temperature</div>
                <div class="value">{cpu_temp}</div>
            </div>
        </div>
    </section>

    {gpu_section}

    <section class="card">
        <h2>Memory</h2>
        <div class="grid">
            <div class="metric-box">
                <div class="label">Total</div>
                <div class="value">{mem_total}</div>
            </div>
            <div class="metric-box">
                <div class="label">Used</div>
                <div class="value">{mem_used}</div>
            </div>
            <div class="metric-box">
                <div class="label">Usage</div>
                <div class="value {mem_status_class}">{mem_pct:.1}%</div>
            </div>
            <div class="metric-box">
                <div class="label">Swap</div>
                <div class="value">{swap_used} / {swap_total}</div>
            </div>
        </div>
        <div class="progress-bar" style="margin-top: 1rem;">
            <div class="progress-fill {mem_status_class}" style="width: {mem_pct:.1}%"></div>
        </div>
    </section>

    <section class="card">
        <h2>Storage</h2>
        <table>
            <thead>
                <tr>
                    <th>Name</th>
                    <th>Mount</th>
                    <th>FS</th>
                    <th>Used / Total</th>
                    <th>Usage</th>
                </tr>
            </thead>
            <tbody>{storage_rows}</tbody>
        </table>
    </section>

    <section class="card">
        <h2>Sensors</h2>
        <table>
            <thead>
                <tr>
                    <th>Label</th>
                    <th>Category</th>
                    <th>Value</th>
                    <th>Min</th>
                    <th>Max</th>
                    <th>Status</th>
                </tr>
            </thead>
            <tbody>{sensor_rows}</tbody>
        </table>
    </section>

    <section class="card">
        <h2>Top Processes</h2>
        <table>
            <thead>
                <tr>
                    <th>PID</th>
                    <th>Name</th>
                    <th>CPU %</th>
                    <th>Memory</th>
                    <th>Status</th>
                    <th>Threads</th>
                </tr>
            </thead>
            <tbody>{process_rows}</tbody>
        </table>
    </section>

    <div class="footer">
        <p>GhostOps &mdash; Unified Endpoint Intelligence</p>
        <p>Report generated on {timestamp}</p>
    </div>
</body>
</html>"#,
            title = html_escape(&options.title),
            timestamp = html_escape(&ts),
            description = description_html,
            hostname = html_escape(&snapshot.identity.hostname),
            os_name = html_escape(&snapshot.identity.os_name),
            os_version = html_escape(&snapshot.identity.os_version),
            os_arch = html_escape(&snapshot.identity.os_arch),
            kernel = html_escape(&snapshot.identity.kernel_version),
            local_ip = html_escape(&snapshot.identity.local_ip),
            boot_time = html_escape(&snapshot.identity.boot_time),
            cpu_model = html_escape(&snapshot.cpu_info.model_name),
            cpu_usage = snapshot.cpu_metrics.global_usage_percent,
            cpu_status_class = cpu_status_class,
            cpu_phys = snapshot.cpu_info.physical_cores,
            cpu_logical = snapshot.cpu_info.logical_cores,
            cpu_temp = cpu_temp_str,
            gpu_section = gpu_section,
            mem_total = format_bytes(snapshot.memory.total_bytes),
            mem_used = format_bytes(snapshot.memory.used_bytes),
            mem_pct = mem_pct,
            mem_status_class = mem_status_class,
            swap_used = format_bytes(snapshot.memory.swap_used_bytes),
            swap_total = format_bytes(snapshot.memory.swap_total_bytes),
            storage_rows = storage_rows,
            sensor_rows = sensor_rows,
            process_rows = process_rows,
        );

        std::fs::write(&path, html)?;
        tracing::info!("HTML export complete: {:?}", path);
        Ok(path)
    }

    /// Fleet-wide CSV export: one row per metric per endpoint
    pub fn fleet_export_csv(
        &self,
        fleet_snapshot: &crate::FleetSnapshot,
    ) -> anyhow::Result<PathBuf> {
        let filename = format!(
            "ghostops-fleet-{}.csv",
            Utc::now().format("%Y%m%d-%H%M%S")
        );
        let path = self.output_dir.join(&filename);
        let mut wtr = csv::Writer::from_path(&path)?;

        wtr.write_record([
            "endpoint",
            "status",
            "health",
            "cpu_percent",
            "gpu_percent",
            "memory_percent",
            "disk_percent",
            "cpu_temp",
            "gpu_temp",
            "alerts",
            "latency_ms",
        ])?;
        for ep in &fleet_snapshot.endpoints {
            wtr.write_record([
                csv_safe(&ep.hostname),
                csv_safe(&ep.status.to_string()),
                ep.health.to_string(),
                ep.cpu_usage_percent.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                ep.gpu_usage_percent.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                ep.memory_usage_percent.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                ep.disk_usage_percent.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                ep.cpu_temp_celsius.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                ep.gpu_temp_celsius.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                ep.active_alerts.to_string(),
                ep.latency_ms.map(|v| v.to_string()).unwrap_or_default(),
            ])?;
        }
        wtr.flush()?;

        tracing::info!("Fleet CSV exported to {:?}", path);
        Ok(path)
    }

    /// Fleet-wide HTML export with tabbed navigation
    pub fn fleet_export_html(
        &self,
        fleet_snapshot: &crate::FleetSnapshot,
    ) -> anyhow::Result<PathBuf> {
        use std::io::Write;
        let filename = format!(
            "ghostops-fleet-{}.html",
            Utc::now().format("%Y%m%d-%H%M%S")
        );
        let path = self.output_dir.join(&filename);
        let mut file = std::fs::File::create(&path)?;

        write!(file, "<!DOCTYPE html><html><head><meta charset='utf-8'><title>GhostOps Fleet Report</title>")?;
        write!(file, "<style>body{{font-family:monospace;background:#0a0a0f;color:#e0e0e0;padding:20px}}table{{border-collapse:collapse;width:100%}}th,td{{border:1px solid #333;padding:8px;text-align:left}}th{{background:#1a1a2e;color:#00ffd4}}.healthy{{color:#00ffd4}}.warning{{color:#f59e0b}}.critical{{color:#ef4444}}</style></head><body>")?;
        write!(file, "<h1 style='color:#00ffd4'>GhostOps Fleet Report</h1>")?;
        write!(file, "<p>Generated: {} | Peers: {} | Online: {}</p>",
            fleet_snapshot.timestamp.format("%Y-%m-%d %H:%M:%S"),
            fleet_snapshot.total_peers,
            fleet_snapshot.online_peers,
        )?;
        write!(file, "<table><tr><th>Endpoint</th><th>Status</th><th>Health</th><th>CPU%</th><th>GPU%</th><th>MEM%</th><th>DSK%</th><th>CPU Temp</th><th>Alerts</th><th>Latency</th></tr>")?;

        for ep in &fleet_snapshot.endpoints {
            let health_class = match ep.health {
                crate::EndpointHealth::Healthy => "healthy",
                crate::EndpointHealth::Warning => "warning",
                crate::EndpointHealth::Critical => "critical",
                _ => "",
            };
            write!(file, "<tr><td>{}</td><td>{}</td><td class='{}'>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                html_escape(&ep.hostname),
                html_escape(&ep.status.to_string()),
                health_class,
                ep.health,
                ep.cpu_usage_percent.map(|v| format!("{:.1}", v)).unwrap_or_else(|| "\u{2014}".into()),
                ep.gpu_usage_percent.map(|v| format!("{:.1}", v)).unwrap_or_else(|| "\u{2014}".into()),
                ep.memory_usage_percent.map(|v| format!("{:.1}", v)).unwrap_or_else(|| "\u{2014}".into()),
                ep.disk_usage_percent.map(|v| format!("{:.1}", v)).unwrap_or_else(|| "\u{2014}".into()),
                ep.cpu_temp_celsius.map(|v| format!("{:.1}\u{00B0}C", v)).unwrap_or_else(|| "\u{2014}".into()),
                ep.active_alerts,
                ep.latency_ms.map(|v| format!("{}ms", v)).unwrap_or_else(|| "\u{2014}".into()),
            )?;
        }

        write!(file, "</table></body></html>")?;
        tracing::info!("Fleet HTML exported to {:?}", path);
        Ok(path)
    }

    // ── JSON Export ──

    pub fn export_json(
        &self,
        snapshot: &SystemSnapshot,
        _options: &ExportOptions,
    ) -> anyhow::Result<PathBuf> {
        let filename = generate_filename("json");
        let path = self.output_dir.join(&filename);
        let json = serde_json::to_string_pretty(snapshot)?;
        std::fs::write(&path, json)?;
        Ok(path)
    }
}

// ── Helpers ──

/// Escape special HTML characters to prevent stored XSS / HTML injection.
pub fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Prefix cells starting with spreadsheet formula triggers to neutralize CSV injection.
fn csv_safe(s: &str) -> String {
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_string()
    }
}

/// Generate a timestamped filename for an export.
fn generate_filename(ext: &str) -> String {
    let now = Utc::now();
    format!("ghostops_report_{}.{}", now.format("%Y%m%d_%H%M%S"), ext)
}

/// Format a byte count into a human-readable string with appropriate unit.
pub fn format_bytes(bytes: u64) -> String {
    const TB: u64 = 1_099_511_627_776;
    const GB: u64 = 1_073_741_824;
    const MB: u64 = 1_048_576;
    const KB: u64 = 1_024;

    if bytes >= TB {
        format!("{:.2} TB", bytes as f64 / TB as f64)
    } else if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.0} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_html_escape() {
        let escaped = html_escape("<script>alert(\"xss\" & 'test')</script>");
        assert_eq!(
            escaped,
            "&lt;script&gt;alert(&quot;xss&quot; &amp; &#x27;test&#x27;)&lt;/script&gt;"
        );
    }

    #[test]
    fn test_csv_safe_neutralizes_formulas() {
        assert_eq!(csv_safe("=CMD()"), "'=CMD()");
        assert_eq!(csv_safe("+1+1"), "'+1+1");
        assert_eq!(csv_safe("-2+3"), "'-2+3");
        assert_eq!(csv_safe("@SUM(A1)"), "'@SUM(A1)");
        assert_eq!(csv_safe("normal text"), "normal text");
    }
}
