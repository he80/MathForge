# Architecture Decision Records

One file per decision: `NNNN-short-title.md`, copied from [0000-template.md](0000-template.md). The M0 spikes each end with one or more ADRs (see [../plans/M0-spike-plan.md](../plans/M0-spike-plan.md)).

| ADR | Decision | Status |
|-----|----------|--------|
| [0001](0001-license-mit-apache.md) | License first-party code as MIT OR Apache-2.0 | accepted |
| [0002](0002-units-engine.md) | Own units engine; exact conversions; build-time unit database | accepted |
| [0003](0003-pdf-writer.md) | PDF from the Export IR with an own small writer and STIX Two fonts, not embedded Typst (for now) | accepted |
| [0004](0004-answer-commitments-webcrypto.md) | Answer commitments and the Exam lock use PBKDF2-SHA-256 from WebCrypto, not Argon2id (for now) | accepted |
| [0005](0005-symbolic-units-as-base-symbols.md) | Symbolic algebra with units: base units become positive symbols (`⟨m⟩`), not stripped | accepted |
| [0006](0006-sealing-and-signing-webcrypto.md) | Guides sealed with AES-256-GCM, pages signed with Ed25519, keys from PBKDF2: all from WebCrypto (for now) | accepted |
| [0007](0007-geometry-in-the-app-with-a-drawing-cache.md) | Figures and proofs are built in the app (TypeScript); the file keeps measure values and a drawing for the CLI and the exporters | accepted |
| [0008](0008-desktop-shell-tauri-updater.md) | The desktop app is a thin Tauri 2 shell around the same page; NSIS/MSI installers and signed updates from GitHub Releases | accepted |
