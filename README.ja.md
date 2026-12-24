# experiment-core-rs

:gb: [English README](README.md)

**強化のセッションの、Python に依存しない実行系。**

スケジュールの判定、模擬の被験体、強化子の提示、記録を 1 つのセッションとして進める。同一の実装を、コマンド `operant-rs`・Rust のライブラリ・WebAssembly の npm パッケージとして提供する。

```bash
operant-rs run --schedule "FI 60-s" --output fi60.txt --exit-reinforcers 5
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
| **Python との同一性** | 記録は Python の `operant run` と同じ形式と数値を持つ。照合用のセッションとはバイト単位で一致する。環境が異なると、一部の数の末尾の桁が変わりうる。 |
| **馴化の分離** | セッションの前後の、スケジュールの無いフェーズの反応は、記録するが、スケジュールには渡さない。 |
| **提示中の隔離** | 強化子の提示中の反応は記録するが、スケジュールには渡さない。 |
| **始点からの独立** | スケジュールの判定は、時計がどの値で始まっても変わらない。 |
| **記録の保全** | 内容のあるファイルを上書きしない。引数かスケジュールが誤っていれば、何も書かない。 |
| **メモリ安全性** | この crate は `unsafe` を禁じている。 |

[Python との比較](docs/ja/python-parity.md) · [セッションの進み方](docs/ja/library.md#セッションの進み方)

## Python を入れずにセッションを走らせる

[最新の Release](https://github.com/OperantKit/experiment-core-rs/releases/latest) の実行ファイルは、Python も Rust も要しない。

| 環境 | ファイル |
|---|---|
| macOS (Apple silicon) | `operant-rs-aarch64-apple-darwin.tar.gz` |
| macOS (Intel) | `operant-rs-x86_64-apple-darwin.tar.gz` |
| Linux x86_64、glibc 2.35 以上 | `operant-rs-x86_64-unknown-linux-gnu.tar.gz` |
| Windows x86_64 | `operant-rs-x86_64-pc-windows-msvc.zip` |

macOS と Linux では、`NAME` を自分の環境のファイル名にする。

```bash
NAME=operant-rs-aarch64-apple-darwin
curl -LO https://github.com/OperantKit/experiment-core-rs/releases/latest/download/$NAME.tar.gz
tar xzf $NAME.tar.gz
cd $NAME
./operant-rs run --schedule "FI 60-s" --output fi60.txt --exit-reinforcers 5
```

Windows では PowerShell を用いる。

```powershell
curl.exe -LO https://github.com/OperantKit/experiment-core-rs/releases/latest/download/operant-rs-x86_64-pc-windows-msvc.zip
tar -xf operant-rs-x86_64-pc-windows-msvc.zip
cd operant-rs-x86_64-pc-windows-msvc
.\operant-rs.exe run --schedule "FI 60-s" --output fi60.txt --exit-reinforcers 5
```

実行ファイルに署名はない。ブラウザで取得したファイルは、macOS と Windows が止めることがある。

[すべてのオプションと、VI の値の固定](docs/ja/command.md)

## 組み込み

| 対象 | 経路 |
|---|---|
| Rust | `run_session` は 1 つのセッションを、`run_phases` は刺激を伴う複数のフェーズを走らせる。`SessionRunner` は外から反応を受け取る。[ライブラリ](docs/ja/library.md) |
| Node.js、ブラウザ | npm パッケージが同じセッションを走らせる。人の反応も入力にできる。[JavaScript](docs/ja/javascript.md) |

## 境界

- 装置を扱わない。実機のセッションは [operantkit-cli](https://github.com/OperantKit/operantkit-cli) が担う。
- 模擬の被験体は、平均して一定の率で反応し、学習しない。記録が示すのはスケジュールの働きであり、動物の行動の予測ではない。
- `--seed` は被験体の種である。VI・VR・VT の値は、式の `@algorithm` で種を定めない限り、実行のたびに変わる。

## 位置

| 層 | パッケージ |
|---|---|
| 式の解析 | [contingency-dsl-rs](https://github.com/OperantKit/contingency-dsl-rs) |
| 強化の判定 | [contingency-rs](https://github.com/OperantKit/contingency-rs) |
| **セッションの進行** | **experiment-core-rs** |
| 記録 | [session-recorder-rs](https://github.com/OperantKit/session-recorder-rs) |
| 分析 | [session-analyzer](https://github.com/OperantKit/session-analyzer) |

## 検証

```bash
cargo test --features cli
```

[npm パッケージとブラウザのテスト](docs/ja/python-parity.md#テスト)

MIT ライセンス。[LICENSE](LICENSE)
