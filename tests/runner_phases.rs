//! Phases without a schedule (habituation and the like) around the session.

mod common;

use common::{conc, fr, runner, Trace};
use experiment_core::{ExitCondition, PhaseSink, PhaseSpan, SessionError, SessionRunner};
use serde_json::{json, Value};
use session_recorder::{
    read_str, EventSink, MemorySink, OklError, OklWriter, PhaseContext, PhaseKind, SessionEvent,
    SessionMeta,
};

fn no_context() -> PhaseContext {
    PhaseContext::default()
}

fn location(name: &str) -> PhaseContext {
    PhaseContext {
        location: Some(name.into()),
        ..PhaseContext::default()
    }
}

fn okl_runner(spec: &Value, exit: Option<ExitCondition>) -> SessionRunner<MemorySink> {
    let mut log = OklWriter::new(Vec::new());
    log.write_header(&SessionMeta::new("demo", "ManualClock", 0.0))
        .unwrap();
    SessionRunner::new(spec, exit, log).unwrap()
}

/// A habituation from 0 to `end` with responses at `times`.
fn habituate<S: PhaseSink>(r: &mut SessionRunner<S>, times: &[f64], end: f64) {
    r.begin_phase("habituation", 0.0, &no_context()).unwrap();
    for &t in times {
        r.handle_response(t, None).unwrap();
    }
    r.end_phase(end, "experimenter").unwrap();
}

fn state_error(result: Result<(), SessionError>) -> String {
    match result {
        Err(SessionError::State(message)) => message,
        other => panic!("{other:?}"),
    }
}

// The schedule does not see the responses of the phase.

#[test]
fn fr1_does_not_reinforce_on_the_first_tick_after_habituation() {
    let mut r = runner(&fr(1), None);
    habituate(&mut r, &[1.0], 5.0);
    r.start(5.0).unwrap();
    r.handle_tick(5.1).unwrap();
    assert!(!r.is_reinforcing());
    r.handle_response(6.0, None).unwrap();
    assert!(r.is_reinforcing());
}

#[test]
fn habituation_responses_do_not_count_toward_the_ratio() {
    let mut r = runner(&fr(3), None);
    habituate(&mut r, &[1.0, 2.0], 5.0);
    r.start(5.0).unwrap();
    r.handle_response(6.0, None).unwrap();
    r.handle_response(7.0, None).unwrap();
    assert!(!r.is_reinforcing());
    assert_eq!(r.total_responses(), 2);
    r.handle_response(8.0, None).unwrap();
    assert!(r.is_reinforcing());
}

#[test]
fn a_time_limit_counts_from_start() {
    let ext = json!({"type": "EXT", "params": {}});
    let mut r = runner(&ext, Some(ExitCondition::TimeLimit(10.0)));
    r.begin_phase("habituation", 0.0, &no_context()).unwrap();
    r.handle_response(1.0, None).unwrap();
    r.handle_tick(30.0).unwrap(); // longer than the limit: still the habituation
    r.end_phase(60.0, "experimenter").unwrap();
    r.start(60.0).unwrap();
    r.handle_tick(69.9).unwrap();
    assert!(!r.is_finished());
    r.handle_tick(70.0).unwrap();
    assert!(r.is_finished());
}

/// The same responses relative to `start` get the same reinforcers.
#[test]
fn a_session_after_a_phase_runs_as_one_that_starts_at_zero() {
    let fi = |s: f64| json!({"type": "FI", "params": {"interval": s}});
    let vi = json!({"type": "VI", "params": {"mean_interval": 10.0, "seed": 7}});
    let schedules = [
        fr(3),
        fi(10.0),
        vi.clone(),
        json!({"type": "FT", "params": {"interval": 10.0}}),
        json!({"type": "DRL", "params": {"interval": 2.0}}),
        conc(vi, fi(7.0)),
    ];
    let reinforcers = |spec: &Value, start: f64, habituation: bool| {
        let mut r = okl_runner(spec, None);
        if habituation {
            habituate(&mut r, &[1.0], start);
        }
        r.start(start).unwrap();
        for i in 1..400 {
            let t = start + f64::from(i) * 0.5;
            if r.is_reinforcing() {
                r.end_reinforcement(t).unwrap();
            } else if i % 5 != 0 {
                r.handle_tick(t).unwrap();
            } else if r.is_concurrent() {
                r.handle_response_on(i as usize / 60 % 2, t, None).unwrap();
            } else {
                r.handle_response(t, None).unwrap();
            }
        }
        let log = read_str(&r.into_sink().into_string(), Default::default()).unwrap();
        log.events
            .iter()
            .filter_map(|e| match e {
                SessionEvent::ReinforcerStart(e) => Some((e.timestamp - start, e.operandum)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    for spec in &schedules {
        let expected = reinforcers(spec, 0.0, false);
        assert!(expected.len() > 5, "{spec}: {expected:?}");
        assert_eq!(reinforcers(spec, 64.0, true), expected, "{spec}");
    }
}

// What is recorded.

#[test]
fn the_log_holds_the_phases_and_what_ended_them() {
    let mut r = okl_runner(&fr(2), Some(ExitCondition::ReinforcementCount(1)));
    habituate(&mut r, &[12.5], 60.0);
    r.start_as_phase("training", 60.0, &no_context()).unwrap();
    r.handle_response(61.0, None).unwrap();
    r.handle_response(62.0, None).unwrap();
    r.end_reinforcement(65.0).unwrap();
    r.begin_phase("post_session", 65.0, &no_context()).unwrap();
    r.handle_response(70.0, None).unwrap();
    r.end_phase(90.0, "time").unwrap();

    let text = r.into_sink().into_string();
    let body: Vec<_> = text.split_once("# ---\n").unwrap().1.lines().collect();
    assert_eq!(
        body,
        [
            "0.0\tphase_enter\thabituation\t-\t-\t-\t-",
            "12.5\tresponse\t1\t-\t-",
            "60.0\tphase_exit\thabituation\texperimenter",
            "60.0\tphase_enter\ttraining\t-\t-\t-\t-",
            "60.0\tstate_change\tIDLE\tRUNNING",
            "61.0\tresponse\t2\t-\t-",
            "62.0\tresponse\t3\t-\t-",
            "62.0\treinforcer_start\t1\t1.0\t-",
            "62.0\tstate_change\tRUNNING\tREINFORCING",
            "65.0\treinforcer_end\t1\t-",
            "65.0\tstate_change\tREINFORCING\tRUNNING",
            "65.0\tstate_change\tRUNNING\tFINISHED",
            "65.0\tphase_exit\ttraining\treinforcers",
            "65.0\tphase_enter\tpost_session\t-\t-\t-\t-",
            "70.0\tresponse\t4\t-\t-",
            "90.0\tphase_exit\tpost_session\ttime",
        ]
    );
}

#[test]
fn phases_count_their_own_responses() {
    let mut r = runner(&fr(1), Some(ExitCondition::ReinforcementCount(1)));
    habituate(&mut r, &[1.0, 2.0], 5.0);
    r.start_as_phase("training", 5.0, &no_context()).unwrap();
    r.handle_response(6.0, None).unwrap();
    r.end_reinforcement(7.0).unwrap();
    r.begin_phase("post_session", 7.0, &no_context()).unwrap();
    r.handle_response(8.0, None).unwrap();
    let span = |label: &str, start_time, end: Option<(f64, &str)>, responses| PhaseSpan {
        label: label.into(),
        start_time,
        end_time: end.map(|(t, _)| t),
        ended_by: end.map(|(_, by)| by.into()),
        responses,
    };
    assert_eq!(
        r.phases(),
        [
            span("habituation", 0.0, Some((5.0, "experimenter")), 2),
            span("training", 5.0, Some((7.0, "reinforcers")), 1),
            span("post_session", 7.0, None, 1),
        ]
    );
    assert_eq!(r.total_responses(), 1);
}

#[test]
fn a_time_limit_closes_the_phase_of_the_session() {
    let ext = json!({"type": "EXT", "params": {}});
    let mut r = runner(&ext, Some(ExitCondition::TimeLimit(10.0)));
    r.start_as_phase("extinction", 0.0, &no_context()).unwrap();
    r.handle_response(12.5, None).unwrap(); // past the limit: ends the session
    assert_eq!(
        r.sink().0,
        [
            "<extinction@0",
            "RUNNING@0",
            "FINISHED@12.5",
            ">extinction:time@12.5"
        ]
    );
    assert_eq!(r.phases()[0].responses, 0);
}

#[test]
fn the_context_reaches_the_log() {
    let mut r = okl_runner(&fr(1), None);
    r.begin_phase("habituation", 0.0, &location("chamber A"))
        .unwrap();
    r.end_phase(1.0, "experimenter").unwrap();
    r.start_as_phase("training", 1.0, &location("chamber B"))
        .unwrap();
    let log = read_str(&r.into_sink().into_string(), Default::default()).unwrap();
    let entered: Vec<_> = log
        .phase_markers
        .iter()
        .filter(|m| m.kind == PhaseKind::Enter)
        .map(|m| m.context.location.as_deref().unwrap())
        .collect();
    assert_eq!(entered, ["chamber A", "chamber B"]);
}

#[test]
fn a_concurrent_phase_records_the_operandum_without_counting_it() {
    let mut r = runner(&conc(fr(2), fr(2)), None);
    r.begin_phase("habituation", 0.0, &no_context()).unwrap();
    r.handle_response_on(1, 1.0, None).unwrap();
    r.handle_response(2.0, None).unwrap();
    assert!(r.handle_response_on(2, 3.0, None).is_err());
    r.end_phase(5.0, "experimenter").unwrap();
    assert_eq!(r.phases()[0].responses, 2);
    r.start(5.0).unwrap();
    r.handle_response_on(1, 6.0, None).unwrap();
    assert!(!r.is_reinforcing());
    r.handle_response_on(1, 7.0, None).unwrap();
    assert_eq!(
        r.sink().0,
        [
            "<habituation@0",
            "R1/1@1",
            "R2/0@2",
            ">habituation:experimenter@5",
            "RUNNING@5",
            "R3/1@6",
            "R4/1@7",
            "S1/1@7",
            "REINFORCING@7"
        ]
    );
}

// Calls out of order.

#[test]
fn a_phase_must_end_before_the_next_or_the_session() {
    let mut r = runner(&fr(1), None);
    r.begin_phase("habituation", 0.0, &no_context()).unwrap();
    let open = "\"habituation\" is still open";
    assert!(state_error(r.start(5.0)).contains(open));
    assert!(state_error(r.start_as_phase("training", 5.0, &no_context())).contains(open));
    assert!(state_error(r.begin_phase("lever_exposure", 1.0, &no_context())).contains(open));
    assert_eq!(r.sink().0, ["<habituation@0"]);
    assert_eq!(r.phases().len(), 1);
}

#[test]
fn a_phase_without_a_schedule_cannot_begin_while_the_schedule_runs() {
    let mut r = runner(&fr(1), None);
    r.start(0.0).unwrap();
    assert!(state_error(r.begin_phase("habituation", 1.0, &no_context())).contains("RUNNING"));
    r.handle_response(2.0, None).unwrap();
    assert!(state_error(r.begin_phase("habituation", 3.0, &no_context())).contains("REINFORCING"));
    assert!(r.phases().is_empty());
}

#[test]
fn end_phase_needs_a_phase_begun_with_begin_phase() {
    let mut r = runner(&fr(1), None);
    assert!(state_error(r.end_phase(1.0, "time")).contains("no phase is open"));
    r.start_as_phase("training", 2.0, &no_context()).unwrap();
    assert!(state_error(r.end_phase(3.0, "time")).contains("\"training\" ends with the session"));
    assert_eq!(r.phases()[0].end_time, None);
}

#[test]
fn a_second_start_as_a_phase_is_an_error() {
    let mut r = runner(&fr(1), Some(ExitCondition::ReinforcementCount(1)));
    r.start_as_phase("training", 0.0, &no_context()).unwrap();
    r.handle_response(1.0, None).unwrap();
    r.end_reinforcement(2.0).unwrap();
    let again = r.start_as_phase("training", 3.0, &no_context());
    assert!(state_error(again).contains("FINISHED"));
    assert_eq!(r.phases().len(), 1);
}

// A sink that fails.

/// Fails once, at the record that `at` starts.
struct FailsOnce {
    trace: Trace,
    at: Option<&'static str>,
}

impl FailsOnce {
    fn runner(at: &'static str) -> SessionRunner<FailsOnce> {
        let sink = FailsOnce {
            trace: Trace::default(),
            at: Some(at),
        };
        SessionRunner::new(&fr(1), Some(ExitCondition::ReinforcementCount(1)), sink).unwrap()
    }

    fn check(&mut self) -> Result<(), OklError> {
        let last = self.trace.0.last().unwrap();
        if self.at.is_some_and(|at| last.starts_with(at)) {
            self.at = None;
            self.trace.0.pop();
            return Err(std::io::Error::other("disk full").into());
        }
        Ok(())
    }
}

impl EventSink for FailsOnce {
    fn emit(&mut self, event: &SessionEvent) -> Result<(), OklError> {
        self.trace.emit(event)?;
        self.check()
    }
}

impl PhaseSink for FailsOnce {
    fn write_phase_enter(
        &mut self,
        timestamp: f64,
        label: &str,
        context: &PhaseContext,
    ) -> Result<(), OklError> {
        self.trace.write_phase_enter(timestamp, label, context)?;
        self.check()
    }

    fn write_phase_exit(
        &mut self,
        timestamp: f64,
        label: &str,
        ended_by: &str,
    ) -> Result<(), OklError> {
        self.trace.write_phase_exit(timestamp, label, ended_by)?;
        self.check()
    }
}

#[test]
fn a_response_whose_write_failed_is_sent_before_the_phase_ends() {
    let mut r = FailsOnce::runner("R1");
    r.begin_phase("habituation", 0.0, &no_context()).unwrap();
    assert!(matches!(
        r.handle_response(1.0, None),
        Err(SessionError::Log(_))
    ));
    r.end_phase(5.0, "experimenter").unwrap();
    assert_eq!(
        r.sink().trace.0,
        ["<habituation@0", "R1@1", ">habituation:experimenter@5"]
    );
    assert_eq!(r.phases()[0].responses, 1);
}

#[test]
fn a_response_is_dropped_when_closing_the_phase_of_the_session_had_failed() {
    let mut r = FailsOnce::runner(">training");
    r.start_as_phase("training", 0.0, &no_context()).unwrap();
    r.handle_response(1.0, None).unwrap();
    assert!(r.end_reinforcement(2.0).is_err());
    r.handle_response(3.0, None).unwrap();
    assert_eq!(r.total_responses(), 1);
    let log = &r.sink().trace.0;
    assert_eq!(
        log[log.len() - 2..],
        ["FINISHED@2", ">training:reinforcers@2"]
    );
    assert_eq!(log.iter().filter(|e| e.starts_with("R1@")).count(), 1);
}
