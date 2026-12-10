// Teacher tools (SPEC-011 §8.4): `node --test scripts/answers.test.mjs`. The answer is only in the
// file as commitments; checking finds it from the student's value; a wrong dimension is named;
// the lock opens with its password only.
import { test } from "node:test";
import assert from "node:assert/strict";
import { ANSWER_ITERATIONS, answerOf, checkAnswer, easyToGuess, lockOf, makeAnswer, makeLock, opensLock, passwordProblem, slowHash, verdictText } from "../src/answers.ts";

const F = "1,1,-2,0,0,0,0,0";
const probe = (down, nearest, up, quantity = "a force", dim = F) => ({ down: `${down}|${dim}`, nearest: `${nearest}|${dim}`, up: `${up}|${dim}`, quantity });

test("an answer is checked without being readable", async () => {
  // 12.5 kN expected at 3 s.f. (and 13 kN at 2).
  const a = await makeAnswer("F", 3, probe("125e2", "125e2", "125e2"), probe("12e3", "13e3", "13e3"), 3);
  const saved = JSON.stringify(a);
  assert.ok(!saved.includes("125e2") && !saved.includes("12.5"), saved);
  assert.deepEqual(answerOf(JSON.parse(saved)), a);
  assert.equal(await checkAnswer(a, probe("125e2", "125e2", "125e2"), probe("12e3", "13e3", "13e3")), "correct");
  // 12.549 kN: rounded down it meets the answer.
  assert.equal(await checkAnswer(a, probe("125e2", "125e2", "126e2"), probe("12e3", "13e3", "13e3")), "correct");
  // 12.7 kN: right to two figures only.
  assert.equal(await checkAnswer(a, probe("127e2", "127e2", "127e2"), probe("12e3", "13e3", "13e3")), "close");
  assert.equal(await checkAnswer(a, probe("200e2", "200e2", "200e2"), probe("20e3", "20e3", "20e3")), "wrong");
  const length = probe("125e-1", "125e-1", "125e-1", "a length", "1,0,0,0,0,0,0,0");
  assert.equal(await checkAnswer(a, length, length), "dimension");
  assert.equal(verdictText("dimension", a, "a length"), "✗ Your answer is a length, expected a force");
});

test("whole numbers are easy to guess, and the UI is told so", () => {
  const plain = (n) => probe(n, n, n, "a plain number", "0,0,0,0,0,0,0,0");
  assert.equal(easyToGuess(plain("42e0")), true);
  assert.equal(easyToGuess(plain("125e-1")), false);
  assert.equal(easyToGuess(probe("125e2", "125e2", "125e2")), false);
});

test("the exam lock opens with its password only", async () => {
  assert.ok(passwordProblem("short"));
  assert.equal(passwordProblem("correct horse battery staple"), null);
  assert.equal(passwordProblem("twelve chars"), null);
  const lock = await makeLock("teacher-secret-1");
  assert.deepEqual(lockOf(JSON.parse(JSON.stringify(lock))), lock);
  assert.equal(await opensLock(lock, "teacher-secret-1"), true);
  assert.equal(await opensLock(lock, "teacher-secret-2"), false);
});

test("a guess costs real time", async () => {
  const t = performance.now();
  await slowHash("125e2|" + F, "AAAAAAAAAAAAAAAAAAAAAA==", ANSWER_ITERATIONS);
  const ms = performance.now() - t;
  console.log(`one guess: ${ms.toFixed(0)} ms`);
  assert.ok(ms > 20, `${ms} ms`);
});
