# Desktop shell (Tauri 2)

Placeholder. The Windows/macOS shell arrives with **spike S1** (ink latency in WebView2) — see [docs/plans/M0-spike-plan.md](../../docs/plans/M0-spike-plan.md).

It will host the `app/` UI in WebView2 and provide native services: file system and autosave, the symbolic sidecar, HWR inference (ONNX Runtime + DirectML), export, the named-pipe endpoint for `lemma mcp --attach`, and the optional low-latency ink overlay (BLUEPRINT §1.2).
