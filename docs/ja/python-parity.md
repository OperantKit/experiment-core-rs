# Python のパッケージとの比較

:gb: [English](../en/python-parity.md)

## 同じ点

`tests/fixtures/okl` の記録が基準で、この crate が書く（`UPDATE_FIXTURES=1 cargo test --features dsl`）。
[operantkit-cli](https://github.com/OperantKit/operantkit-cli) の試験が、同じセッションを Python で走らせ、
ヘッダの `version.` の行を除いて記録を比べる:

- `operantkit run` の 10 のセッション（FR、seed つきの VI 2 つ、切り替え遅延つきの並立 VI VI と並立 VI FR、FT 2 つ、FI、
  seed つきの VR、EXT）。[`operantkit`](https://github.com/OperantKit/operantkit) にも同じ物がある。
- 複数のフェーズの 2 つ（VI のあと EXT 2 つ、並立のフェーズ 3 つ）と、前後にスケジュールの無いフェーズを置いた 1 つ。
- 強化子の提示中などに時間の刻みを入れて、手で進めた 5 つ。

試行のセッションは向きが逆になる。`tests/fixtures/okl/trials` の記録は operantkit-cli が書いた物で、この crate の
試験が自分の記録をそれと比べる:

- `operantkit run` の 10 のセッション（見本合わせ 7 つ、Go/NoGo 3 つ）。`operantkit` にも同じ物がある。
- DSL では書けない設定の見本合わせの 3 つ（見本の提示時間と保持間隔、保持間隔だけ、制限の無い選択）。

反応間時間の対数と potency の指数は実行環境の数学ライブラリを使うので、末尾の桁は CPU で変わりうる。
基準の記録は macOS の arm64 で書いた物で、そこでは Python も同じバイト列になる。ほかの環境では、数の末尾の桁の違いを認める。
x86_64 向けに build しても 31 の記録は全部一致するが、ほかのセッションでは、1 未満の potency の末尾の桁が違うことがある。
WebAssembly では、最も近い倍精度に丸める自前の対数を使う。試行の無い `operantkit run` の 10 の記録は全部一致する。
ランダムな 600 のセッションを macOS の `operantkit` と比べると、597 が一致し、3 は数の一部の末尾の桁だけが違った。
ランダムな 300 の試行のセッションでは、285 が一致し、15 は末尾の桁だけが違った。

## 違う点

| 場面 | Python | この crate |
|---|---|---|
| スケジュール | オブジェクト、`operantkit-py run` では DSL の文字列 | spec、`operantkit run` では DSL の文字列 |
| 被験体 | 複数のモデル | ポアソンの反応源と、試行の被験体 |
| 試行の誤りの後のタイムアウト（`incorrect=FT 5-s` など） | `operantkit-py run` は最初の誤りで失敗する | ITI の前にタイムアウトが入る |
| `observing_response` の `MatchingToSample` と仮想被験体 | セッションが終わらない | 誤りになる |
| 0 以下の反応率 | `VirtualSubject` は受け付ける | 誤りになる |
| seed | 任意の整数 | 符号なし 64 ビット |
| serial のバックエンド・`--decision` | `operantkit-py run` にある | 含まない |
| `let` | `operantkit-py run` では誤りになる | 受け付ける |
| contingency-dsl-rs が拒むプログラムの一部（`FRCO=0`、`count` の無い `Interpolate` など） | `operantkit-py run` は受け付ける | 誤りになる |
| contingency-dsl-py が拒むプログラムの一部（引用符の無い `@species(x)` など） | 誤りになる | 受け付ける |
| 2^53 を超える `@algorithm` の seed | 浮動小数に丸める | 符号つき 64 ビットまで正確 |
| 有限でない、または負だと意味を持たない引数の値（どちらもそのまま受け取る `--max-duration` を除く） | 受け付ける物と、セッションの途中で失敗する物がある | 誤りになる |
| 引数の省略形、同じ引数の繰り返し | 受け付ける | 誤りになる |
| フェーズを受け取れない sink での `begin_phase` | sink には出来事だけが届く | コンパイルできない |
| 反応の時点で失敗したセッション | その反応は記録に無い | その反応が最後の行になる |
| 強化率・行動モメンタム・観測の写し | `Session` にある | 含まない |

文脈の類似度・renewal の指標・装置との接続は含まない。`run_trials_on` に当たる物は Python に無い。基準の試行の記録の反応を
台本にし、反応のたびに止まる時計で走らせると、ヘッダより後の行は全部同じになる。1/1024 秒ごとに見るホストでは、
行は同じで、時刻の遅れはその間隔より短い。

## テスト

```bash
cargo test --features dsl
scripts/test_wasm.sh        # Node の npm パッケージ

# Chromium で見本のページを確かめる
scripts/build_npm.sh web && cd wasm && npm ci && npx playwright install chromium && npm run test:page
```
