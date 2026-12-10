// Teacher tools (SPEC-011 §8.2, §8.4; BLUEPRINT G8, G10): answer boxes checked offline without the
// answer in readable form, and Exam mode locked with a password.
//
// The answer is stored only as salted slow-hash commitments of its canonical form:
// - a value: the engine's `answer_probe`, the value in coherent SI rounded to the answer's
//   significant figures, with its dimension;
// - an expression: the engine's `answer_function_probe`, the function's values at fixed sample
//   points (so any equivalent formula matches);
// - a choice: the option's number.
// The slow hash is PBKDF2-SHA-256 from the browser's WebCrypto (ADR-0004). What this does and does
// not promise is stated in the dialogs: students can't read the answer, but a script trying values
// could find it (for a choice, simply by trying each option).

import { b64, newSalt, slowHash } from "./crypto.ts";
import { guideOf, type Guide } from "./guides.ts";

export { slowHash };

/** The engine's canonical forms of a value (`answerProbe`). */
export interface Probe {
  nearest: string;
  down: string;
  up: string;
  /** "a force". */
  quantity: string;
}

/** The engine's canonical form of a function (`answerFunctionProbe`). */
export interface FnProbe {
  form: string;
  quantity: string;
  params: string[];
}

/** What every kind of answer box has (SPEC-011 §8.2). */
interface AnswerBase {
  id: string;
  /** A limit on checks, if any, and how many were used (counted in the file). */
  attempts?: number;
  used?: number;
  /** The last verdict, shown again on opening the file. */
  last?: Verdict;
  /** `on-submit`: no Check button; the answer is checked when the student presses Submit. */
  feedback?: "on-submit";
  /** A guided solution, released by its policy (SPEC-011 §8.3). */
  guide?: Guide;
}

/** A value with units, saved in the region's `props.answer`. */
export interface ValueAnswer extends AnswerBase {
  kind: "value";
  /** The name the student defines in the box. */
  name: string;
  /** Significant figures the value is checked to. */
  sig: number;
  check: {
    kdf: "pbkdf2-sha256";
    iterations: number;
    salt: string;
    /** Commitment of the canonical form at `sig`, and at `sig − 1` ("≈ check the rounding"). */
    commit: string;
    near: string;
    /** The expected kind of quantity, in clear, so a wrong dimension is named precisely. */
    quantity: string;
    dim: string;
  };
}

/** A function the student defines (`f(x) = …`), equivalent to the teacher's. */
export interface ExpressionAnswer extends AnswerBase {
  kind: "expression";
  name: string;
  /** How many parameters, and their units (comma-separated; empty for plain numbers). */
  params: number;
  units: string;
  check: { kdf: "pbkdf2-sha256"; iterations: number; salt: string; commit: string; quantity: string };
}

/** Multiple choice (or true / false): the student picks one option. */
export interface ChoiceAnswer extends AnswerBase {
  kind: "choice";
  options: string[];
  /** The option the student picked (0-based). */
  picked?: number;
  check: { kdf: "pbkdf2-sha256"; iterations: number; salt: string; commit: string };
}

export type Answer = ValueAnswer | ExpressionAnswer | ChoiceAnswer;
export type Verdict = "correct" | "close" | "wrong" | "dimension";

/** Exam mode locked by a teacher's password (setting `examLock`). */
export interface ExamLock {
  kdf: "pbkdf2-sha256";
  iterations: number;
  salt: string;
  verifier: string;
}

/** About 50 ms per guess on a laptop (SPEC-011 §8.4). */
export const ANSWER_ITERATIONS = 300_000;
/** OWASP's figure for PBKDF2-SHA-256 passwords. */
export const LOCK_ITERATIONS = 600_000;

const dimOf = (canonical: string) => canonical.slice(canonical.indexOf("|") + 1);
const newId = () => `ans-${b64(crypto.getRandomValues(new Uint8Array(9))).replace(/[^A-Za-z0-9]/g, "").slice(0, 10)}`;
const limit = (attempts?: number) => (attempts ? { attempts, used: 0 } : {});

/** A new value answer for `name`, from the engine's forms of the expected value at `sig` and
 *  `sig − 1` significant figures. */
export async function makeAnswer(name: string, sig: number, expected: Probe, rougher: Probe, attempts?: number): Promise<ValueAnswer> {
  const salt = newSalt();
  const iterations = ANSWER_ITERATIONS;
  const [commit, near] = await Promise.all([slowHash(expected.nearest, salt, iterations), slowHash(rougher.nearest, salt, iterations)]);
  return {
    id: newId(),
    kind: "value",
    name,
    sig,
    ...limit(attempts),
    check: { kdf: "pbkdf2-sha256", iterations, salt, commit, near, quantity: expected.quantity, dim: dimOf(expected.nearest) },
  };
}

/** A new expression answer: the function `name`, from the engine's form of the teacher's. */
export async function makeExpressionAnswer(name: string, expected: FnProbe, units: string, attempts?: number): Promise<ExpressionAnswer> {
  const salt = newSalt();
  return {
    id: newId(),
    kind: "expression",
    name,
    params: expected.params.length,
    units,
    ...limit(attempts),
    check: { kdf: "pbkdf2-sha256", iterations: ANSWER_ITERATIONS, salt, commit: await slowHash(expected.form, salt, ANSWER_ITERATIONS), quantity: expected.quantity },
  };
}

/** The canonical form of a choice. */
export const choiceForm = (index: number) => `choice|${index}`;

/** A new multiple-choice answer: `correct` is the right option's number (0-based). */
export async function makeChoiceAnswer(options: string[], correct: number, attempts?: number): Promise<ChoiceAnswer> {
  const salt = newSalt();
  return {
    id: newId(),
    kind: "choice",
    options,
    ...limit(attempts),
    check: { kdf: "pbkdf2-sha256", iterations: ANSWER_ITERATIONS, salt, commit: await slowHash(choiceForm(correct), salt, ANSWER_ITERATIONS) },
  };
}

/** A verdict, and for a right answer the canonical form that matched: the secret that opens a
 *  guide released "after a correct answer". */
export interface Found {
  verdict: Verdict;
  secret?: string;
}

/** Checks a student's value (the engine's forms of it at `sig` and `sig − 1`). */
export async function findAnswer(a: ValueAnswer, value: Probe, rougher: Probe): Promise<Found> {
  if (dimOf(value.nearest) !== a.check.dim) return { verdict: "dimension" };
  const { salt, iterations } = a.check;
  const match = async (p: Probe, commit: string) => {
    for (const form of new Set([p.nearest, p.down, p.up])) if ((await slowHash(form, salt, iterations)) === commit) return form;
    return undefined;
  };
  const secret = await match(value, a.check.commit);
  if (secret) return { verdict: "correct", secret };
  if (a.sig > 1 && (await match(rougher, a.check.near))) return { verdict: "close" };
  return { verdict: "wrong" };
}

export async function checkAnswer(a: ValueAnswer, value: Probe, rougher: Probe): Promise<Verdict> {
  return (await findAnswer(a, value, rougher)).verdict;
}

/** Checks a student's function (the engine's form of it). */
export async function findExpression(a: ExpressionAnswer, f: FnProbe): Promise<Found> {
  if (f.params.length !== a.params) return { verdict: "wrong" };
  if (f.quantity !== a.check.quantity) return { verdict: "dimension" };
  return (await slowHash(f.form, a.check.salt, a.check.iterations)) === a.check.commit ? { verdict: "correct", secret: f.form } : { verdict: "wrong" };
}

/** Checks the option a student picked. */
export async function findChoice(a: ChoiceAnswer, picked: number): Promise<Found> {
  const form = choiceForm(picked);
  return (await slowHash(form, a.check.salt, a.check.iterations)) === a.check.commit ? { verdict: "correct", secret: form } : { verdict: "wrong" };
}

/** What the student is told. */
export function verdictText(v: Verdict, a: Answer, quantity?: string): string {
  switch (v) {
    case "correct":
      return "✓ Correct";
    case "close":
      return a.kind === "value" ? `≈ Nearly: right to ${a.sig - 1} significant figures, check your rounding (${a.sig} are expected)` : "✗ Not right yet";
    case "dimension":
      return a.kind === "expression"
        ? `✗ Your function gives ${quantity ?? "another kind of quantity"}, expected ${a.check.quantity}`
        : `✗ Your answer is ${quantity ?? "another kind of quantity"}, expected ${a.kind === "value" ? a.check.quantity : "another kind"}`;
    default:
      return a.kind === "expression" ? "✗ Not equivalent to the expected formula" : "✗ Not right yet";
  }
}

/** Whether the answer space is small enough to try out quickly: a plain whole number. */
export function easyToGuess(expected: Probe): boolean {
  const [num, dim] = expected.nearest.split("|");
  if (dim!.split(",").some((e) => e !== "0")) return false;
  if (num === "0") return true;
  const [m, e] = num!.split("e").map(Number);
  return e! >= 0 && Math.abs(m! * 10 ** e!) < 10_000;
}

/** Why a password is too weak, or null: at least 12 characters, or 4 words (SPEC-011 §8.4). */
export function passwordProblem(pw: string): string | null {
  if (pw.length >= 12 || pw.trim().split(/\s+/).length >= 4) return null;
  return "Use at least 12 characters, or 4 words.";
}

export async function makeLock(password: string): Promise<ExamLock> {
  const salt = newSalt();
  return { kdf: "pbkdf2-sha256", iterations: LOCK_ITERATIONS, salt, verifier: await slowHash(password, salt, LOCK_ITERATIONS) };
}

export async function opensLock(lock: ExamLock, password: string): Promise<boolean> {
  return (await slowHash(password, lock.salt, lock.iterations)) === lock.verifier;
}

const isKdf = (c: unknown): c is { kdf: "pbkdf2-sha256"; salt: string; commit: string; iterations: number } => {
  const k = c as { kdf?: unknown; salt?: unknown; commit?: unknown; iterations?: unknown } | undefined;
  return !!k && k.kdf === "pbkdf2-sha256" && typeof k.salt === "string" && typeof k.commit === "string" && typeof k.iterations === "number";
};

/** An answer as read from a file, or undefined when it is not one. */
export function answerOf(raw: unknown): Answer | undefined {
  const a = raw as (Partial<ValueAnswer> & Partial<ExpressionAnswer> & Partial<ChoiceAnswer> & { kind?: string }) | undefined;
  if (!a || typeof a.id !== "string" || !isKdf(a.check)) return undefined;
  const ok =
    (a.kind === "value" && typeof a.name === "string" && typeof a.sig === "number") ||
    (a.kind === "expression" && typeof a.name === "string" && typeof a.params === "number" && typeof a.units === "string") ||
    (a.kind === "choice" && Array.isArray(a.options) && a.options.every((o) => typeof o === "string"));
  if (!ok) return undefined;
  const guide = guideOf(a.guide);
  const { guide: _ignored, ...rest } = a;
  return { ...rest, ...(guide ? { guide } : {}) } as unknown as Answer;
}

export function lockOf(raw: unknown): ExamLock | undefined {
  const l = raw as Partial<ExamLock> | undefined;
  if (!l || l.kdf !== "pbkdf2-sha256" || typeof l.salt !== "string" || typeof l.verifier !== "string" || typeof l.iterations !== "number") return undefined;
  return l as ExamLock;
}
