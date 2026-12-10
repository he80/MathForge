// The teacher's keys and signatures (SPEC-011 §8.4, ADR-0006), the student version of a worksheet,
// and submissions.
//
// A `.lemma` file is open: anyone can edit it with another program. So nothing here *prevents*
// changes. What it gives:
// - sealed content (guides) that can't be read without the teacher password or a release code;
// - a signature (Ed25519) over the teacher's locked content, so the app can say "changed since the
//   teacher locked it", and the teacher's own app can tell its key from another;
// - a submission snapshot (SHA-256 of the student's answers and the time), so later edits show.
// The teacher password gives two keys (PBKDF2-SHA-256 with two salts): a verifier, which the Exam
// lock also uses, and the key that seals the Ed25519 signing key and the guides' content keys.

import { b64, canonicalJson, keyFrom, newSalt, seal, sha256, slowHash, unb64, unseal, type Sealed } from "./crypto.ts";
import type { Answer, ExamLock } from "./answers.ts";
import { sealedPolicy, type Guide } from "./guides.ts";

export const TEACHER_ITERATIONS = 600_000;

export interface Signature {
  /** When it was signed (ISO 8601; the device's clock, for information only). */
  at: string;
  /** What was signed: one SHA-256 per locked part (`box:<id>`, `answer:<id>`, `exam`). */
  parts: [string, string][];
  /** Ed25519 over the canonical JSON of `parts`, base64. */
  sig: string;
}

/** The notebook setting `teacher`. */
export interface Teacher {
  kdf: "pbkdf2-sha256";
  iterations: number;
  /** The password verifier (the same as the Exam lock's). */
  salt: string;
  verifier: string;
  /** Salt of the key that seals the signing key and the guides. */
  keySalt: string;
  /** Ed25519 public key, raw, base64. */
  publicKey: string;
  /** The signing key (PKCS #8), sealed; the student version leaves it out. */
  signingKey?: Sealed;
  signature?: Signature;
}

/** What an unlocked teacher holds in memory (never saved). */
export interface Session {
  key: CryptoKey;
  signing: CryptoKey | null;
  publicKey: string;
}

/** The notebook setting `submissions`: one entry per Submit. */
export interface Submission {
  at: string;
  /** SHA-256 of the student's answers (their boxes' text and picked options). */
  hash: string;
}

/** A box as far as signing and submitting care. */
export interface SignableBox {
  id: string;
  kind: string;
  text: string;
  locked?: boolean;
  answer?: Answer;
}

export async function createTeacher(password: string): Promise<{ teacher: Teacher; session: Session }> {
  const salt = newSalt();
  const keySalt = newSalt();
  const [verifier, key, pair] = await Promise.all([
    slowHash(password, salt, TEACHER_ITERATIONS),
    keyFrom(password, keySalt, TEACHER_ITERATIONS),
    crypto.subtle.generateKey({ name: "Ed25519" }, true, ["sign", "verify"]) as Promise<CryptoKeyPair>,
  ]);
  const pkcs8 = new Uint8Array(await crypto.subtle.exportKey("pkcs8", pair.privateKey));
  const publicKey = b64(new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey)));
  const signing = await crypto.subtle.importKey("pkcs8", pkcs8 as BufferSource, { name: "Ed25519" }, false, ["sign"]);
  rememberKey(publicKey);
  return {
    teacher: { kdf: "pbkdf2-sha256", iterations: TEACHER_ITERATIONS, salt, verifier, keySalt, publicKey, signingKey: await seal(key, pkcs8) },
    session: { key, signing, publicKey },
  };
}

/** The session, or null when the password is wrong. */
export async function unlockTeacher(t: Teacher, password: string): Promise<Session | null> {
  if ((await slowHash(password, t.salt, t.iterations)) !== t.verifier) return null;
  const key = await keyFrom(password, t.keySalt, t.iterations);
  let signing: CryptoKey | null = null;
  if (t.signingKey) {
    const pkcs8 = await unseal(key, t.signingKey);
    signing = await crypto.subtle.importKey("pkcs8", pkcs8 as BufferSource, { name: "Ed25519" }, false, ["sign"]);
    rememberKey(t.publicKey);
  }
  return { key, signing, publicKey: t.publicKey };
}

/** The Exam lock that opens with the teacher password. */
export const lockFrom = (t: Teacher): ExamLock => ({ kdf: t.kdf, iterations: t.iterations, salt: t.salt, verifier: t.verifier });

/** A short fingerprint of a public key, to compare by eye: `3F9A 1C07 B2E4`. */
export async function fingerprint(publicKey: string): Promise<string> {
  return (await sha256(publicKey)).slice(0, 12).toUpperCase().match(/.{4}/g)!.join(" ");
}

// Keys made or unlocked in this browser: "signed with your key" (SPEC-011 §8.4: the teacher's app
// re-verifies collected files).
const KEYRING = "lemma.teacherKeys";
function keyring(): string[] {
  try {
    const v = JSON.parse(globalThis.localStorage?.getItem(KEYRING) ?? "[]") as unknown;
    return Array.isArray(v) ? v.filter((k): k is string => typeof k === "string") : [];
  } catch {
    return [];
  }
}
export function rememberKey(publicKey: string): void {
  const keys = keyring();
  if (!keys.includes(publicKey)) globalThis.localStorage?.setItem(KEYRING, JSON.stringify([...keys, publicKey]));
}
export const knownKey = (publicKey: string): boolean => keyring().includes(publicKey);

/** A guide as signed and as the student gets it: no teacher-only keys, no step count, and no
 *  steps released into this file. `never` guides are teacher-only: left out. */
function studentGuide(g: Guide): Guide | undefined {
  if (g.policy === "never") return undefined;
  const keys = { ...(g.keys?.code ? { code: g.keys.code } : {}), ...(g.keys?.answer ? { answer: g.keys.answer } : {}) };
  return {
    policy: g.policy,
    ...(g.after !== undefined ? { after: g.after } : {}),
    ...(!sealedPolicy(g.policy) && g.steps ? { steps: g.steps } : {}),
    ...(g.sealed ? { sealed: g.sealed } : {}),
    ...(Object.keys(keys).length ? { keys } : {}),
  };
}

/** An answer's settings without the student's part (tries used, verdict, pick) or teacher-only
 *  material: what is signed, and what the student version starts from. */
export function teacherAnswer(a: Answer): Answer {
  const { used: _used, last: _last, guide, ...rest } = a;
  const out = { ...rest, ...(a.attempts ? { used: 0 } : {}) } as Answer;
  if (out.kind === "choice") delete out.picked;
  const g = guide && studentGuide(guide);
  return g ? { ...out, guide: g } : out;
}

/** The locked parts of a page and their hashes. */
export async function parts(boxes: SignableBox[], exam: { exam: boolean; examLock?: ExamLock }): Promise<[string, string][]> {
  const out: [string, string][] = [];
  for (const b of [...boxes].sort((x, y) => x.id.localeCompare(y.id))) {
    if (b.locked) out.push([`box:${b.id}`, await sha256(canonicalJson({ kind: b.kind, text: b.text }))]);
    if (b.answer) out.push([`answer:${b.id}`, await sha256(canonicalJson(teacherAnswer(b.answer)))]);
  }
  out.push(["exam", await sha256(canonicalJson({ exam: exam.exam, examLock: exam.examLock ?? null }))]);
  return out;
}

export async function sign(session: Session, boxes: SignableBox[], exam: { exam: boolean; examLock?: ExamLock }): Promise<Signature> {
  if (!session.signing) throw new Error("this file has no signing key (a student version): sign the teacher's copy");
  const p = await parts(boxes, exam);
  const sig = await crypto.subtle.sign({ name: "Ed25519" }, session.signing, new TextEncoder().encode(canonicalJson(p)));
  return { at: new Date().toISOString(), parts: p, sig: b64(new Uint8Array(sig)) };
}

export type Verification =
  | { state: "unsigned" }
  /** The signature does not match its own list: the list itself was edited. */
  | { state: "invalid"; fingerprint: string }
  | { state: "ok"; fingerprint: string; mine: boolean; at: string }
  /** Signed, but these parts differ from what was signed (or were added or removed). */
  | { state: "changed"; fingerprint: string; mine: boolean; at: string; changed: string[] };

export async function verify(t: Teacher | undefined, boxes: SignableBox[], exam: { exam: boolean; examLock?: ExamLock }): Promise<Verification> {
  if (!t?.signature) return { state: "unsigned" };
  const fp = await fingerprint(t.publicKey);
  let valid = false;
  try {
    const key = await crypto.subtle.importKey("raw", unb64(t.publicKey) as BufferSource, { name: "Ed25519" }, false, ["verify"]);
    valid = await crypto.subtle.verify({ name: "Ed25519" }, key, unb64(t.signature.sig) as BufferSource, new TextEncoder().encode(canonicalJson(t.signature.parts)));
  } catch {
    valid = false;
  }
  if (!valid) return { state: "invalid", fingerprint: fp };
  const signed = new Map(t.signature.parts);
  const now = new Map(await parts(boxes, exam));
  const changed = [...new Set([...signed.keys(), ...now.keys()])].filter((k) => signed.get(k) !== now.get(k));
  const base = { fingerprint: fp, mine: knownKey(t.publicKey), at: t.signature.at };
  return changed.length ? { state: "changed", ...base, changed } : { state: "ok", ...base };
}

/**
 * The student version (SPEC-011 §8.4 "strongest option"): answers keep their commitments but lose
 * the tries used and verdicts; guides lose the teacher's keys and released steps, and `never`
 * guides go; the signing key and submissions go. The signature stays valid: it never covered them.
 */
export function studentVersion<B extends SignableBox>(boxes: B[], teacher: Teacher | undefined): { boxes: B[]; teacher: Teacher | undefined } {
  const { signingKey: _key, ...pub } = teacher ?? ({} as Teacher);
  return {
    boxes: boxes.map((b) => (b.answer ? { ...b, answer: teacherAnswer(b.answer) } : b)),
    teacher: teacher ? (pub as Teacher) : undefined,
  };
}

/** The hash a Submit records: each answer box's text and pick, in a fixed order. */
export async function submissionHash(boxes: SignableBox[]): Promise<string> {
  const answers = boxes
    .filter((b) => b.answer)
    .sort((x, y) => x.id.localeCompare(y.id))
    .map((b) => ({ id: b.id, text: b.text, picked: b.answer!.kind === "choice" ? (b.answer!.picked ?? null) : null }));
  return sha256(canonicalJson(answers));
}

const isSealed = (s: unknown): s is Sealed => !!s && typeof (s as Sealed).iv === "string" && typeof (s as Sealed).data === "string";

export function teacherOf(raw: unknown): Teacher | undefined {
  const t = raw as Partial<Teacher> | undefined;
  if (!t || t.kdf !== "pbkdf2-sha256" || typeof t.iterations !== "number" || typeof t.salt !== "string" || typeof t.verifier !== "string") return undefined;
  if (typeof t.keySalt !== "string" || typeof t.publicKey !== "string") return undefined;
  const s = t.signature as Partial<Signature> | undefined;
  const signature =
    s && typeof s.at === "string" && typeof s.sig === "string" && Array.isArray(s.parts) && s.parts.every((p) => Array.isArray(p) && p.length === 2 && p.every((x) => typeof x === "string"))
      ? (s as Signature)
      : undefined;
  return {
    kdf: "pbkdf2-sha256",
    iterations: t.iterations,
    salt: t.salt,
    verifier: t.verifier,
    keySalt: t.keySalt,
    publicKey: t.publicKey,
    ...(isSealed(t.signingKey) ? { signingKey: t.signingKey } : {}),
    ...(signature ? { signature } : {}),
  };
}

export function submissionsOf(raw: unknown): Submission[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const list = raw.filter((s): s is Submission => !!s && typeof (s as Submission).at === "string" && typeof (s as Submission).hash === "string");
  return list.length ? list : undefined;
}
