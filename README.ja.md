# experiment-core-rs

:gb: [English README](README.md)

**強化のセッションの、Python に依存しない実行系。**

スケジュールの判定、模擬の被験体、強化子の提示、記録を 1 つのセッションとして進める。同一の実装を、Rust のライブラリと WebAssembly の npm パッケージとして提供する。コマンド [`operantkit`](https://github.com/OperantKit/operantkit) は、この上に立つ。

```bash
operantkit run --schedule "FI 60-s" --output fi60.txt --exit-reinforcers 5
tail -n 5 fi60.txt
# 303.2835146090036	reinforcer_start	5	1.0	-
# 303.2835146090036	state_change	RUNNING	REINFORCING
# 303.7835146090036	reinforcer_end	5	-
# 303.7835146090036	state_change	REINFORCING	RUNNING
# 303.7835146090036	state_change	RUNNING	FINISHED
```

各行は 1 つの出来事を、時刻 (秒)・種類・詳細の順に記す。

## 保証

| 性質 | 内容 |
|---|---|
| **再現性** | 引数と乱数の種を定めたセッションは、同じ環境で、同一のバイト列の記録を与える。 |
| **基準の記録** | `tests/fixtures/okl` のセッションは、ほかの実装の基準である。Python のコマンド `operantkit-py` は、これと比べて試験される。試行の記録 (`trials/`) は `operantkit-py` が書いた物で、この crate の方がそれと比べて試験される。 |
| **馴化の分離** | セッションの前後の、スケジュールの無いフェーズの反応は、記録するが、スケジュールには渡さない。 |
| **提示中の隔離** | 強化子の提示中の反応は記録するが、スケジュールには渡さない。 |
| **始点からの独立** | スケジュールの判定は、時計がどの値で始まっても変わらない。 |
| **記録の保全** | 内容のあるファイルを上書きしない。引数かスケジュールが誤っていれば、何も書かない。 |
| **メモリ安全性** | この crate は `unsafe` を禁じている。 |

[Python との比較](docs/ja/python-parity.md) · [セッションの進み方](docs/ja/library.md#セッションの進み方)

## 組み込み

| 対象 | 経路 |
|---|---|
| Rust | `run_session` は 1 つのセッションを、`run_phases` は刺激を伴う複数のフェーズを、`run_trials` は見本合わせと Go/NoGo を走らせる。`SessionRunner` と `run_trials_on` は外から反応を受け取る。[ライブラリ](docs/ja/library.md) |
| Node.js、ブラウザ | npm パッケージが同じセッションを走らせる。人の反応も入力にできる。[JavaScript](docs/ja/javascript.md) |

## 境界

- 装置につなぐ機能は無い。`run_trials_on` は、[experiment-io](https://github.com/OperantKit/experiment-io) の口の向こうにある装置で試行を走らせる。実機のセッションは [operantkit-cli](https://github.com/OperantKit/operantkit-cli) のコマンド `operantkit-py` が担う。
- 模擬の被験体は、平均して一定の率で反応するか、決めた割合の試行で正答し、学習しない。記録が示すのはスケジュールの働きであり、動物の行動の予測ではない。
- コマンドの `--seed` は被験体の種である。VI・VR・VT の値と試行の順は、式の `@algorithm` で種を定めない限り、実行のたびに変わる。使った種は記録に残る。

## 位置

| 層 | パッケージ |
|---|---|
| 式の解析 | [contingency-dsl-rs](https://github.com/OperantKit/contingency-dsl-rs) |
| 強化の判定 | [contingency-rs](https://github.com/OperantKit/contingency-rs) |
| コマンド | [operantkit](https://github.com/OperantKit/operantkit) |
| **セッションの進行** | **experiment-core-rs** |
| 装置の口 | [experiment-io](https://github.com/OperantKit/experiment-io) |
| 記録 | [session-recorder-rs](https://github.com/OperantKit/session-recorder-rs) |
| 分析 | [session-analyzer](https://github.com/OperantKit/session-analyzer) |

## 検証

```bash
cargo test --features dsl
```

[npm パッケージとブラウザのテスト](docs/ja/python-parity.md#テスト)

MIT ライセンス。[LICENSE](LICENSE)
