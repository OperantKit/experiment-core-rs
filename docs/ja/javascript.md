# JavaScript から使う

:gb: [English](../en/javascript.md)

## セッションを走らせる

Node.js では:

```bash
npm init -y
npm install https://github.com/OperantKit/experiment-core-rs/releases/latest/download/operantkit-experiment-nodejs.tgz
```

```js
// fi30.mjs
import { writeFileSync } from "node:fs";
import { runVirtual } from "operantkit-experiment";

writeFileSync("fi30.txt", runVirtual("FI 30-s", { exitReinforcers: 5 }));
```

`node fi30.mjs` が同じ記録を書く。ブラウザでは、`operantkit-experiment-web.tgz` を解凍し
 (`tar xzf` で `package` というディレクトリができる)、次のページを並べて置き、HTTP で開く。
ブラウザは `file:` のページからモジュールを読まない:

```html
<!doctype html>
<meta charset="utf-8">
<pre></pre>
<script type="module">
  import init, { runVirtual } from "./package/operantkit_experiment.js";
  await init();
  document.querySelector("pre").textContent = runVirtual("FI 30-s", { exitReinforcers: 5 });
</script>
```

## 指定と、自分で build する方法

npm パッケージ `operantkit-experiment` は、この crate を WebAssembly にした物。Release にあり、npm には置いていない。
自分で build するときは [wasm-pack](https://drager.github.io/wasm-pack/) と Node を使う:

```bash
scripts/build_npm.sh web        # bundler・nodejs も可。pkg/ に書く
```

`runVirtual` は仮想被験体でセッションを走らせ、`operantkit run` が書く記録を返す（コマンドの版の行は入らない）。
スケジュールの値に seed が無いときは、引いた seed が `schedule_seed` として記録に残る:

```js
import init, { runVirtual, Session } from "./pkg/operantkit_experiment.js";
await init(); // target が web のときだけ

const log = runVirtual("FR 3", { exitReinforcers: 5, rateHz: 5, seed: 1 });
```

ほかの指定は `exitTime`・`name`・`reinforcerDuration`・`maxSteps`・`maxDuration`。
`MTS` と `GoNoGo` は、どの試行でも正答する被験体で走る。正答率と試行数の指定は、Rust のライブラリと
`operantkit run` だけにある。

`Session` は、自分の反応と時計（秒）で進める。比較刺激を選ぶ口は無いので、`MTS` には使わない:

```js
const session = new Session("FR 2", { exitReinforcers: 10, clock: "performance.now" });
session.start(0);
session.respond(0.8);            // 並立スケジュールでは respond(時刻, オペランダムの番号)
session.respond(1.4);
session.state;                   // "REINFORCING"
session.endReinforcement(2.4);
session.tick(3);                 // 時間だけで決まる強化子と exitTime のため
session.log;                     // ここまでの OKL v1 の記録
```

`start` は開始をスケジュールに時間の刻みとして渡すので、間隔はそこから数える。`runVirtual` は
時間の刻みを送らない。誤ったスケジュール・指定・時刻は誤りになり、セッションが動いていないときの反応も
誤りになる。指定は名前まで検査する。エンジンのクラス（`Schedule`・`ResponseEvent`・`Outcome`・`Reinforcer`）も、
上の 2 つと一緒に export される。

[`wasm/examples/index.html`](../../wasm/examples/index.html) は、スケジュールを走らせ、オペランダムごとにボタンを
出すページ。`scripts/build_npm.sh web` のあと、このディレクトリを HTTP で配って開く。
