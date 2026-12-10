# ADR-0004: Answer commitments and the Exam lock use PBKDF2-SHA-256 from WebCrypto (for now)

- **Status:** accepted
- **Date:** 2026-12-10
- **Deciders:** ARCH
- **Related:** BLUEPRINT D25, G8, G10; SPEC-011 §8.4; TODO stage 33

## Context

SPEC-011 §8.4 protects answer boxes with salted slow-hash commitments: the app can check a student's value offline, but the answer is not readable from the file. The same section names Argon2id for the slow hash, XChaCha20-Poly1305 for sealed content and Ed25519 for signatures.

The first teacher tools run in the playground: answer boxes with auto-check, and Exam mode locked with a password. Argon2id is not in the browser. Compiled into the engine, it would cost engine size (ADR-0002's budget is 600 KB), and running it on the main thread for ~50 ms per guess would need tuning per device. The browser's WebCrypto already has PBKDF2-SHA-256: it is native, fast to call, the same on every browser, and adds no code.

## Decision

- A commitment is `PBKDF2-SHA-256(canonical form, 16-byte random salt, 300 000 iterations)`, about 50 ms per guess on a laptop. The canonical form comes from the engine (`answer_probe`): the value in coherent SI rounded to the answer's significant figures, with the dimension's exponents (`125e2|1,1,-2,0,0,0,0,0`). A second commitment at one significant figure fewer gives "≈ check your rounding". The dimension's name is stored in clear, so a wrong kind of quantity is reported precisely, as SPEC-011 asks.
- The Exam lock stores `PBKDF2-SHA-256(password, salt, 600 000 iterations)` as a verifier (OWASP's figure for this function). Passwords need 12 characters or 4 words.
- Each saved object names its function (`"kdf": "pbkdf2-sha256"`) and iteration count, so a later version can add Argon2id next to it and read both.

## Consequences

- No engine bytes and no new dependencies for the playground.
- PBKDF2 is cheaper to attack on GPUs than Argon2id, which is memory-hard. For answers this changes little: the answer space is small anyway (a few thousand values at 3 significant figures for a known dimension), and the dialog says that a script trying values could find an answer. For the lock password, the iteration count and the length rule are the protection.
- The lock is a setting in an open file: it stops a student from turning Exam mode off in the app, not from editing the file elsewhere. Detecting such edits needs the Ed25519 signatures of SPEC-011 §8.4, which are not built yet. The lock dialog says so.
- Revisit when the desktop app ships (Argon2id in native code, sealed guided answers with XChaCha20-Poly1305, and signatures).
