use crate::*;
use std::collections::HashMap;

/// Manages sensor calibration corrections in memory.
///
/// Corrections are keyed by `sensor_id` and can be loaded from the persistent
/// store, applied to live readings, or manipulated individually.
pub struct CorrectionManager {
    corrections: HashMap<String, SensorCorrection>,
}

impl Default for CorrectionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CorrectionManager {
    /// Create a new, empty `CorrectionManager`.
    pub fn new() -> Self {
        Self {
            corrections: HashMap::new(),
        }
    }

    /// Populate the in-memory correction map from the database.
    ///
    /// Any previously held corrections are replaced.  If the store query
    /// fails the error is logged and the map is left unchanged.
    pub fn load_from_store(&mut self, store: &crate::storage::GhostStore) {
        match store.get_sensor_corrections() {
            Ok(list) => {
                self.corrections.clear();
                for correction in list {
                    self.corrections
                        .insert(correction.sensor_id.clone(), correction);
                }
            }
            Err(e) => {
                tracing::error!("Failed to load sensor corrections from store: {e}");
            }
        }
    }

    /// Apply the correction for `reading.sensor_id`, if one exists.
    ///
    /// The corrected value is computed as:
    ///
    /// ```text
    /// value = (value * scale_factor) + offset
    /// ```
    ///
    /// where `scale_factor` defaults to `1.0` when not specified.
    ///
    /// If a `label_override` is present on the correction it replaces the
    /// reading's `label` field.
    pub fn apply(&self, reading: &mut SensorReading) {
        if let Some(correction) = self.corrections.get(&reading.sensor_id) {
            let scale = correction.scale_factor.unwrap_or(1.0);
            reading.value = (reading.value * scale) + correction.offset;

            if let Some(ref label) = correction.label_override {
                reading.label = label.clone();
            }
        }
    }

    /// Apply corrections to every reading in the slice.
    pub fn apply_all(&self, readings: &mut [SensorReading]) {
        for reading in readings.iter_mut() {
            self.apply(reading);
        }
    }

    /// Insert or update a correction in the in-memory map.
    pub fn set_correction(&mut self, correction: SensorCorrection) {
        self.corrections
            .insert(correction.sensor_id.clone(), correction);
    }

    /// Remove the correction for `sensor_id` from the in-memory map.
    pub fn remove_correction(&mut self, sensor_id: &str) {
        self.corrections.remove(sensor_id);
    }

    /// Return a `Vec` containing clones of all currently held corrections.
    pub fn get_corrections(&self) -> Vec<SensorCorrection> {
        self.corrections.values().cloned().collect()
    }

    /// Look up the correction for a single sensor by id.
    pub fn get_correction(&self, sensor_id: &str) -> Option<&SensorCorrection> {
        self.corrections.get(sensor_id)
    }
}
