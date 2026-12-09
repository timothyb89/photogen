//! When the print is planned again. Planning the default print takes
//! seconds, so a change waits a moment for the next one, one plan runs at a
//! time, and a plan made from inputs that have since changed is followed by
//! another.

/// Seconds after the last change before planning starts, so that dragging a
/// slider plans once when it stops rather than at every step.
pub const DEBOUNCE_S: f64 = 0.4;

/// Which state of the inputs has been planned, is being planned and is
/// wanted. Times are seconds on any steady clock.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Schedule {
    /// Counts changes to the inputs.
    wanted: u64,
    /// When the inputs last changed.
    changed_at: f64,
    /// The inputs a running plan was started from.
    running: Option<u64>,
    /// The inputs the plan on screen (or its error) came from.
    shown: Option<u64>,
}

impl Schedule {
    /// The inputs changed at `now`.
    pub fn changed(&mut self, now: f64) {
        self.wanted += 1;
        self.changed_at = now;
    }

    /// Whether a plan should start now: nothing is running, what is shown
    /// is not of the latest inputs, and they have been still for a moment.
    pub fn due(&self, now: f64) -> bool {
        self.waiting() && now - self.changed_at >= DEBOUNCE_S
    }

    /// Seconds until a plan will be due, for waking the screen then; `None`
    /// when nothing is waiting or a plan is running.
    pub fn wait(&self, now: f64) -> Option<f64> {
        self.waiting().then(|| (self.changed_at + DEBOUNCE_S - now).max(0.0))
    }

    /// Inputs have been given and not yet planned, and nothing is running.
    fn waiting(&self) -> bool {
        self.wanted > 0 && self.running.is_none() && self.shown != Some(self.wanted)
    }

    /// A plan starts from the latest inputs; returns the ticket it reports
    /// back with.
    pub fn start(&mut self) -> u64 {
        self.running = Some(self.wanted);
        self.wanted
    }

    /// The plan started with `ticket` finished, and is now shown.
    pub fn finished(&mut self, ticket: u64) {
        if self.running == Some(ticket) {
            self.running = None;
        }
        self.shown = Some(ticket);
    }

    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    /// Whether what is shown comes from inputs that have since changed.
    pub fn stale(&self) -> bool {
        self.shown.is_some_and(|shown| shown != self.wanted)
    }

    /// Forget what is shown, as when the inputs can no longer be planned.
    pub fn clear(&mut self) {
        self.shown = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_planned_once_the_inputs_have_been_still() {
        let mut schedule = Schedule::default();
        schedule.changed(10.0);
        assert!(!schedule.due(10.1));
        assert!((schedule.wait(10.1).unwrap() - (DEBOUNCE_S - 0.1)).abs() < 1e-9);
        // Another change before the moment passes restarts it.
        schedule.changed(10.3);
        assert!(!schedule.due(10.5));
        assert!(schedule.due(10.3 + DEBOUNCE_S));
        let ticket = schedule.start();
        assert!(schedule.running() && !schedule.due(20.0) && schedule.wait(20.0).is_none());
        schedule.finished(ticket);
        assert!(!schedule.running() && !schedule.stale() && !schedule.due(30.0));
        assert_eq!(schedule.wait(30.0), None);
    }

    #[test]
    fn a_change_while_planning_plans_again_when_it_finishes() {
        let mut schedule = Schedule::default();
        schedule.changed(0.0);
        let first = schedule.start();
        schedule.changed(1.0);
        // One plan at a time, however long ago the change was.
        assert!(!schedule.due(5.0));
        schedule.finished(first);
        assert!(schedule.stale());
        assert!(schedule.due(5.0));
        let second = schedule.start();
        assert_ne!(first, second);
        schedule.finished(second);
        assert!(!schedule.stale() && !schedule.due(6.0));
    }

    #[test]
    fn a_plan_finished_after_a_newer_one_started_does_not_stop_it() {
        let mut schedule = Schedule::default();
        schedule.changed(0.0);
        let first = schedule.start();
        schedule.changed(1.0);
        schedule.finished(first);
        let second = schedule.start();
        // A late report of the first plan leaves the second running.
        schedule.finished(first);
        assert!(schedule.running());
        schedule.finished(second);
        assert!(!schedule.running() && !schedule.stale());
    }

    #[test]
    fn nothing_is_planned_before_inputs_are_given() {
        let schedule = Schedule::default();
        assert!(!schedule.due(100.0) && schedule.wait(100.0).is_none());
        let mut cleared = Schedule::default();
        cleared.changed(0.0);
        let ticket = cleared.start();
        cleared.finished(ticket);
        cleared.clear();
        assert!(!cleared.stale());
    }
}
