//! When the print is planned again. Planning the default print takes
//! seconds, so a change waits a moment for the next one and one plan runs
//! at a time. A plan whose inputs change while it runs is stopped, and the
//! new inputs are planned once they have been still for that moment.

use photogen_core::watch::Stage;

/// Seconds after the last change before planning starts, so that dragging a
/// slider plans once when it stops rather than at every step.
pub const DEBOUNCE_S: f64 = 0.4;

/// What a running plan is doing, in the status line's words. Every stage
/// the core reports has its own: the match has no catch-all, so a stage
/// added to the core does not build here until it is given words.
pub fn stage_words(stage: Stage) -> &'static str {
    match stage {
        Stage::Sizing => "bringing the image to the print's size",
        Stage::Colors => "working out the colors the filaments can print",
        Stage::Regions => "dividing the image between the ramps",
        Stage::Stacks => "choosing a stack of filaments for every pixel",
        Stage::Heights => "choosing every pixel's height",
        Stage::Tidying => "tidying away regions too small to print well",
        Stage::Texture => "raising the base to follow the depth map",
        Stage::Cutting => "cutting the print to the subject's outline",
        Stage::Measuring => "predicting the colors and counting the cost",
    }
}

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
    /// Whether the running plan has been asked to stop.
    stopping: bool,
    /// The inputs the plan on screen (or its error) came from.
    shown: Option<u64>,
    /// The user stopped planning these inputs: nothing more is planned
    /// until they change.
    held: bool,
}

impl Schedule {
    /// The inputs changed at `now`.
    pub fn changed(&mut self, now: f64) {
        self.wanted += 1;
        self.changed_at = now;
        self.held = false;
    }

    /// The user stops the running plan: its ticket, to stop it, if one is
    /// running. The inputs are not planned again until they change.
    pub fn hold(&mut self) -> Option<u64> {
        self.held = true;
        let ticket = self.running.filter(|_| !self.stopping)?;
        self.stopping = true;
        Some(ticket)
    }

    /// Whether the user stopped planning the inputs as they are.
    pub fn held(&self) -> bool {
        self.held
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
        self.wanted > 0 && self.running.is_none() && self.shown != Some(self.wanted) && !self.held
    }

    /// A plan starts from the latest inputs; returns the ticket it reports
    /// back with.
    pub fn start(&mut self) -> u64 {
        self.running = Some(self.wanted);
        self.stopping = false;
        self.wanted
    }

    /// The running plan's ticket, once, when its inputs have changed since
    /// it started: it should be stopped, since its result would be stale.
    pub fn stop_due(&mut self) -> Option<u64> {
        match self.running {
            Some(ticket) if ticket != self.wanted && !self.stopping => {
                self.stopping = true;
                Some(ticket)
            }
            _ => None,
        }
    }

    /// The plan started with `ticket` finished, and it (or its error) is
    /// now shown.
    pub fn finished(&mut self, ticket: u64) {
        self.ended(ticket);
        self.shown = Some(ticket);
    }

    /// The plan started with `ticket` stopped without a result; what was
    /// shown before stays.
    pub fn stopped(&mut self, ticket: u64) {
        self.ended(ticket);
    }

    fn ended(&mut self, ticket: u64) {
        if self.running == Some(ticket) {
            self.running = None;
            self.stopping = false;
        }
    }

    /// Whether a plan is running, or being stopped.
    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    /// Whether the running plan has been asked to stop and has not yet.
    pub fn stopping(&self) -> bool {
        self.running.is_some() && self.stopping
    }

    /// The ticket of the running plan, if any.
    pub fn running_ticket(&self) -> Option<u64> {
        self.running
    }

    /// Whether what is shown comes from inputs that have since changed.
    pub fn stale(&self) -> bool {
        self.shown.is_some_and(|shown| shown != self.wanted)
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
        // Nothing changed, so nothing is to stop.
        assert_eq!(schedule.stop_due(), None);
        schedule.finished(ticket);
        assert!(!schedule.running() && !schedule.stale() && !schedule.due(30.0));
        assert_eq!(schedule.wait(30.0), None);
    }

    #[test]
    fn a_change_while_planning_stops_the_plan_and_plans_again_after_the_moment() {
        let mut schedule = Schedule::default();
        schedule.changed(0.0);
        let first = schedule.start();
        schedule.changed(1.0);
        // The running plan is asked to stop, once.
        assert_eq!(schedule.stop_due(), Some(first));
        assert_eq!(schedule.stop_due(), None);
        // One plan at a time: nothing starts until it has ended.
        assert!(!schedule.due(5.0));
        schedule.stopped(first);
        assert!(!schedule.running());
        // What was shown before stays; nothing was shown, so nothing is stale.
        assert!(!schedule.stale());
        // The new inputs wait out the moment from their change.
        schedule.changed(5.0);
        assert!(!schedule.due(5.1));
        assert!(schedule.due(5.0 + DEBOUNCE_S));
        let second = schedule.start();
        assert_ne!(first, second);
        assert_eq!(schedule.stop_due(), None);
        schedule.finished(second);
        assert!(!schedule.stale() && !schedule.due(9.0));
    }

    #[test]
    fn a_plan_that_finishes_before_it_can_stop_is_shown_and_followed() {
        let mut schedule = Schedule::default();
        schedule.changed(0.0);
        let first = schedule.start();
        schedule.finished(first);
        schedule.changed(1.0);
        let second = schedule.start();
        schedule.changed(2.0);
        assert_eq!(schedule.stop_due(), Some(second));
        // It ended with a result before it reached a point to stop at.
        schedule.finished(second);
        assert!(schedule.stale());
        assert!(schedule.due(2.5));
        let third = schedule.start();
        // A late report of an earlier plan leaves the running one alone.
        schedule.stopped(first);
        assert!(schedule.running());
        assert_eq!(schedule.running_ticket(), Some(third));
        schedule.finished(third);
        assert!(!schedule.running() && !schedule.stale());
    }

    #[test]
    fn a_plan_stopped_by_hand_is_not_planned_again_until_something_changes() {
        let mut schedule = Schedule::default();
        schedule.changed(0.0);
        let first = schedule.start();
        assert_eq!(schedule.hold(), Some(first));
        assert_eq!(schedule.hold(), None, "asked once");
        assert_eq!(schedule.stop_due(), None, "already being stopped");
        schedule.stopped(first);
        assert!(schedule.held() && !schedule.due(10.0) && schedule.wait(10.0).is_none());
        // A change plans again, after the moment.
        schedule.changed(11.0);
        assert!(!schedule.held() && schedule.due(11.0 + DEBOUNCE_S));
        // Stopping with nothing running only holds.
        let mut idle = Schedule::default();
        idle.changed(0.0);
        assert_eq!(idle.hold(), None);
        assert!(!idle.due(5.0));
    }

    #[test]
    fn every_stage_has_its_own_words() {
        // Listing a stage here that the core no longer has, or leaving out
        // one it has gained, fails: the second through `stage_words`'s
        // exhaustive match, which does not build without it.
        let stages = [
            Stage::Sizing,
            Stage::Colors,
            Stage::Regions,
            Stage::Stacks,
            Stage::Heights,
            Stage::Tidying,
            Stage::Texture,
            Stage::Cutting,
            Stage::Measuring,
        ];
        let words: std::collections::HashSet<&str> = stages.iter().map(|&s| stage_words(s)).collect();
        assert_eq!(words.len(), stages.len(), "two stages share their words");
        assert!(words.iter().all(|w| !w.is_empty() && w.chars().next().unwrap().is_lowercase()));
    }

    #[test]
    fn nothing_is_planned_before_inputs_are_given() {
        let schedule = Schedule::default();
        assert!(!schedule.due(100.0) && schedule.wait(100.0).is_none());
    }
}
