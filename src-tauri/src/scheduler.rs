use crate::*;
use chrono::{DateTime, Duration, Utc};

/// Manages scheduled export jobs, tracking when each schedule is due
/// and updating run metadata after execution.
pub struct ExportScheduler {
    pub schedules: Vec<ExportSchedule>,
    pub event_tx: tokio::sync::broadcast::Sender<GhostEvent>,
}

impl ExportScheduler {
    /// Creates a new scheduler with an empty schedule list and the given
    /// broadcast channel for emitting `GhostEvent`s.
    pub fn new(event_tx: tokio::sync::broadcast::Sender<GhostEvent>) -> Self {
        Self {
            schedules: Vec::new(),
            event_tx,
        }
    }

    /// Replaces the entire schedule list with one loaded from the database.
    pub fn load_schedules(&mut self, schedules: Vec<ExportSchedule>) {
        self.schedules = schedules;
    }

    /// Appends a single schedule. If the schedule has no `next_run` set and is
    /// an `Interval` or `Cron` type, a next-run time is computed automatically.
    pub fn add_schedule(&mut self, mut schedule: ExportSchedule) {
        if schedule.next_run.is_none() {
            schedule.next_run = Self::compute_next_run(&schedule.schedule_type, Utc::now());
        }
        self.schedules.push(schedule);
    }

    /// Replaces the schedule with the matching `id`. Returns `true` if the
    /// schedule was found and updated, `false` otherwise.
    pub fn update_schedule(&mut self, id: &str, schedule: ExportSchedule) -> bool {
        if let Some(existing) = self.schedules.iter_mut().find(|s| s.id == id) {
            *existing = schedule;
            true
        } else {
            false
        }
    }

    /// Removes the schedule with the given `id`. Returns `true` if it existed.
    pub fn remove_schedule(&mut self, id: &str) -> bool {
        let before = self.schedules.len();
        self.schedules.retain(|s| s.id != id);
        self.schedules.len() < before
    }

    /// Returns a shared slice of all registered schedules.
    pub fn get_schedules(&self) -> &[ExportSchedule] {
        &self.schedules
    }

    /// Scans every enabled schedule whose `next_run` is at or before the
    /// current time. Returns the IDs of schedules that are due now.
    ///
    /// Only `Interval` and `Cron` schedule types are evaluated; `OnBoot` and
    /// `OnAlert` schedules are event-driven and never considered "due" by the
    /// time-based check.
    pub fn check_due_schedules(&mut self) -> Vec<String> {
        let now = Utc::now();
        let mut due_ids = Vec::new();

        for schedule in &self.schedules {
            if !schedule.enabled {
                continue;
            }

            match &schedule.schedule_type {
                ScheduleType::Interval { .. } | ScheduleType::Cron(_) => {
                    if let Some(next) = schedule.next_run {
                        if next <= now {
                            due_ids.push(schedule.id.clone());
                        }
                    }
                }
                // OnBoot and OnAlert are triggered externally, not by a timer.
                ScheduleType::OnBoot | ScheduleType::OnAlert { .. } => {}
            }
        }

        due_ids
    }

    /// Updates bookkeeping fields after a schedule has been executed.
    ///
    /// - Sets `last_run` to the current time.
    /// - Increments `run_count`.
    /// - Computes and stores the next `next_run` value.
    /// - Records any error message in `last_error`.
    /// - Emits a `GhostEvent::ScheduledExportTriggered` on the broadcast channel.
    pub fn mark_completed(&mut self, id: &str, error: Option<String>) {
        let now = Utc::now();

        if let Some(schedule) = self.schedules.iter_mut().find(|s| s.id == id) {
            schedule.last_run = Some(now);
            schedule.run_count += 1;
            schedule.last_error = error;
            schedule.next_run = Self::compute_next_run(&schedule.schedule_type, now);

            let _ = self.event_tx.send(GhostEvent::ScheduledExportTriggered {
                schedule_id: schedule.id.clone(),
                format: format!("{:?}", schedule.format),
            });
        }
    }

    /// Determines the next run time for a given schedule type, starting from
    /// the provided `from` timestamp.
    ///
    /// - `Interval { hours }` -- returns `from + hours`.
    /// - `Cron(_)` -- returns `None` (cron evaluation is not yet implemented).
    /// - `OnBoot` -- returns `None` (triggered at application start only).
    /// - `OnAlert { .. }` -- returns `None` (triggered by alert events).
    pub fn compute_next_run(
        schedule_type: &ScheduleType,
        from: DateTime<Utc>,
    ) -> Option<DateTime<Utc>> {
        match schedule_type {
            ScheduleType::Interval { hours } => {
                Some(from + Duration::hours(*hours as i64))
            }
            // TODO: integrate a cron expression parser (e.g. `cron` crate) to
            // resolve the next fire time from the expression string.
            ScheduleType::Cron(_) => None,
            ScheduleType::OnBoot => None,
            ScheduleType::OnAlert { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    /// Helper: create a minimal `ExportSchedule` with sensible defaults.
    fn make_schedule(id: &str, schedule_type: ScheduleType) -> ExportSchedule {
        ExportSchedule {
            id: id.to_string(),
            name: format!("Test schedule {id}"),
            enabled: true,
            schedule_type,
            format: ExportFormat::Json,
            scope: ExportScope::default(),
            output_directory: "/tmp/exports".to_string(),
            filename_template: "export-{date}".to_string(),
            post_actions: Vec::new(),
            last_run: None,
            next_run: None,
            run_count: 0,
            last_error: None,
            created_at: Utc::now(),
        }
    }

    fn make_event_tx() -> tokio::sync::broadcast::Sender<GhostEvent> {
        let (tx, _rx) = tokio::sync::broadcast::channel(16);
        tx
    }

    #[test]
    fn test_new_scheduler_is_empty() {
        let scheduler = ExportScheduler::new(make_event_tx());
        assert!(scheduler.get_schedules().is_empty());
    }

    #[test]
    fn test_load_schedules() {
        let mut scheduler = ExportScheduler::new(make_event_tx());
        let schedules = vec![
            make_schedule("s1", ScheduleType::Interval { hours: 6 }),
            make_schedule("s2", ScheduleType::OnBoot),
        ];
        scheduler.load_schedules(schedules);
        assert_eq!(scheduler.get_schedules().len(), 2);
    }

    #[test]
    fn test_add_schedule_computes_next_run() {
        let mut scheduler = ExportScheduler::new(make_event_tx());
        let schedule = make_schedule("s1", ScheduleType::Interval { hours: 12 });
        scheduler.add_schedule(schedule);

        let s = &scheduler.get_schedules()[0];
        assert!(s.next_run.is_some(), "next_run should be populated for Interval");
    }

    #[test]
    fn test_add_schedule_on_boot_no_next_run() {
        let mut scheduler = ExportScheduler::new(make_event_tx());
        let schedule = make_schedule("s1", ScheduleType::OnBoot);
        scheduler.add_schedule(schedule);

        let s = &scheduler.get_schedules()[0];
        assert!(s.next_run.is_none(), "OnBoot should not have next_run");
    }

    #[test]
    fn test_update_schedule() {
        let mut scheduler = ExportScheduler::new(make_event_tx());
        scheduler.add_schedule(make_schedule("s1", ScheduleType::OnBoot));

        let mut updated = make_schedule("s1", ScheduleType::Interval { hours: 1 });
        updated.name = "Updated".to_string();

        assert!(scheduler.update_schedule("s1", updated));
        assert_eq!(scheduler.get_schedules()[0].name, "Updated");
    }

    #[test]
    fn test_update_nonexistent_returns_false() {
        let mut scheduler = ExportScheduler::new(make_event_tx());
        assert!(!scheduler.update_schedule("nope", make_schedule("nope", ScheduleType::OnBoot)));
    }

    #[test]
    fn test_remove_schedule() {
        let mut scheduler = ExportScheduler::new(make_event_tx());
        scheduler.add_schedule(make_schedule("s1", ScheduleType::OnBoot));
        scheduler.add_schedule(make_schedule("s2", ScheduleType::OnBoot));

        assert!(scheduler.remove_schedule("s1"));
        assert_eq!(scheduler.get_schedules().len(), 1);
        assert_eq!(scheduler.get_schedules()[0].id, "s2");
    }

    #[test]
    fn test_remove_nonexistent_returns_false() {
        let mut scheduler = ExportScheduler::new(make_event_tx());
        assert!(!scheduler.remove_schedule("ghost"));
    }

    #[test]
    fn test_check_due_schedules() {
        let mut scheduler = ExportScheduler::new(make_event_tx());

        // Schedule that is overdue (next_run in the past).
        let mut overdue = make_schedule("overdue", ScheduleType::Interval { hours: 1 });
        overdue.next_run = Some(Utc::now() - Duration::minutes(5));
        scheduler.load_schedules(vec![overdue]);

        let due = scheduler.check_due_schedules();
        assert_eq!(due, vec!["overdue".to_string()]);
    }

    #[test]
    fn test_check_due_schedules_skips_disabled() {
        let mut scheduler = ExportScheduler::new(make_event_tx());

        let mut disabled = make_schedule("dis", ScheduleType::Interval { hours: 1 });
        disabled.enabled = false;
        disabled.next_run = Some(Utc::now() - Duration::minutes(5));
        scheduler.load_schedules(vec![disabled]);

        let due = scheduler.check_due_schedules();
        assert!(due.is_empty());
    }

    #[test]
    fn test_check_due_schedules_ignores_on_boot() {
        let mut scheduler = ExportScheduler::new(make_event_tx());

        let mut boot = make_schedule("boot", ScheduleType::OnBoot);
        boot.next_run = Some(Utc::now() - Duration::minutes(10));
        scheduler.load_schedules(vec![boot]);

        let due = scheduler.check_due_schedules();
        assert!(due.is_empty(), "OnBoot schedules should not be time-checked");
    }

    #[test]
    fn test_mark_completed_updates_fields() {
        let mut scheduler = ExportScheduler::new(make_event_tx());

        let mut s = make_schedule("s1", ScheduleType::Interval { hours: 6 });
        s.next_run = Some(Utc::now() - Duration::minutes(1));
        scheduler.load_schedules(vec![s]);

        scheduler.mark_completed("s1", None);

        let s = &scheduler.get_schedules()[0];
        assert_eq!(s.run_count, 1);
        assert!(s.last_run.is_some());
        assert!(s.next_run.is_some());
        assert!(s.last_error.is_none());
    }

    #[test]
    fn test_mark_completed_records_error() {
        let mut scheduler = ExportScheduler::new(make_event_tx());
        scheduler.add_schedule(make_schedule("s1", ScheduleType::Interval { hours: 1 }));

        scheduler.mark_completed("s1", Some("disk full".to_string()));

        let s = &scheduler.get_schedules()[0];
        assert_eq!(s.last_error.as_deref(), Some("disk full"));
    }

    #[test]
    fn test_compute_next_run_interval() {
        let from = Utc::now();
        let next = ExportScheduler::compute_next_run(
            &ScheduleType::Interval { hours: 3 },
            from,
        );
        assert_eq!(next, Some(from + Duration::hours(3)));
    }

    #[test]
    fn test_compute_next_run_cron_returns_none() {
        let next = ExportScheduler::compute_next_run(
            &ScheduleType::Cron("0 0 * * *".to_string()),
            Utc::now(),
        );
        assert!(next.is_none(), "Cron support is a placeholder");
    }

    #[test]
    fn test_compute_next_run_on_boot_returns_none() {
        let next = ExportScheduler::compute_next_run(&ScheduleType::OnBoot, Utc::now());
        assert!(next.is_none());
    }

    #[test]
    fn test_compute_next_run_on_alert_returns_none() {
        let next = ExportScheduler::compute_next_run(
            &ScheduleType::OnAlert {
                severity: AlertSeverity::Critical,
            },
            Utc::now(),
        );
        assert!(next.is_none());
    }
}
