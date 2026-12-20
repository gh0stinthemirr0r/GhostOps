use crate::{GpuInfo, GpuMetrics};
use anyhow::Result;
use chrono::{DateTime, Utc};

/// Unified interface for GPU vendor backends
pub trait GpuBackend: Send + Sync {
    fn enumerate(&self) -> Result<Vec<GpuInfo>>;
    fn collect_metrics(&self, timestamp: DateTime<Utc>) -> Result<Vec<GpuMetrics>>;
    fn vendor(&self) -> &str;
    fn available(&self) -> bool;
}
