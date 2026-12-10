// Teacher tools, second part (SPEC-011 §8.2–8.4): `node --test scripts/teacher.test.mjs`.
// Expression and choice answers, guided answers sealed by policy, signatures that detect changes,
// the student version, and submission hashes.
import { test } from "node:test";
import assert from "node:assert/strict";
import { answerOf, findChoice, findExpression, makeChoiceAnswer, makeExpressionAnswer, verdictText } from "../src/answers.ts";
import { guideCode, guideOf, makeGuide, newCode, normalizeCode, openGuide, releasedNow } from "../src/guides.ts";
import { createTeacher, lockFrom, parts, sign, studentVersion, submissionHash, teacherOf, unlockTeacher, verify } from "../src/teacher.ts";
import { opensLock } from "../src/answers.ts";

const PW = "correct horse battery staple";

test("expression and choice answers", async () => {
  const f = { form: "1|169e-2|…", quantity: "a plain number", params: ["x"] };
  const a = await makeExpressionAnswer("f", f, "", 3);
  assert.ok(!JSON.stringify(a).includes("169e-2"));
  assert.deepEqual(answerOf(JSON.parse(JSON.stringify(a))), a);
  assert.equal((await findExpression(a, { ...f, params: ["t"] })).verdict, "correct");
  assert.equal((await findExpression(a, { ...f, form: "1|2|…" })).verdict, "wrong");
  assert.equal((await findExpression(a, { ...f, params: ["x", "y"] })).verdict, "wrong");
  const dim = await findExpression(a, { ...f, quantity: "a length" });
  assert.equal(verdictText(dim.verdict, a, "a length"), "✗ Your function gives a length, expected a plain number");

  const c = await makeChoiceAnswer(["3 m", "4 m", "5 m"], 2);
  assert.ok(!JSON.stringify(c).includes("choice|2"));
  assert.equal((await findChoice(c, 2)).verdict, "correct");
  assert.equal((await findChoice(c, 0)).verdict, "wrong");
  assert.deepEqual(answerOf(JSON.parse(JSON.stringify({ ...c, picked: 1 }))).picked, 1);
});

test("guided answers open by their policy only", async () => {
  const { teacher, session } = await createTeacher(PW);
  const steps = ["Draw the free body.", "Sum the forces: `F = m·a`."];
  // In clear: always, and after n tries (a rule the app keeps, not a secret).
  const always = (await makeGuide(steps, "always", {})).guide;
  assert.deepEqual(always.steps, steps);
  const after = (await makeGuide(steps, "after-attempts", { after: 2 })).guide;
  assert.equal(releasedNow(after, 1), false);
  assert.equal(releasedNow(after, 2), true);
  // Sealed: the steps are not in the file.
  const { guide: coded, code } = await makeGuide(steps, "on-code", { teacherKey: session.key });
  const saved = JSON.stringify(coded);
  assert.ok(!saved.includes("free body") && !saved.includes(code), saved);
  assert.equal(await openGuide(coded, {}), null);
  assert.equal(await openGuide(coded, { code: newCode() }), null);
  // The code opens it however it is typed; the teacher's key opens it and gives the code back.
  assert.deepEqual(await openGuide(guideOf(JSON.parse(saved)), { code: code.toLowerCase().replace(/-/g, " ") }), steps);
  assert.deepEqual(await openGuide(coded, { teacherKey: session.key }), steps);
  assert.equal(await guideCode(coded, session.key), code);
  assert.equal(normalizeCode("o1-il"), "0111");
  // After a correct answer: the answer's canonical form is the key.
  const right = (await makeGuide(steps, "after-correct", { teacherKey: session.key, answerSecret: "125e2|1,1,-2,0,0,0,0,0" })).guide;
  assert.equal(await openGuide(right, { answerSecret: "126e2|1,1,-2,0,0,0,0,0" }), null);
  assert.deepEqual(await openGuide(right, { answerSecret: "125e2|1,1,-2,0,0,0,0,0" }), steps);
  // A sealed policy needs the teacher's key.
  await assert.rejects(makeGuide(steps, "never", {}));
  // Another password does not unlock; the right one gives a key that opens the guides.
  assert.equal(await unlockTeacher(teacher, "not the teacher password"), null);
  const again = await unlockTeacher(teacherOf(JSON.parse(JSON.stringify(teacher))), PW);
  assert.deepEqual(await openGuide(coded, { teacherKey: again.key }), steps);
  // The Exam lock opens with the same password.
  assert.ok(await opensLock(lockFrom(teacher), PW));
});

test("a signature detects changes to locked content, not the student's work", async () => {
  const { teacher, session } = await createTeacher(PW);
  const answer = await makeChoiceAnswer(["yes", "no"], 0, 2);
  const boxes = [
    { id: "A", kind: "text", text: "A beam of length 2 m…", locked: true },
    { id: "B", kind: "math", text: "L = 2 m", locked: true },
    { id: "C", kind: "text", text: "Is it safe?", answer },
  ];
  const exam = { exam: true };
  const signed = { ...teacher, signature: await sign(session, boxes, exam) };
  assert.equal((await verify(signed, boxes, exam)).state, "ok");
  // The student answers, uses tries, picks: still as the teacher signed it.
  const worked = boxes.map((b) => (b.answer ? { ...b, text: "my reasoning", answer: { ...b.answer, used: 1, last: "wrong", picked: 1 } } : b));
  assert.equal((await verify(signed, worked, exam)).state, "ok");
  // Changing the problem, the answer's settings or Exam mode is detected and named.
  const edited = worked.map((b) => (b.id === "B" ? { ...b, text: "L = 3 m" } : b.id === "C" ? { ...b, answer: { ...b.answer, attempts: 99 } } : b));
  const v = await verify(signed, edited, { exam: false });
  assert.equal(v.state, "changed");
  assert.deepEqual(v.changed.sort(), ["answer:C", "box:B", "exam"]);
  // Editing the signed list itself breaks the signature.
  const forged = { ...signed, signature: { ...signed.signature, parts: signed.signature.parts.slice(1) } };
  assert.equal((await verify(forged, boxes, exam)).state, "invalid");
  // The student version keeps a valid signature without the signing key.
  const sv = studentVersion(worked, signed);
  assert.equal(sv.teacher.signingKey, undefined);
  assert.equal(sv.boxes[2].answer.used, 0);
  assert.equal(sv.boxes[2].answer.picked, undefined);
  assert.equal((await verify(sv.teacher, sv.boxes, exam)).state, "ok");
  assert.equal((await parts(sv.boxes, exam)).length, 4);
  // …and can't be signed again.
  const student = await unlockTeacher(sv.teacher, PW);
  await assert.rejects(sign(student, sv.boxes, exam));
});

test("the student version leaves out teacher-only guides and released steps", async () => {
  const { session } = await createTeacher(PW);
  const steps = ["step"];
  const never = (await makeGuide(steps, "never", { teacherKey: session.key })).guide;
  const coded = (await makeGuide(steps, "on-code", { teacherKey: session.key })).guide;
  const a = await makeChoiceAnswer(["a", "b"], 1);
  const boxes = [
    { id: "N", kind: "math", text: "", answer: { ...a, guide: never } },
    { id: "K", kind: "math", text: "", answer: { ...a, guide: { ...coded, steps, revealed: 1 } } },
  ];
  const sv = studentVersion(boxes, undefined).boxes;
  assert.equal(sv[0].answer.guide, undefined);
  const g = sv[1].answer.guide;
  assert.equal(g.steps, undefined);
  assert.equal(g.keys.teacher, undefined);
  assert.equal(g.code, undefined);
  assert.equal(g.revealed, undefined);
  assert.ok(g.keys.code && g.sealed);
});

test("a submission hash covers the answers only", async () => {
  const a = await makeChoiceAnswer(["a", "b"], 1);
  const boxes = [
    { id: "Q", kind: "text", text: "question", locked: true },
    { id: "R", kind: "math", text: "x = 2", answer: { ...a, picked: 0 } },
  ];
  const h = await submissionHash(boxes);
  assert.equal(await submissionHash([{ ...boxes[0], text: "other" }, boxes[1]]), h);
  assert.notEqual(await submissionHash([boxes[0], { ...boxes[1], text: "x = 3" }]), h);
  assert.notEqual(await submissionHash([boxes[0], { ...boxes[1], answer: { ...a, picked: 1 } }]), h);
});
