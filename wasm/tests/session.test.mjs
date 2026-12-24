// The Session class and the errors of the npm package. `scripts/test_wasm.sh`
// builds it and sets PKG.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { test } from "node:test";

const { Session, runVirtual } = createRequire(import.meta.url)(process.env.PKG);

const events = (log) =>
  log
    .split("\n")
    .filter((line) => line !== "" && !line.startsWith("#"))
    .map((line) => line.split("\t"));

test("a response that meets the schedule starts a reinforcer", () => {
  const s = new Session("FR 2", { exitReinforcers: 2 });
  assert.equal(s.state, "IDLE");
  s.start(0);
  assert.equal(s.state, "RUNNING");
  s.respond(1);
  assert.equal(s.state, "RUNNING");
  s.respond(2.5);
  assert.equal(s.state, "REINFORCING");
  assert.equal(s.reinforcementCount, 1);
  s.endReinforcement(3);
  s.respond(4);
  s.respond(5);
  s.endReinforcement(5.5);
  assert.equal(s.state, "FINISHED");
  assert.deepEqual(events(s.log), [
    ["0.0", "state_change", "IDLE", "RUNNING"],
    ["1.0", "response", "1", "-", "-"],
    ["2.5", "response", "2", "-", "-"],
    ["2.5", "reinforcer_start", "1", "1.0", "-"],
    ["2.5", "state_change", "RUNNING", "REINFORCING"],
    ["3.0", "reinforcer_end", "1", "-"],
    ["3.0", "state_change", "REINFORCING", "RUNNING"],
    ["4.0", "response", "3", "-", "-"],
    ["5.0", "response", "4", "-", "-"],
    ["5.0", "reinforcer_start", "2", "1.0", "-"],
    ["5.0", "state_change", "RUNNING", "REINFORCING"],
    ["5.5", "reinforcer_end", "2", "-"],
    ["5.5", "state_change", "REINFORCING", "RUNNING"],
    ["5.5", "state_change", "RUNNING", "FINISHED"],
  ]);
});

test("the header names the schedule, the session and the clock", () => {
  const s = new Session("FR 1", { name: "demo", clock: "performance.now" });
  assert.equal(s.log, "");
  s.start(100);
  const header = s.log.split("\n");
  assert.ok(header.includes("# session_start = 100.0"));
  assert.equal(header[0], "# OKL v1");
  assert.ok(header.includes('# session_name = "demo"'));
  assert.ok(header.includes('# clock_type = "performance.now"'));
  assert.ok(header.includes('#   dsl = "FR 1"'));
});

test("a tick delivers what is due by time alone", () => {
  const s = new Session("FT 5-s");
  s.start(0);
  s.tick(4.9);
  assert.equal(s.state, "RUNNING");
  s.tick(5);
  assert.equal(s.state, "REINFORCING");
});

test("an interval is timed from the start, whatever the clock reads", () => {
  const s = new Session("FI 10-s");
  s.start(100);
  s.respond(109.5);
  assert.equal(s.state, "RUNNING");
  s.respond(110);
  assert.equal(s.state, "REINFORCING");
});

test("a time limit ends the session at a tick", () => {
  const s = new Session("EXT", { exitTime: 10 });
  s.start(0);
  s.tick(9.99);
  assert.equal(s.state, "RUNNING");
  s.tick(10);
  assert.equal(s.state, "FINISHED");
});

test("concurrent operanda are numbered", () => {
  const s = new Session("Conc(FR 1, EXT, COD=0-s)");
  assert.equal(s.operandumCount, 2);
  s.start(0);
  s.respond(1, 1);
  assert.equal(s.state, "RUNNING");
  s.respond(2, 0);
  assert.equal(s.state, "REINFORCING");
  assert.deepEqual(events(s.log)[1], ["1.0", "response", "1", "1", "-"]);
  assert.throws(() => s.respond(3, 2), /operandum 2 is not/);
  assert.throws(() => s.respond(3), /operandum/);
});

test("a single schedule takes no operandum but 0", () => {
  const s = new Session("FR 1");
  assert.equal(s.operandumCount, 1);
  s.start(0);
  assert.throws(() => s.respond(1, 1), /operandum/);
  s.respond(1, 0);
  assert.equal(s.state, "REINFORCING");
  assert.throws(() => new Session("FR 1").respond(1), /not running/);
});

test("times must be numbers that do not go back", () => {
  const s = new Session("FR 1");
  for (const t of [NaN, Infinity, -Infinity]) assert.throws(() => s.start(t), /time/);
  s.start(5);
  assert.throws(() => s.start(6), /started/);
  assert.throws(() => s.respond(4), /before/);
  assert.throws(() => s.tick(NaN), /time/);
  s.respond(5);
  assert.throws(() => s.respond(undefined), /time/);
  assert.equal(s.state, "REINFORCING");
});

test("a rejected response leaves the clock and the log alone", () => {
  const s = new Session("Conc(FR 1, EXT, COD=0-s)");
  s.start(0);
  const log = s.log;
  assert.throws(() => s.respond(100, 7), /operandum 7/);
  assert.throws(() => s.respond(100), /operandum/);
  assert.equal(s.log, log);
  s.respond(3, 0);
  assert.equal(s.state, "REINFORCING");
});

test("an operandum must be a whole number", () => {
  const wrong = [NaN, 0.9, 1.5, Infinity, 2 ** 32, -1, -(2 ** 32), "foo", "0", true, [], {}];
  for (const schedule of ["Conc(FR 1, EXT, COD=0-s)", "FR 1"]) {
    const s = new Session(schedule);
    s.start(0);
    for (const n of wrong) assert.throws(() => s.respond(1, n), /operandum/, String(n));
    assert.equal(s.state, "RUNNING");
    assert.equal(events(s.log).length, 1);
  }
});

test("a time must be a number", () => {
  const wrong = [null, "", "5", [], true, new Date(5), {}, undefined];
  for (const t of wrong) assert.throws(() => new Session("FR 1").start(t), /time/);
  const s = new Session("FR 1");
  s.start(-1);
  for (const t of wrong) {
    assert.throws(() => s.respond(t), /time/);
    assert.throws(() => s.tick(t), /time/);
  }
});

test("options must be a plain object of numbers and strings", () => {
  for (const options of [[2], new Map([["exitReinforcers", 1]]), () => 1, Symbol("x"), 5, "x"]) {
    assert.throws(() => new Session("FR 1", options), /options/, String(options));
  }
  for (const options of [{ exitReinforcers: () => 1 }, { exitReinforcers: "1" }, { exitReinforcers: null }, { exitTime: 5n }]) {
    assert.throws(() => new Session("FR 1", options), /options/);
  }
  assert.equal(new Session("FR 1", { exitTime: undefined }).state, "IDLE");
});

test("the schedule must be a string", () => {
  for (const schedule of [5, null, undefined, {}]) {
    assert.throws(() => new Session(schedule), /schedule must be a string/);
    assert.throws(() => runVirtual(schedule, { exitReinforcers: 1 }), /schedule must be a string/);
  }
});

test("nothing is recorded outside a running session", () => {
  const s = new Session("FR 1", { exitReinforcers: 1 });
  assert.throws(() => s.respond(0), /not running/);
  assert.throws(() => s.tick(0), /not running/);
  s.start(0);
  assert.throws(() => s.endReinforcement(1), /no reinforcer/);
  s.respond(1);
  s.endReinforcement(2);
  assert.equal(s.state, "FINISHED");
  const log = s.log;
  assert.throws(() => s.respond(3), /not running/);
  assert.equal(s.log, log);
});

test("responses during a reinforcer are recorded but do not count", () => {
  const s = new Session("FR 1");
  s.start(0);
  s.respond(1);
  s.respond(1.2);
  s.endReinforcement(1.5);
  assert.equal(s.state, "RUNNING");
  assert.equal(events(s.log).filter((e) => e[1] === "response").length, 2);
});

test("wrong schedules and options are errors", () => {
  const ok = { exitReinforcers: 1 };
  const cases = [
    ["FR(", ok, /./],
    ["", ok, /./],
    ["FR0", ok, /./],
    ["LH = 2-s", ok, /no schedule/],
    ["VI 10-s @algoritm(seed=3)", ok, /unknown annotation '@algoritm'/],
    ["FR1", {}, /exitReinforcers.*exitTime/],
    ["FR1", { exitReinforcers: 1, exitTime: 1 }, /exitReinforcers.*exitTime/],
    ["FR1", { exitReinforcers: 0 }, /exitReinforcers/],
    ["FR1", { exitTime: NaN }, /options/],
    ["FR1", { exitTime: 0 }, /exitTime/],
    ["FR1", { ...ok, rateHz: 0 }, /rate/],
    ["FR1", { ...ok, rateHz: NaN }, /options/],
    ["FR1", { ...ok, reinforcerDuration: -1 }, /duration/],
    ["FR1", { ...ok, seed: -1 }, /options/],
    ["FR1", { ...ok, seed: 1.5 }, /options/],
    ["FR1", { ...ok, seed: 2 ** 53 }, /options/],
    ["FR1", { ...ok, maxDuration: NaN }, /options/],
    ["FR1", { ...ok, rateHertz: 2 }, /unknown field `rateHertz`/],
    ["EXT", { exitReinforcers: 1, maxSteps: 5 }, /did not finish within 5 steps/],
  ];
  for (const [schedule, options, message] of cases) {
    assert.throws(() => runVirtual(schedule, options), (e) => {
      assert.ok(e instanceof Error && message.test(e.message), `${schedule} ${JSON.stringify(options)}: ${e}`);
      return true;
    });
  }
  assert.throws(() => runVirtual("FR1"), /exitReinforcers/);
  assert.throws(() => new Session("FR1", { rateHz: 2 }), /unknown field `rateHz`/);
  assert.throws(() => new Session("FR1", { exitTime: NaN }), /options/);
  // The module still works after the errors.
  assert.ok(runVirtual("FR1", ok).startsWith("# OKL v1\n"));
});

test("unfinished text is an error, not a dead module", () => {
  for (const schedule of ["FR", "VI 30-", "Conc(", "@", "let", "(".repeat(2000), "Conc(VI 30-s, "]) {
    assert.throws(() => new Session(schedule), Error, schedule);
  }
  assert.equal(new Session("FR 1").state, "IDLE");
});

// The engine's own bindings come along.
test("the exports", () => {
  const names = Object.keys(createRequire(import.meta.url)(process.env.PKG)).filter((n) => !n.startsWith("_"));
  const engine = ["Outcome", "Reinforcer", "ResponseEvent", "Schedule"];
  assert.deepEqual(names.sort(), [...engine, "Session", "runVirtual"].sort());
});
