use crate::*;
use chrono::Utc;

/// Thermal trend predictor using simple linear regression.
///
/// Analyzes recent temperature sensor readings within a configurable window
/// and produces predictions about future thermal behavior, including estimated
/// times to reach warning and critical thresholds.
pub struct ThermalPredictor {
    pub prediction_window_minutes: u32,
}

impl ThermalPredictor {
    /// Create a new predictor with the given look-back window in minutes.
    pub fn new(window_minutes: u32) -> Self {
        Self {
            prediction_window_minutes: window_minutes,
        }
    }

    /// Predict thermal trend for a single sensor.
    ///
    /// Filters readings to the configured prediction window, performs linear
    /// regression on elapsed-minutes vs temperature, and returns a
    /// [`ThermalPrediction`] when the fit is meaningful (r² >= 0.5 and at
    /// least 10 data points).
    pub fn predict(
        &self,
        sensor_id: &str,
        sensor_label: &str,
        readings: &[SensorReading],
        warning_threshold: f64,
        critical_threshold: f64,
    ) -> Option<ThermalPrediction> {
        let now = Utc::now();
        let window = chrono::Duration::minutes(self.prediction_window_minutes as i64);
        let cutoff = now - window;

        // Filter readings that fall within the prediction window.
        let windowed: Vec<&SensorReading> = readings
            .iter()
            .filter(|r| r.timestamp >= cutoff)
            .collect();

        // Need a reasonable number of data points for a useful regression.
        if windowed.len() < 10 {
            return None;
        }

        // Build (x, y) pairs where x = elapsed minutes since the oldest
        // reading in the window, and y = temperature value.
        let t_origin = windowed
            .iter()
            .map(|r| r.timestamp)
            .min()
            .unwrap();

        let points: Vec<(f64, f64)> = windowed
            .iter()
            .map(|r| {
                let elapsed_minutes =
                    (r.timestamp - t_origin).num_milliseconds() as f64 / 60_000.0;
                (elapsed_minutes, r.value)
            })
            .collect();

        let n = points.len() as f64;

        // ── Simple linear regression ──
        //   y = slope * x + intercept
        let sum_x: f64 = points.iter().map(|(x, _)| x).sum();
        let sum_y: f64 = points.iter().map(|(_, y)| y).sum();
        let sum_xx: f64 = points.iter().map(|(x, _)| x * x).sum();
        let sum_xy: f64 = points.iter().map(|(x, y)| x * y).sum();

        let denom = n * sum_xx - sum_x * sum_x;
        if denom.abs() < f64::EPSILON {
            return None;
        }

        let slope = (n * sum_xy - sum_x * sum_y) / denom;
        let intercept = (sum_y - slope * sum_x) / n;

        // ── Coefficient of determination (r²) ──
        let mean_y = sum_y / n;
        let ss_tot: f64 = points.iter().map(|(_, y)| (y - mean_y).powi(2)).sum();
        let ss_res: f64 = points
            .iter()
            .map(|(x, y)| {
                let predicted = slope * x + intercept;
                (y - predicted).powi(2)
            })
            .sum();

        let r_squared = if ss_tot.abs() < f64::EPSILON {
            // Constant/flat readings have zero variance — treat as a perfect stable fit.
            1.0
        } else {
            1.0 - ss_res / ss_tot
        };

        // Discard weak fits.
        if r_squared < 0.5 {
            return None;
        }

        // ── Trend direction ──
        // slope is in °C per minute.
        let trend_direction = if slope > 0.5 {
            TrendDirection::Rising
        } else if slope < -0.5 {
            TrendDirection::Falling
        } else {
            TrendDirection::Stable
        };

        // Current value is the latest reading's temperature by timestamp.
        let current_value = windowed
            .iter()
            .max_by_key(|r| r.timestamp)
            .map(|r| r.value)
            .unwrap_or(0.0);

        // Minutes elapsed from t_origin to now (projection baseline).
        let now_x = (now - t_origin).num_milliseconds() as f64 / 60_000.0;

        // ── ETA calculations ──
        // Only meaningful when the temperature is actively climbing.
        let warning_eta_minutes = if slope > 0.0 && current_value < warning_threshold {
            let minutes_to_warning = (warning_threshold - current_value) / slope;
            Some(minutes_to_warning)
        } else {
            None
        };

        let critical_eta_minutes = if slope > 0.0 && current_value < critical_threshold {
            let minutes_to_critical = (critical_threshold - current_value) / slope;
            Some(minutes_to_critical)
        } else {
            None
        };

        // ── Forward projections ──
        let predicted_value_10m = Some(slope * (now_x + 10.0) + intercept);
        let predicted_value_30m = Some(slope * (now_x + 30.0) + intercept);

        Some(ThermalPrediction {
            sensor_id: sensor_id.to_string(),
            sensor_label: sensor_label.to_string(),
            current_value,
            trend_slope: slope,
            trend_direction,
            r_squared,
            warning_eta_minutes,
            critical_eta_minutes,
            prediction_window_minutes: self.prediction_window_minutes,
            predicted_value_10m,
            predicted_value_30m,
        })
    }

    /// Predict thermal trends for every temperature sensor present in the
    /// shared sensor history map.
    ///
    /// Non-temperature sensors and sensors with insufficient data are silently
    /// skipped.
    pub fn predict_all(
        &self,
        sensor_history: &dashmap::DashMap<String, Vec<SensorReading>>,
    ) -> Vec<ThermalPrediction> {
        let mut predictions = Vec::new();

        for entry in sensor_history.iter() {
            let sensor_id = entry.key();
            let readings = entry.value();

            // Only process temperature sensors.
            let is_temperature = readings
                .last()
                .map(|r| r.category == SensorCategory::Temperature)
                .unwrap_or(false);

            if !is_temperature {
                continue;
            }

            let sensor_label = readings
                .last()
                .map(|r| r.label.clone())
                .unwrap_or_default();

            // Derive thresholds from the sensor's own critical_threshold when
            // available; otherwise fall back to reasonable defaults.
            let critical_threshold = readings
                .last()
                .and_then(|r| r.critical_threshold)
                .unwrap_or(95.0);

            // Warning threshold is set 10 degrees below critical.
            let warning_threshold = critical_threshold - 10.0;

            if let Some(prediction) = self.predict(
                sensor_id,
                &sensor_label,
                readings,
                warning_threshold,
                critical_threshold,
            ) {
                predictions.push(prediction);
            }
        }

        predictions
    }
}

impl Default for ThermalPredictor {
    fn default() -> Self {
        Self {
            prediction_window_minutes: 10,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Utc};

    /// Helper: build a sequence of synthetic temperature readings with a
    /// constant rate of change (°C per minute).
    fn make_readings(
        count: usize,
        start_temp: f64,
        rate_per_minute: f64,
        interval_secs: i64,
    ) -> Vec<SensorReading> {
        let now = Utc::now();
        let total_secs = (count as i64 - 1) * interval_secs;
        let start_time = now - Duration::seconds(total_secs);

        (0..count)
            .map(|i| {
                let ts = start_time + Duration::seconds(i as i64 * interval_secs);
                let elapsed_minutes = (i as f64 * interval_secs as f64) / 60.0;
                SensorReading {
                    timestamp: ts,
                    sensor_id: "cpu_temp_0".into(),
                    label: "CPU Package".into(),
                    category: SensorCategory::Temperature,
                    value: start_temp + rate_per_minute * elapsed_minutes,
                    unit: "°C".into(),
                    min_value: None,
                    max_value: None,
                    critical_threshold: Some(95.0),
                    status: SensorStatus::Normal,
                }
            })
            .collect()
    }

    #[test]
    fn test_rising_trend_detected() {
        // 1 °C / minute rise — clearly above the 0.5 threshold.
        let readings = make_readings(30, 60.0, 1.0, 10);
        let predictor = ThermalPredictor::new(10);
        let pred = predictor
            .predict("cpu_temp_0", "CPU Package", &readings, 80.0, 95.0)
            .expect("should produce a prediction");

        assert_eq!(pred.trend_direction, TrendDirection::Rising);
        assert!(pred.trend_slope > 0.5);
        assert!(pred.r_squared > 0.9);
        assert!(pred.warning_eta_minutes.is_some());
        assert!(pred.critical_eta_minutes.is_some());
    }

    #[test]
    fn test_stable_trend_detected() {
        // Flat readings — slope = 0, ss_tot = 0 -> Stable with r² = 1.0.
        let readings = make_readings(30, 55.0, 0.0, 10);
        let predictor = ThermalPredictor::new(10);
        let pred = predictor
            .predict("cpu_temp_0", "CPU Package", &readings, 80.0, 95.0)
            .expect("constant sensor should return Stable prediction");

        assert_eq!(pred.trend_direction, TrendDirection::Stable);
        assert_eq!(pred.r_squared, 1.0);
        assert!(pred.warning_eta_minutes.is_none());
        assert!(pred.critical_eta_minutes.is_none());
    }

    #[test]
    fn test_falling_trend_detected() {
        // -1 °C / minute drop.
        let readings = make_readings(30, 80.0, -1.0, 10);
        let predictor = ThermalPredictor::new(10);
        let pred = predictor
            .predict("cpu_temp_0", "CPU Package", &readings, 80.0, 95.0)
            .expect("should produce a prediction");

        assert_eq!(pred.trend_direction, TrendDirection::Falling);
        assert!(pred.trend_slope < -0.5);
        // No ETAs when falling.
        assert!(pred.warning_eta_minutes.is_none());
        assert!(pred.critical_eta_minutes.is_none());
    }

    #[test]
    fn test_insufficient_data_returns_none() {
        let readings = make_readings(5, 60.0, 1.0, 10);
        let predictor = ThermalPredictor::new(10);
        let result = predictor.predict("cpu_temp_0", "CPU Package", &readings, 80.0, 95.0);
        assert!(result.is_none());
    }

    #[test]
    fn test_default_window() {
        let predictor = ThermalPredictor::default();
        assert_eq!(predictor.prediction_window_minutes, 10);
    }

    #[test]
    fn test_predict_all_filters_temperature_only() {
        let history: dashmap::DashMap<String, Vec<SensorReading>> = dashmap::DashMap::new();

        // Temperature sensor with a clear trend.
        history.insert("cpu_temp_0".into(), make_readings(30, 60.0, 1.0, 10));

        // Voltage sensor — should be skipped.
        let mut voltage_readings = make_readings(30, 1.2, 0.001, 10);
        for r in &mut voltage_readings {
            r.sensor_id = "cpu_vcore".into();
            r.label = "CPU Vcore".into();
            r.category = SensorCategory::Voltage;
        }
        history.insert("cpu_vcore".into(), voltage_readings);

        let predictor = ThermalPredictor::new(10);
        let predictions = predictor.predict_all(&history);

        // Only the temperature sensor should produce a prediction.
        assert_eq!(predictions.len(), 1);
        assert_eq!(predictions[0].sensor_id, "cpu_temp_0");
    }
}
