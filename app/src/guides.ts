// Guided answers (SPEC-011 §8.3): a teacher's worked solution in steps, shown to the student one
// step at a time when its release policy allows.
//
// Policies, and what each can promise in a file the student holds (ADR-0006):
// - `always`, `after-attempts`: the steps are in the file in clear. After n tries is a rule the
//   app keeps, not a secret: someone reading the file can see the steps. The dialog says so.
// - `after-correct`, `on-code`, `never`: the steps are sealed (AES-256-GCM under a random content
//   key). The content key is sealed again under the teacher's key (so the teacher can edit), under
//   a key from the release code (`on-code`), or under a key from the right answer's canonical form
//   (`after-correct`: entering the right answer is what opens it). `never` is for the teacher only,
//   and the student version leaves it out.

import { contentKey, keyFrom, newSalt, seal, text, unseal, utf8, type Sealed } from "./crypto.ts";

export type Policy = "always" | "after-attempts" | "after-correct" | "on-code" | "never";
export const POLICIES: Policy[] = ["always", "after-attempts", "after-correct", "on-code", "never"];

/** A content key sealed under a key from a secret (PBKDF2-SHA-256). */
export interface Wrapped extends Sealed {
  salt: string;
  iterations: number;
}

export interface Guide {
  policy: Policy;
  /** `after-attempts`: how many checks first. */
  after?: number;
  /** The steps (Markdown), in clear: `always` and `after-attempts`, or once released to this student. */
  steps?: string[];
  /** The steps, sealed under the guide's content key. */
  sealed?: Sealed;
  keys?: { teacher?: Sealed; code?: Wrapped; answer?: Wrapped };
  /** The release code, sealed under the teacher's key, so the teacher can read it again. */
  code?: Sealed;
  /** How many steps the student has shown (the teacher can see how much help was used). */
  revealed?: number;
}

/** About 50 ms per try, like an answer commitment. */
export const CODE_ITERATIONS = 300_000;

export const sealedPolicy = (p: Policy): boolean => p === "after-correct" || p === "on-code" || p === "never";

const CROCKFORD = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/** A release code: 80 random bits as 16 Crockford base-32 characters, `K7QD-9M2X-…`. */
export function newCode(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  const chars = [...bytes].map((b) => CROCKFORD[b % 32]).join("");
  return chars.match(/.{4}/g)!.join("-");
}

/** A code as typed: case, spaces and dashes don't matter; O reads as 0, I and L as 1. */
export function normalizeCode(code: string): string {
  return code
    .toUpperCase()
    .replace(/[^0-9A-Z]/g, "")
    .replace(/O/g, "0")
    .replace(/[IL]/g, "1");
}

async function wrap(secret: string, raw: Uint8Array): Promise<Wrapped> {
  const salt = newSalt();
  return { salt, iterations: CODE_ITERATIONS, ...(await seal(await keyFrom(secret, salt, CODE_ITERATIONS), raw)) };
}

async function unwrap(secret: string, w: Wrapped): Promise<Uint8Array | null> {
  try {
    return await unseal(await keyFrom(secret, w.salt, w.iterations), w);
  } catch {
    return null;
  }
}

/**
 * A guide for `steps`. A sealed policy needs the teacher's key (`teacherKey`), and `after-correct`
 * the right answer's canonical form (`answerSecret`). `on-code` also returns the release code.
 */
export async function makeGuide(
  steps: string[],
  policy: Policy,
  opts: { after?: number; teacherKey?: CryptoKey; answerSecret?: string },
): Promise<{ guide: Guide; code?: string }> {
  if (!sealedPolicy(policy)) {
    return { guide: { policy, ...(policy === "after-attempts" ? { after: Math.max(1, opts.after ?? 1) } : {}), steps } };
  }
  if (!opts.teacherKey) throw new Error("the teacher password is needed to seal a guided answer");
  const ck = await contentKey();
  const keys: NonNullable<Guide["keys"]> = { teacher: await seal(opts.teacherKey, ck.raw) };
  const guide: Guide = { policy, sealed: await seal(ck.key, utf8(JSON.stringify(steps))), keys };
  let code: string | undefined;
  if (policy === "on-code") {
    code = newCode();
    keys.code = await wrap(normalizeCode(code), ck.raw);
    guide.code = await seal(opts.teacherKey, utf8(code));
  }
  if (policy === "after-correct") {
    if (!opts.answerSecret) throw new Error("the answer is needed to seal a guide released after a correct answer");
    keys.answer = await wrap(opts.answerSecret, ck.raw);
  }
  return { guide, ...(code ? { code } : {}) };
}

/** The steps, if `how` opens them: the teacher's key, a release code, or the right answer. */
export async function openGuide(g: Guide, how: { teacherKey?: CryptoKey; code?: string; answerSecret?: string }): Promise<string[] | null> {
  if (g.steps) return g.steps;
  if (!g.sealed) return null;
  let raw: Uint8Array | null = null;
  if (how.teacherKey && g.keys?.teacher) raw = await unseal(how.teacherKey, g.keys.teacher).catch(() => null);
  if (!raw && how.code && g.keys?.code) raw = await unwrap(normalizeCode(how.code), g.keys.code);
  if (!raw && how.answerSecret && g.keys?.answer) raw = await unwrap(how.answerSecret, g.keys.answer);
  if (!raw) return null;
  try {
    const steps = JSON.parse(text(await unseal((await contentKey(raw)).key, g.sealed))) as unknown;
    return Array.isArray(steps) && steps.every((s) => typeof s === "string") ? steps : null;
  } catch {
    return null;
  }
}

/** The release code, for the teacher. */
export async function guideCode(g: Guide, teacherKey: CryptoKey): Promise<string | null> {
  if (!g.code) return null;
  try {
    return text(await unseal(teacherKey, g.code));
  } catch {
    return null;
  }
}

/** Whether the policy lets the student see the steps now, without a secret. */
export function releasedNow(g: Guide, used: number): boolean {
  if (g.policy === "always") return true;
  if (g.policy === "after-attempts") return used >= (g.after ?? 1);
  // A sealed guide already opened in this student's file.
  return g.policy !== "never" && !!g.steps;
}

/** What the student is told about when the guide opens. */
export function policyText(g: Guide): string {
  switch (g.policy) {
    case "always":
      return "Guided answer";
    case "after-attempts":
      return `Guided answer after ${g.after ?? 1} ${(g.after ?? 1) === 1 ? "try" : "tries"}`;
    case "after-correct":
      return "Guided answer once your answer is right";
    case "on-code":
      return "Guided answer with a code from your teacher";
    default:
      return "Guided answer (teacher only)";
  }
}

const isSealed = (s: unknown): s is Sealed => !!s && typeof (s as Sealed).iv === "string" && typeof (s as Sealed).data === "string";
const isWrapped = (w: unknown): w is Wrapped => isSealed(w) && typeof (w as Wrapped).salt === "string" && typeof (w as Wrapped).iterations === "number";

/** A guide as read from a file, or undefined. */
export function guideOf(raw: unknown): Guide | undefined {
  const g = raw as Partial<Guide> | undefined;
  if (!g || !POLICIES.includes(g.policy as Policy)) return undefined;
  const steps = Array.isArray(g.steps) && g.steps.every((s) => typeof s === "string") ? g.steps : undefined;
  if (!steps && !isSealed(g.sealed)) return undefined;
  const k = g.keys ?? {};
  const keys = {
    ...(isSealed(k.teacher) ? { teacher: k.teacher } : {}),
    ...(isWrapped(k.code) ? { code: k.code } : {}),
    ...(isWrapped(k.answer) ? { answer: k.answer } : {}),
  };
  return {
    policy: g.policy as Policy,
    ...(typeof g.after === "number" ? { after: g.after } : {}),
    ...(steps ? { steps } : {}),
    ...(isSealed(g.sealed) ? { sealed: g.sealed } : {}),
    ...(Object.keys(keys).length ? { keys } : {}),
    ...(isSealed(g.code) ? { code: g.code } : {}),
    ...(typeof g.revealed === "number" ? { revealed: g.revealed } : {}),
  };
}
