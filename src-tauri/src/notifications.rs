use crate::{Alert, AlertSeverity, NotificationPrefs};
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

pub fn dispatch_alert_notification(
    app: &AppHandle,
    alert: &Alert,
    prefs: &NotificationPrefs,
) {
    if !prefs.enabled { return; }
    if !severity_meets_minimum(&alert.severity, &prefs.min_severity) { return; }
    if is_dnd_active(prefs) { return; }

    let title = match alert.severity {
        AlertSeverity::Critical | AlertSeverity::Emergency =>
            format!("CRITICAL: {}", alert.title),
        AlertSeverity::Warning =>
            format!("WARNING: {}", alert.title),
        AlertSeverity::Info =>
            format!("INFO: {}", alert.title),
    };

    let body = match (alert.current_value, alert.threshold) {
        (Some(val), Some(thresh)) =>
            format!("{} (current: {:.1}, threshold: {:.1})", alert.message, val, thresh),
        _ => alert.message.clone(),
    };

    let _ = app.notification()
        .builder()
        .title(&title)
        .body(&body)
        .show();
}

fn severity_meets_minimum(actual: &AlertSeverity, minimum: &AlertSeverity) -> bool {
    let rank = |s: &AlertSeverity| match s {
        AlertSeverity::Info => 0,
        AlertSeverity::Warning => 1,
        AlertSeverity::Critical => 2,
        AlertSeverity::Emergency => 3,
    };
    rank(actual) >= rank(minimum)
}

fn is_dnd_active(prefs: &NotificationPrefs) -> bool {
    match (prefs.dnd_start_hour, prefs.dnd_end_hour) {
        (Some(start), Some(end)) => {
            let now = chrono::Local::now().format("%H").to_string().parse::<u8>().unwrap_or(0);
            if start <= end {
                now >= start && now < end
            } else {
                now >= start || now < end
            }
        }
        _ => false,
    }
}
