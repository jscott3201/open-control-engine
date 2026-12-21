//! The machine that comes back from a suspend, and the process that starts after a death: what
//! the timer and the clock did meanwhile, and what the new process still has.

use super::{Engine, Host, Process, newest};
use crate::oracle::{Fact, Ticks};
use crate::script::{Duty, PERIOD, Timer, WhileDown};

impl Host<'_> {
    /// The machine runs again after a suspend.
    pub(super) fn wake(&mut self, now: Ticks) {
        let Process::Asleep {
            from,
            clock_stops,
            timer_stops,
            ..
        } = self.process
        else {
            return;
        };
        self.process = Process::Up;
        let slept = now - from;
        let own = self.setup.timer == Timer::OwnClock;
        let first = from + self.instant(self.next) - self.timer_clock(from);
        if clock_stops {
            self.offset -= slept;
        }
        if if own { clock_stops } else { timer_stops } {
            // The timer goes on where it stopped: whole periods are lost, and the rest is late.
            for lost in 0..slept / PERIOD {
                self.due(first + lost * PERIOD, self.next);
                self.next += i64::from(!own);
            }
            if !own {
                self.phase += slept % PERIOD;
            }
        } else {
            self.skip_past_instants(from, now);
        }
        if clock_stops {
            self.lost_time(Duty::ReportWakeUp);
        }
        if !own && !self.setup.any_phase {
            self.phase_moved(now);
        }
    }

    /// A new process starts. It knows what is on its disk and in its configuration, and nothing
    /// of what the clock did.
    pub(super) fn start_process(&mut self, now: Ticks) {
        let Process::Down {
            from, older, boot, ..
        } = self.process
        else {
            return;
        };
        let save = newest(&self.saves, older);
        let lost = match boot.clock {
            WhileDown::Runs => 0,
            WhileDown::Stops => from - now,
            WhileDown::BootsAtTheSave => {
                save.map_or(0, |save| self.saves[save].reading - (now + self.offset))
            }
        };
        if lost != 0 {
            self.step_clock(now, lost, Duty::ReportBackwardSteps);
        }
        if self.setup.timer == Timer::Free {
            self.restart_timer(now, boot.slip);
        }
        self.process = Process::Up;
        self.holds_value = false;
        self.held_reported = false;
        self.unreported = false;
        self.sample = None;
        self.engine = Engine::default();
        let restored = boot.restores && self.restore(older);
        if !restored {
            self.log.push(Fact::Reseeded);
        }
        if let Some(save) = save
            && restored
            && !self.duties.keep(Duty::NewTracker)
        {
            self.tracker = self.saves[save].tracker.saved();
            return;
        }
        let moved = self.setup.timer == Timer::Free && !self.setup.any_phase;
        self.take_up(
            now,
            boot.declares || moved && self.duties.keep(Duty::DeclareAgain),
        );
    }
}
