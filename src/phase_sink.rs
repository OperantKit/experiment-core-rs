use session_recorder::{EventSink, OklError, OklSink, OklWriter, PhaseContext};
use std::io::Write;

/// A sink that also takes the start and end of phases, which are not session
/// events. The writers of `session_recorder` are.
pub trait PhaseSink: EventSink {
    /// Take the start of a phase.
    fn write_phase_enter(
        &mut self,
        timestamp: f64,
        label: &str,
        context: &PhaseContext,
    ) -> Result<(), OklError>;

    /// Take the end of a phase and what ended it.
    fn write_phase_exit(
        &mut self,
        timestamp: f64,
        label: &str,
        ended_by: &str,
    ) -> Result<(), OklError>;
}

impl<W: Write> PhaseSink for OklWriter<W> {
    fn write_phase_enter(
        &mut self,
        timestamp: f64,
        label: &str,
        context: &PhaseContext,
    ) -> Result<(), OklError> {
        OklWriter::write_phase_enter(self, timestamp, label, context)
    }

    fn write_phase_exit(
        &mut self,
        timestamp: f64,
        label: &str,
        ended_by: &str,
    ) -> Result<(), OklError> {
        self.write_phase_exit_ended_by(timestamp, label, ended_by)
    }
}

impl PhaseSink for OklSink {
    fn write_phase_enter(
        &mut self,
        timestamp: f64,
        label: &str,
        context: &PhaseContext,
    ) -> Result<(), OklError> {
        OklSink::write_phase_enter(self, timestamp, label, context)
    }

    fn write_phase_exit(
        &mut self,
        timestamp: f64,
        label: &str,
        ended_by: &str,
    ) -> Result<(), OklError> {
        self.write_phase_exit_ended_by(timestamp, label, ended_by)
    }
}
