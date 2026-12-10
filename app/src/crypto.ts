// The browser's WebCrypto, as the teacher tools use it (SPEC-011 §8.4, ADR-0004, ADR-0006):
// PBKDF2-SHA-256 for slow hashes and keys from passwords, AES-256-GCM to seal, Ed25519 to sign,
// SHA-256 to fingerprint. Nothing here is added to the engine, and every current browser has it.

export const b64 = (bytes: Uint8Array): string => {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s);
};
export const unb64 = (s: string): Uint8Array => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
export const newSalt = (): string => b64(crypto.getRandomValues(new Uint8Array(16)));
const utf8 = (s: string) => new TextEncoder().encode(s);

/** PBKDF2-SHA-256 of `text`: 32 bytes, base64. */
export async function slowHash(text: string, salt: string, iterations: number): Promise<string> {
  const key = await crypto.subtle.importKey("raw", utf8(text), "PBKDF2", false, ["deriveBits"]);
  const bits = await crypto.subtle.deriveBits({ name: "PBKDF2", hash: "SHA-256", salt: unb64(salt) as BufferSource, iterations }, key, 256);
  return b64(new Uint8Array(bits));
}

/** An AES-256-GCM key from a secret (a password, a release code, an answer's canonical form). */
export async function keyFrom(secret: string, salt: string, iterations: number): Promise<CryptoKey> {
  const base = await crypto.subtle.importKey("raw", utf8(secret), "PBKDF2", false, ["deriveKey"]);
  return crypto.subtle.deriveKey(
    { name: "PBKDF2", hash: "SHA-256", salt: unb64(salt) as BufferSource, iterations },
    base,
    { name: "AES-GCM", length: 256 },
    false,
    ["encrypt", "decrypt"],
  );
}

/** Bytes encrypted with AES-256-GCM: a random 96-bit nonce and the ciphertext with its tag. */
export interface Sealed {
  iv: string;
  data: string;
}

export async function seal(key: CryptoKey, bytes: Uint8Array): Promise<Sealed> {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, bytes as BufferSource);
  return { iv: b64(iv), data: b64(new Uint8Array(data)) };
}

/** The bytes, or an exception when the key is wrong or the data was changed. */
export async function unseal(key: CryptoKey, s: Sealed): Promise<Uint8Array> {
  const data = await crypto.subtle.decrypt({ name: "AES-GCM", iv: unb64(s.iv) as BufferSource }, key, unb64(s.data) as BufferSource);
  return new Uint8Array(data);
}

/** A random content key, and the same as raw bytes (to be sealed under other keys). */
export async function contentKey(raw?: Uint8Array): Promise<{ key: CryptoKey; raw: Uint8Array }> {
  const bytes = raw ?? crypto.getRandomValues(new Uint8Array(32));
  const key = await crypto.subtle.importKey("raw", bytes as BufferSource, "AES-GCM", false, ["encrypt", "decrypt"]);
  return { key, raw: bytes };
}

/** SHA-256, hex. */
export async function sha256(text: string): Promise<string> {
  const d = new Uint8Array(await crypto.subtle.digest("SHA-256", utf8(text)));
  return [...d].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** JSON with object keys sorted, so the same content always gives the same text (to hash or sign). */
export function canonicalJson(v: unknown): string {
  if (Array.isArray(v)) return `[${v.map(canonicalJson).join(",")}]`;
  if (v && typeof v === "object") {
    const o = v as Record<string, unknown>;
    return `{${Object.keys(o)
      .filter((k) => o[k] !== undefined)
      .sort()
      .map((k) => `${JSON.stringify(k)}:${canonicalJson(o[k])}`)
      .join(",")}}`;
  }
  return JSON.stringify(v);
}

export const text = (bytes: Uint8Array): string => new TextDecoder().decode(bytes);
export { utf8 };
