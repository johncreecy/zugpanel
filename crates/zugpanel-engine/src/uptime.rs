use std::env;
use std::process::Command;
use std::time::{Duration, Instant};

// the reloader sets this for the program it starts, with the whole seconds zugpanel ran until then
const EARLIER_UPTIME_VARIABLE: &str = "ZUGPANEL_EARLIER_UPTIME_SECONDS";

/// How long zugpanel has been running
///
/// A config reload runs the program again in the same process, so a clock that starts with the
/// program would start over at every reload. The reloader hands the uptime so far to the next
/// run, which adds it to its own. It is time that was counted, not a date, so a clock that is set
/// right after the panel started (a Pi has no clock of its own) does not change it
#[derive(Clone, Copy, Debug)]
pub struct Uptime {
    earlier: Duration,
    started_at: Instant,
}

impl Uptime {
    /// The uptime that starts now, plus what an earlier run of the program handed over, if any
    pub fn from_environment() -> Self {
        let handed_over = env::var(EARLIER_UPTIME_VARIABLE).ok();

        Self::after(earlier_from_text(handed_over.as_deref()))
    }

    /// The uptime that starts now, counting this much time as already run
    pub fn after(earlier: Duration) -> Self {
        Self {
            earlier,
            started_at: Instant::now(),
        }
    }

    /// How long zugpanel has run, over all the runs of the program since it was started
    pub fn total(&self) -> Duration {
        self.earlier + self.started_at.elapsed()
    }

    /// Tells a program that is about to start how long zugpanel has run so far
    pub fn hand_over_to(&self, command: &mut Command) {
        command.env(EARLIER_UPTIME_VARIABLE, self.total().as_secs().to_string());
    }
}

// The time handed over as text, none when it is missing or not a whole number of seconds
fn earlier_from_text(text: Option<&str>) -> Duration {
    text.and_then(|text| text.trim().parse::<u64>().ok())
        .map_or(Duration::ZERO, Duration::from_secs)
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_handed_over_is_no_earlier_time() {
        assert_eq!(earlier_from_text(None), Duration::ZERO);
    }

    #[test]
    fn whole_seconds_handed_over_are_earlier_time() {
        assert_eq!(earlier_from_text(Some("90")), Duration::from_secs(90));
    }

    #[test]
    fn text_that_is_not_a_number_is_no_earlier_time() {
        assert_eq!(earlier_from_text(Some("soon")), Duration::ZERO);
        assert_eq!(earlier_from_text(Some("-5")), Duration::ZERO);
        assert_eq!(earlier_from_text(Some("1.5")), Duration::ZERO);
        assert_eq!(earlier_from_text(Some("")), Duration::ZERO);
    }

    #[test]
    fn the_earlier_time_counts_in_the_total() {
        let uptime = Uptime::after(Duration::from_secs(3_600));

        assert!(uptime.total() >= Duration::from_secs(3_600));
        assert!(uptime.total() < Duration::from_secs(3_660));
    }

    #[test]
    fn the_uptime_is_handed_to_the_next_program_in_whole_seconds() {
        let uptime = Uptime::after(Duration::from_secs(3_600));
        let mut command = Command::new("zugpanel");

        uptime.hand_over_to(&mut command);

        let handed_over: Vec<_> = command
            .get_envs()
            .filter(|(name, _)| *name == EARLIER_UPTIME_VARIABLE)
            .collect();
        assert_eq!(handed_over.len(), 1);
        let seconds: u64 = handed_over[0]
            .1
            .and_then(|value| value.to_str())
            .and_then(|text| text.parse().ok())
            .unwrap_or(0);
        assert!((3_600..3_660).contains(&seconds), "got {seconds}");
    }
}
