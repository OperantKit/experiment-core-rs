# Rust のライブラリとして使う

:gb: [English](../en/library.md)

crate の名前は `experiment-core`:

```toml
[dependencies]
experiment-core = { git = "https://github.com/OperantKit/experiment-core-rs" }
serde_json = { version = "1", features = ["preserve_order"] }
```

平均で毎秒 5 回反応する被験体で、FR 3 を 5 強化まで進める:

```rust,no_run
use experiment_core::{run_session, ExitCondition, RunOptions, SubjectConfig};
use serde_json::json;
use std::{fs::File, io::BufWriter};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run_session(
        &json!({"type": "FR", "params": {"n": 3}}),
        ExitCondition::ReinforcementCount(5),
        &SubjectConfig { rate_hz: 5.0, seed: 1 },
        &RunOptions::default(),
        BufWriter::new(File::create("fr3.txt")?),
    )?;
    Ok(())
}
```

複数のフェーズを 1 つの記録に書く。フェーズの間ついている刺激も渡す:

```rust,no_run
use experiment_core::{run_phases, ExitCondition, Phase, RunOptions, SubjectConfig};
use serde_json::json;
use std::{fs::File, io::BufWriter};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let phases = [
        Phase {
            label: "acquisition".into(),
            context: Some("A".into()),
            stimuli: vec!["houselight".into()],
            spec: json!({"type": "VI", "params": {"mean_interval": 10.0, "seed": 7}}),
            exit: ExitCondition::ReinforcementCount(5),
        },
        Phase {
            label: "extinction".into(),
            context: Some("B".into()),
            stimuli: vec![],
            spec: json!({"type": "EXT", "params": {}}),
            exit: ExitCondition::TimeLimit(60.0),
        },
    ];
    run_phases(
        &phases,
        &SubjectConfig { rate_hz: 1.0, seed: 2 },
        &RunOptions::default(),
        BufWriter::new(File::create("phases.txt")?),
    )?;
    Ok(())
}
```

80 % の試行で正答する被験体で、見本合わせを 10 試行走らせる:

```rust,no_run
use experiment_core::{run_trials, ExitCondition, RunOptions, TrialSubjectConfig};
use serde_json::json;
use std::{fs::File, io::BufWriter};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run_trials(
        &json!({"type": "MatchingToSample", "params": {
            "n_comparisons": 3, "sample_duration": 2.0, "retention_interval": 1.0,
            "choice_timeout": 5.0, "iti": 5.0, "seed": 1,
        }}),
        ExitCondition::TrialCount(10),
        &TrialSubjectConfig { accuracy: 0.8, rate_hz: 1.0, seed: 1 },
        &RunOptions::default(),
        BufWriter::new(File::create("matching.txt")?),
    )?;
    Ok(())
}
```

仮想被験体以外から反応を入れるときは、`SessionRunner` を自分で進める。`start` のあと、
`handle_response`（または `handle_response_on`）・`handle_tick`・`end_reinforcement` を呼ぶ。
出来事は全部、任意の `session_recorder::EventSink` に渡される。

`SessionRunner` は、馴化の時間などの、スケジュールの無い反応も、セッションの前か後に記録できる。
そのフェーズは、セッションを走らせる人か、自分のコードが終える:

```rust
use experiment_core::{ExitCondition, SessionError, SessionRunner};
use serde_json::json;
use session_recorder::{MemorySink, PhaseContext, SessionMeta};

fn main() -> Result<(), SessionError> {
    let mut log = MemorySink::new(Vec::new());
    log.write_header(&SessionMeta::new("day 1", "ManualClock", 0.0))?;
    let fr2 = json!({"type": "FR", "params": {"n": 2}});
    let exit = Some(ExitCondition::ReinforcementCount(1));
    let mut runner = SessionRunner::new(&fr2, exit, log)?;

    runner.begin_phase("habituation", 0.0, &PhaseContext::default())?;
    runner.handle_response(12.5, None)?; // 記録するが、FR 2 の数には入らない
    runner.end_phase(60.0, "experimenter")?;

    runner.start_as_phase("training", 60.0, &PhaseContext::default())?;
    runner.handle_response(61.0, None)?;
    runner.handle_response(62.0, None)?;
    runner.end_reinforcement(65.0)?;

    let habituation = &runner.phases()[0];
    assert_eq!((habituation.responses, runner.total_responses()), (1, 2));
    let log = runner.into_sink().into_string();
    assert!(log.contains("60.0\tphase_exit\thabituation\texperimenter\n"));
    assert!(log.ends_with("65.0\tphase_exit\ttraining\treinforcers\n"));
    Ok(())
}
```

`session-recorder` は [session-recorder-rs](https://github.com/OperantKit/session-recorder-rs) で、
この crate の `Cargo.toml` が指す commit を使う。自作の sink は、`PhaseSink` を実装すればフェーズも受け取る。

## セッションの進み方

- セッションは、時計がどの値のときに始めてもよい。記録には渡した時刻がそのまま残り、スケジュールには
  `start` からの秒数を渡す。FI・VI・RI の最初の間隔は、セッション（フェーズ）の始めから数える。
- 終了条件は、スケジュールを進める前に見る。
- 時間の上限があるとき、上限以降の反応は記録せず、その時刻でセッションを終える。
  提示中の強化子は途中で切らない。
- 強化子の提示中の反応は記録するが、スケジュールには渡さない。
- 強化子の提示が終わると、その時刻で終了条件とスケジュールを評価する。そこで次の強化子が
  始まることがある。
- `SessionRunner` では、`start` の前の反応と時間の刻みは誤りになり、2 回目の `start` も誤りになる。
  セッションが終わった後の反応は、記録も計数もしない。スケジュールの無いフェーズの中は別。
- `Concurrent` の spec は成分ごとにオペランダムを 1 つ持ち、成分を書いた順に 0 から番号を付ける。
  ほかの spec のオペランダムは 1 つ。
- `Concurrent` の強化子は、それを生んだ成分のオペランダムで記録する。別のオペランダムへの反応の後や、
  反応がまだ無いうちに、時間が成分を満たすことがある。

仮想被験体は強化子の提示中に反応せず、`run_virtual` は時間の刻みを送らない。そのため、時間だけで
決まる強化子（FT・VT）は、次の反応の時点か、前の強化子の提示が終わる時点で始まる。
`operantkit-py run` の仮想被験体の動きと同じ。

## 試行のセッション

`run_trials` は `MatchingToSample` か `GoNoGo` の spec を受け取る。`run_program` は、DSL の `MTS` と `GoNoGo` を
同じように走らせる。

- 記録には `trial_start`（試行の番号と、何が正答か。`choice_1` などの比較刺激、`go`、`nogo`）と、`trial_end`
  （正答したか、結果の名前、選んだ比較刺激）が入る。この 2 つの種類はヘッダで宣言する。比較刺激への反応の
  オペランダムは、比較刺激の位置の番号になる。
- `stimulus_on`・`stimulus_off` の刺激の名前は `sample`・`comparisons`・`go`・`nogo`。見本だけを出す時間が無ければ、
  見本は比較刺激と同時に出る。
- 仮想被験体は、ほかの試行とは独立に、確率 `accuracy` で正答する。見本合わせで誤るときは、残りの比較刺激から
  等しい確率で選ぶ。反応潜時は指数分布で、選択の終わりまでに収まるように切ってある。選択の時間切れで
  試行が失われることはない。
- `ExitCondition::TrialCount` は、その数の試行と、最後の試行の強化子が終わったところでセッションを終える。
  ほかの 2 つの条件は、ほかのセッションと同じ。
- 試行間間隔（ITI）は、試行の終わりか、誤りの後のタイムアウトの終わりから数え、強化子の提示を含む。ITI より
  長い強化子は断る。
- `run_program` は、別のスケジュールに入れた見本合わせを断る。選択が比較刺激に届かないため。`delay` つきの `MTS` も
  断る。見本がいつ消えるかが式に無いため。

### 装置で走らせる

`run_trials_on` は、同じセッションを、装置の反応と時計で進める。どちらも
[experiment-io](https://github.com/OperantKit/experiment-io) の口（`&mut dyn Apparatus`・`&mut dyn Clock`）を通す。
次の例の装置は台本:

```rust
use experiment_core::{run_trials_on, ExitCondition, RunOptions, StimulusOutput, TrialSetup};
use experiment_io::{ApparatusEvent, ApparatusInfo, ManualClock, ResponseSample, ScriptedApparatus};
use serde_json::json;

fn main() -> Result<(), experiment_core::SessionError> {
    let info = ApparatusInfo {
        inputs: vec!["lever".into()],
        outputs: vec!["tone".into(), "noise".into(), "feeder".into()],
    };
    let press = ResponseSample { input: 0, device_time: None, seq: None };
    let mut apparatus = ScriptedApparatus::new(info, vec![(1.5, ApparatusEvent::Response(press))]);

    let shows = |place: &str, output: &str| StimulusOutput {
        place: place.into(),
        stimulus: None,
        output: output.into(),
    };
    let setup = TrialSetup {
        inputs: None, // 1 つしかない入力がオペランダムになる
        stimuli: vec![shows("go", "tone"), shows("nogo", "noise")],
        reinforcer: "feeder".into(),
        clock_type: "ManualClock".into(),
        poll_interval: 0.001,
    };
    let mut log = Vec::new();
    run_trials_on(
        &json!({"type": "GoNoGo", "params": {"response_window": 5.0, "iti": 10.0, "seed": 3}}),
        ExitCondition::TrialCount(1),
        &mut apparatus,
        &mut ManualClock(0.0),
        &setup,
        &RunOptions::default(),
        &mut log,
    )?;
    let log = String::from_utf8(log).unwrap();
    assert!(log.contains("#   output.tone = \"go\"\n"));
    assert!(log.contains("\ttrial_end\t1\ttrue\tcorrect\t-\n"));
    Ok(())
}
```

- `inputs` は、どの入力がどのオペランダムか（`choice_0`・`choice_1`…・`sample`、Go/NoGo では `main`）を決める。無ければ並んだ順に
  当てる。見本への反応で比較刺激を出すスケジュール（`observing_response`）では、この表が要る。
- `stimuli` は、場所と刺激の組ごとに出力を 1 つ決める（`left_red` など）。試行の種類があれば刺激の名前はその中の名前で、
  無ければ場所だけで決まる。記録の `sample`・`comparisons` は、これらの場所の出力をまとめた物になる。スケジュールが
  出しうる刺激に出力が無ければ、始める前に誤りになる。
- 2 つの表はヘッダに残る（`input.left = "choice_0"`、`output.left_red = "choice_0 red"`）。そのため、入出力の名前に
  使えるのは文字・数字・`_`・`.`・`-` だけである。表は、走らせる前に確かめること。
  2 つの入力を取り違えてもセッションは走り、逆の側を正答として採点する。
- 時刻は、反応を読んだ時と刺激を命令した時の時計の値で、灯が実際についた時ではない。反応は、最大で `poll_interval` だけ
  遅れて読まれる。相が終わる時に読んだ反応は、終わりより前に起きた物なので、その相の反応とし、その相の最後の時刻を付ける。
- 見本への反応は、記録ではオペランダムの番号を持たない。強化子の提示中、保持間隔、ITI の反応は、記録するが効果は無い。
- 線が切れたとき、装置が反応以外のことを知らせたとき、命令が実行されなかったとき、ホストが 1 試行まるごと
  止まっていたときは、誤りで止まる。記録には、そこまでの出来事が残る。終わるときは、誤りの後でも、刺激を消す。
  線が戻った後の続行、同期パルス、装置側の判定は含まない。

## フェーズの進み方

`run_phases` のとき:

- フェーズごとに新しいセッションになる。スケジュールは最初から始まり、反応と強化の番号は 1 から、
  時間の上限はフェーズの始めから数える。
- 仮想被験体と時計は次のフェーズに続く。そのため、オペランダムは全部のフェーズで同じにする。
  `Concurrent` をどのフェーズにも使わないか、全部のフェーズに同じ成分の数で使う。
- 1 フェーズの記録は、文脈の名前つきの `phase_enter`、刺激ごとの `stimulus_on`、セッション、
  同じ順の刺激ごとの `stimulus_off`、何で終わったか（`reinforcers` か `time`）を書いた `phase_exit`。
- 刺激はフェーズの間ずっとついている。反応や強化に連動する刺激と `component_change` の記録は
  含まない。

`SessionRunner` のとき:

- `begin_phase` で始めたフェーズにはスケジュールが無い。その反応は記録し、`phases()` で数える。
  反応の要求数には入らず、その時間も間隔や時間の上限に入らない。置けるのは開始の前か、セッションが
  終わった後で、`end_phase` で終える。`end_phase` には何で終わったか（`experimenter`・`time`・
  `responses`、またはほかの語）を渡す。
- `start_as_phase` は、セッション自体をフェーズとして記録する。フェーズはセッションと一緒に終わる。
- 1 つの runner が走らせるセッションは 1 つ。反応の番号は、フェーズとセッションを通して続ける。
