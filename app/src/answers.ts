// Teacher tools (SPEC-011 §8.2, §8.4; BLUEPRINT G8, G10): answer boxes checked offline without the
// answer in readable form, and Exam mode locked with a password.
//
// The answer is stored only as salted slow-hash commitments of its canonical form (the engine's
// `answer_probe`: the value in coherent SI rounded to the answer's significant figures, with its
// dimension). The slow hash is PBKDF2-SHA-256 from the browser's WebCrypto (ADR-0004): no code
// is added to the engine, and every browser has it. What this does and does not promise is
// stated in the dialogs: students can't read the answer, but a script trying values could find it.

/** The engine's canonical forms of a value (`answerProbe`). */
export interface Probe {
  nearest: string;
  down: string;
  up: string;
  /** "a force". */
  quantity: string;
}

/** An answer box (SPEC-011 §8.2), saved in the region's `props.answer`. */
export interface Answer {
  id: string;
  kind: "value";
  /** The name the student defines in the box. */
  name: string;
  /** Significant figures the value is checked to. */
  sig: number;
  /** A limit on checks, if any, and how many were used (counted in the file). */
  attempts?: number;
  used?: number;
  /** The last verdict, shown again on opening the file. */
  last?: Verdict;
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

const b64 = (bytes: Uint8Array) => btoa(String.fromCharCode(...bytes));
const unb64 = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

export async function slowHash(text: string, salt: string, iterations: number): Promise<string> {
  const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(text), "PBKDF2", false, ["deriveBits"]);
  const bits = await crypto.subtle.deriveBits({ name: "PBKDF2", hash: "SHA-256", salt: unb64(salt), iterations }, key, 256);
  return b64(new Uint8Array(bits));
}

const newSalt = () => b64(crypto.getRandomValues(new Uint8Array(16)));
const dimOf = (canonical: string) => canonical.slice(canonical.indexOf("|") + 1);

/** A new answer box for `name`, from the engine's forms of the expected value at `sig` and
 *  `sig − 1` significant figures. */
export async function makeAnswer(name: string, sig: number, expected: Probe, rougher: Probe, attempts?: number): Promise<Answer> {
  const salt = newSalt();
  const iterations = ANSWER_ITERATIONS;
  const [commit, near] = await Promise.all([slowHash(expected.nearest, salt, iterations), slowHash(rougher.nearest, salt, iterations)]);
  return {
    id: `ans-${newSalt().replace(/[^A-Za-z0-9]/g, "").slice(0, 10)}`,
    kind: "value",
    name,
    sig,
    ...(attempts ? { attempts, used: 0 } : {}),
    check: { kdf: "pbkdf2-sha256", iterations, salt, commit, near, quantity: expected.quantity, dim: dimOf(expected.nearest) },
  };
}

/** Checks a student's value (the engine's forms of it at `sig` and `sig − 1`). */
export async function checkAnswer(a: Answer, value: Probe, rougher: Probe): Promise<Verdict> {
  if (dimOf(value.nearest) !== a.check.dim) return "dimension";
  const { salt, iterations } = a.check;
  const matches = async (p: Probe, commit: string) => {
    for (const form of new Set([p.nearest, p.down, p.up])) if ((await slowHash(form, salt, iterations)) === commit) return true;
    return false;
  };
  if (await matches(value, a.check.commit)) return "correct";
  if (a.sig > 1 && (await matches(rougher, a.check.near))) return "close";
  return "wrong";
}

/** What the student is told. */
export function verdictText(v: Verdict, a: Answer, quantity?: string): string {
  switch (v) {
    case "correct":
      return "✓ Correct";
    case "close":
      return `≈ Nearly: right to ${a.sig - 1} significant figures, check your rounding (${a.sig} are expected)`;
    case "dimension":
      return `✗ Your answer is ${quantity ?? "another kind of quantity"}, expected ${a.check.quantity}`;
    default:
      return "✗ Not right yet";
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

/** An answer as read from a file, or undefined when it is not one. */
export function answerOf(raw: unknown): Answer | undefined {
  const a = raw as Partial<Answer> | undefined;
  const c = a?.check as Partial<Answer["check"]> | undefined;
  if (!a || a.kind !== "value" || typeof a.name !== "string" || typeof a.sig !== "number" || !c) return undefined;
  if (c.kdf !== "pbkdf2-sha256" || typeof c.salt !== "string" || typeof c.commit !== "string" || typeof c.iterations !== "number") return undefined;
  return a as Answer;
}

export function lockOf(raw: unknown): ExamLock | undefined {
  const l = raw as Partial<ExamLock> | undefined;
  if (!l || l.kdf !== "pbkdf2-sha256" || typeof l.salt !== "string" || typeof l.verifier !== "string" || typeof l.iterations !== "number") return undefined;
  return l as ExamLock;
}
