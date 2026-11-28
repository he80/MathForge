// App shell placeholder. The notebook UI (pages, math editor, ink, plots) is built in M1–M3;
// the engine (lemma-wasm) will run in a Web Worker (BLUEPRINT §1.2).

export function App() {
  return (
    <main style={{ fontFamily: "system-ui, sans-serif", maxWidth: 640, margin: "4rem auto", lineHeight: 1.5 }}>
      <h1>Lemma</h1>
      <p>Math notebook &amp; unit-aware solver — pre-alpha.</p>
      <p>
        Nothing to use yet. See <code>docs/BLUEPRINT.md</code> for the plan and{" "}
        <code>docs/plans/M0-spike-plan.md</code> for what is being built first.
      </p>
    </main>
  );
}
