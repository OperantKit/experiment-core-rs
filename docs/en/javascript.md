# In JavaScript

:jp: [日本語版](../ja/javascript.md)

## Run a session

In Node.js:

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

`node fi30.mjs` writes the same log. In a browser, unpack
`operantkit-experiment-web.tgz` (`tar xzf` makes the directory `package`), put
this page next to it and open it over HTTP, since browsers load no modules from
`file:` pages:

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

## Options and building it yourself

The npm package `operantkit-experiment` is this crate as WebAssembly. It is in the
releases, not on npm. To build it, use
[wasm-pack](https://drager.github.io/wasm-pack/) and Node:

```bash
scripts/build_npm.sh web        # or bundler, nodejs; into pkg/
```

`runVirtual` runs a session on the virtual subject and returns the log that
`operantkit run` writes, without the version of that command. When the schedule
gives no seed for its values, the log keeps the one that was drawn, as `schedule_seed`:

```js
import init, { runVirtual, Session } from "./pkg/operantkit_experiment.js";
await init(); // only for the target web

const log = runVirtual("FR 3", { exitReinforcers: 5, rateHz: 5, seed: 1 });
```

Its other options are `exitTime`, `name`, `reinforcerDuration`, `maxSteps` and
`maxDuration`. `MTS` and `GoNoGo` run with a subject that is correct on every trial; the
accuracy and a number of trials are options of the Rust library and of `operantkit run` only.

A `Session` is driven by your own responses and clock (seconds). It has no comparisons to
choose from, so it is not for `MTS`:

```js
const session = new Session("FR 2", { exitReinforcers: 10, clock: "performance.now" });
session.start(0);
session.respond(0.8);            // on a concurrent schedule: respond(time, operandum)
session.respond(1.4);
session.state;                   // "REINFORCING"
session.endReinforcement(2.4);
session.tick(3);                 // for what is due by time alone, and for exitTime
session.log;                     // the OKL v1 log so far
```

`start` lets the schedule see the start as a tick, so its intervals count from
there; `runVirtual` sends no ticks. Wrong schedules, options and times are
errors, and so is a response when the session is not running. The options are
checked by name. The engine's own classes (`Schedule`, `ResponseEvent`,
`Outcome`, `Reinforcer`) are exported along with the two above.

[`wasm/examples/index.html`](../../wasm/examples/index.html) is a page that runs a
schedule and has a button for each operandum. After `scripts/build_npm.sh web`,
serve this directory over HTTP and open it.
