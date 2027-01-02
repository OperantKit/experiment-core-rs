# Python のパッケージとの比較

:gb: [English](../en/python-parity.md)

## 同じ点

テストで確かめていること: 10 のセッション（FR、seed つきの VI 2 つ、切り替え遅延つきの並立 VI VI と並立 VI FR、
FT 2 つ、FI、seed つきの VR、EXT）で、ヘッダの `version.` の行を除いた記録が、`operantkit-py run` の書いた物とバイト単位で一致する。
コマンド [`operantkit`](https://github.com/OperantKit/operantkit) は 10 個全部、ライブラリは 8 個を書く。
`scripts/regen_okl_fixtures.sh` は、インストール済みの Python のコマンドでそのファイルを書き直し、
変わったら失敗する。

フェーズを進める Python のコマンドは無いので、`scripts/phases_reference.py` が Python のパッケージの
公開の部品を並べる。その 2 つの記録（VI のあと EXT 2 つ、並立のフェーズ 3 つ）も同じように比べている。
セッションの前後にスケジュールの無いフェーズを置いた、Python の `SessionRunner` の記録も比べている。

仮想被験体は時間の刻みを送らないので、`scripts/ticks_reference.py` が 3 つのセッション（FR、FT、並立 FR FR）を
手で進め、強化子の提示中に刻みを入れる。Python でもこの crate でも、開始の出来事の時刻と potency は、
記録でもメモリにある出来事でも変わらない。

反応間時間の対数と potency の指数は実行環境の数学ライブラリを使うので、末尾の桁は CPU で変わりうる。
Python の記録は macOS の arm64 で書いた物。x86_64 向けに build しても 18 の記録は全部一致するが、
ほかのセッションでは、1 未満の potency の末尾の桁が違うことがある。
WebAssembly では、最も近い倍精度に丸める自前の対数を使う。`operantkit-py run` の 10 の記録は全部一致する。
ランダムな 600 のセッションを macOS の `operantkit` と比べると、597 が一致し、3 は数の一部の末尾の桁だけが違った。

## 違う点

| 場面 | Python | この crate |
|---|---|---|
| スケジュール | オブジェクト、`operantkit-py run` では DSL の文字列 | spec、`operantkit run` では DSL の文字列 |
| 被験体 | 複数のモデル | ポアソンの反応源だけ |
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

文脈の類似度・renewal の指標・実際の装置は含まない。

## テスト

```bash
cargo test --features dsl
scripts/test_wasm.sh        # Node の npm パッケージ

# Chromium で見本のページを確かめる
scripts/build_npm.sh web && cd wasm && npm ci && npx playwright install chromium && npm run test:page
```
