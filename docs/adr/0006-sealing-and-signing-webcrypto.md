# ADR-0006: Guides are sealed with AES-256-GCM and pages signed with Ed25519, both from WebCrypto (for now)

- **Status:** accepted
- **Date:** 2026-12-10
- **Deciders:** ARCH
- **Related:** BLUEPRINT G9, G10; SPEC-011 §8.3, §8.4; ADR-0004; TODO stage 35

## Context

SPEC-011 §8.4 names the crypto for the second part of the teacher tools:

- Argon2id to turn the teacher password into a key;
- XChaCha20-Poly1305 to seal guided answers and the answer key;
- Ed25519 to sign locked content;
- BLAKE3 for hashes.

These tools run in the playground, a single HTML file opened from `file://`. ADR-0004 already chose WebCrypto's PBKDF2 over Argon2id there, to add no engine bytes and no dependencies. The engine is at 564 KB of a 600 KB budget (ADR-0002).

WebCrypto in current browsers (Chrome/Edge 137+, Firefox 129+, Safari 17+) and in Node 22+ has:

- PBKDF2;
- AES-GCM;
- SHA-256;
- Ed25519, now that browsers ship it.

It has no XChaCha20 and no BLAKE3.

## Decision

- **Teacher password.** It gives two values, using PBKDF2-SHA-256 with 600 000 iterations and two salts:
  - a **verifier**, which the Exam lock reuses, so one password does both;
  - a **sealing key**, AES-256-GCM.
  The notebook setting `teacher` holds:
  - the salts and the verifier;
  - the Ed25519 public key;
  - the Ed25519 private key (PKCS #8), sealed under the sealing key;
  - the signature.
- **Guided answers.** Steps whose policy is `after-correct`, `on-code` or `never` are sealed with AES-256-GCM, under a random 256-bit content key with a random 96-bit nonce per message. The content key is sealed again under:
  - the teacher's sealing key, so the teacher can edit the guide;
  - for `on-code`, a key from the release code: PBKDF2, 300 000 iterations, 80-bit random codes;
  - for `after-correct`, a key from the right answer's canonical form: PBKDF2, 300 000 iterations. Entering the right answer is what opens the guide.
  Steps under `always` and `after-attempts` are stored in clear, and the dialog says so.
- **Signatures.** Each signed part gets a SHA-256 hash:
  - each locked box (kind and text);
  - each answer's settings, without the student's tries, verdict or pick, and without teacher-only material;
  - Exam mode and its lock.
  Ed25519 signs the canonical JSON (sorted keys) of the list of hashes. The app verifies on every change. It names the changed parts ("changed since the teacher locked it"). Keys made or unlocked in this browser are remembered, so a teacher's app can say "your key".
- **Submit.** A Submit appends `{at, hash}` to the setting `submissions`, where the hash is SHA-256 over the student's answer boxes. A later change shows as "changed after submission".
- **Student version.** It drops:
  - the sealed signing key;
  - the guides' teacher wraps and release codes;
  - `never` guides;
  - steps released into the teacher's copy;
  - tries and submissions.
  The signature never covered these, so it stays valid.
- Everything stored names its function (`kdf`, the iteration count), so the desktop app can add Argon2id and XChaCha20-Poly1305 next to these and read both.

## Consequences

- No engine bytes and no new dependencies.
- AES-GCM with random 96-bit nonces is safe for far more messages than one notebook seals. XChaCha20's 192-bit nonce buys nothing at this scale.
- PBKDF2 is weaker than Argon2id against GPU guessing (ADR-0004). For the teacher password, the 12-character / 4-word rule and 600 000 iterations are the protection. Release codes have 80 random bits, so guessing them is not practical.
- SHA-256 instead of BLAKE3: the same role, and native.
- What the signature promises is stated in the UI. Edits are **detected, not prevented**. A student who replaces the whole `teacher` setting with their own key gets a valid signature by a different key: the banner then shows another fingerprint, without "your key", on the teacher's device. Comparing fingerprints is how a teacher tells the two apart.
- `after-attempts` can't be a secret offline: the steps are in clear in the file. Only the app's rule holds them back.
- Revisit with the desktop app: Argon2id and XChaCha20-Poly1305 in native code (RustCrypto), and a teacher key kept in the app profile instead of the file.
