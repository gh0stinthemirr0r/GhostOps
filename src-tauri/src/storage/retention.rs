use crate::storage::GhostStore;
use crate::MaintenanceReport;
use anyhow::Result;
use chrono::{Duration, Utc};
use std::sync::Arc;

pub struct RetentionManager {
    store: Arc<GhostStore>,
    retention_days: u32,
    compaction_threshold_days: u32,
}

impl RetentionManager {
    pub fn new(store: Arc<GhostStore>, retention_days: u32, compaction_threshold_days: u32) -> Self {
        Self {
            store,
            retention_days,
            compaction_threshold_days,
        }
    }

    pub async fn run_maintenance(&self) -> Result<MaintenanceReport> {
        let store = self.store.clone();
        let retention_days = self.retention_days;
        let compaction_threshold_days = self.compaction_threshold_days;

        tokio::task::spawn_blocking(move || {
            let start = std::time::Instant::now();
            let db_size_before = store.database_size_bytes()?;

            // Phase 1: Purge expired records
            let cutoff = Utc::now() - Duration::days(retention_days as i64);
            let purged = store.purge_before(&cutoff)?;

            // Phase 2: Downsample old snapshots
            let compaction_cutoff = Utc::now() - Duration::days(compaction_threshold_days as i64);
            let compacted = store.compact_snapshots(&compaction_cutoff)?;

            // Phase 3: VACUUM
            store.vacuum()?;

            let db_size_after = store.database_size_bytes()?;
            let elapsed = start.elapsed();

            let report = MaintenanceReport {
                timestamp: Utc::now(),
                records_purged: purged,
                snapshots_compacted: compacted,
                db_size_before_bytes: db_size_before,
                db_size_after_bytes: db_size_after,
                space_reclaimed_bytes: db_size_before.saturating_sub(db_size_after),
                duration_ms: elapsed.as_millis() as u64,
            };

            tracing::info!(
                "Maintenance complete: purged {} records, compacted {} snapshots, reclaimed {} MB in {:?}",
                report.records_purged,
                report.snapshots_compacted,
                report.space_reclaimed_bytes / (1024 * 1024),
                elapsed,
            );

            Ok(report)
        })
        .await?
    }
}
