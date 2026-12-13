// A two-column proof (SPEC-011 §5–§7): Given, Prove, statements with reasons from the theorem
// library, checked against the figure when the student asks (or as they write, if the teacher
// chose that). Exam mode and Engineer mode check nothing.
import { useMemo, useState } from "react";
import type { Figure } from "./geometry/figure";
import { THEOREMS, checkProof, paragraphOf, reasonText, type Check, type Proof, type ProofCheck, type Reason, type Step, typedSymbols } from "./geometry/proof";

const BADGE: Record<Check["badge"], { mark: string; text: string }> = {
  ok: { mark: "✓", text: "checks out" },
  unknown: { mark: "?", text: "can't be checked" },
  bad: { mark: "✗", text: "needs another look" },
};

let counter = 0;
const newId = (prefix: string, taken: string[]) => {
  let id = "";
  do id = `${prefix}${++counter}`;
  while (taken.includes(id));
  return id;
};

function reasonValue(r: Reason): string {
  if (!r) return "";
  if ("given" in r) return `given:${r.given}`;
  if ("theorem" in r) return `theorem:${r.theorem}`;
  if ("step" in r) return `step:${r.step}`;
  return "text";
}

function reasonFrom(v: string, old: Reason): Reason {
  if (!v) return null;
  if (v === "text") return { text: old && "text" in old ? old.text : "" };
  const [k, id] = [v.slice(0, v.indexOf(":")), v.slice(v.indexOf(":") + 1)];
  return k === "given" ? { given: id } : k === "theorem" ? { theorem: id } : { step: id };
}

const CATEGORIES = [...new Set(THEOREMS.map((t) => t.category))];

/** The proof as it prints and exports: a numbered two-column table, or the paragraph. */

/** The new value of a proof cell, with a shortcut just typed turned into its symbol (the caret
 *  follows). */
function typed(e: { target: HTMLInputElement }): string {
  const el = e.target;
  const v = el.value;
  const at = el.selectionStart ?? v.length;
  const before = typedSymbols(v.slice(0, at));
  if (before === v.slice(0, at)) return v;
  requestAnimationFrame(() => el.setSelectionRange(before.length, before.length));
  return before + v.slice(at);
}

export function ProofTable({ proof, check }: { proof: Proof; check?: ProofCheck | null }) {
  return (
    <div className="proof-static">
      {proof.given.length > 0 && (
        <p>
          <b>Given:</b> {proof.given.map((g) => g.text).join("; ")}
        </p>
      )}
      {proof.prove && (
        <p>
          <b>Prove:</b> {proof.prove}
        </p>
      )}
      {proof.layout === "paragraph" ? (
        <p className="proof-paragraph">{paragraphOf(proof, check ?? undefined)}</p>
      ) : (
        <table className="proof-table">
          <thead>
            <tr>
              <th scope="col">#</th>
              <th scope="col">Statement</th>
              <th scope="col">Reason</th>
            </tr>
          </thead>
          <tbody>
            {proof.steps.map((s, i) => (
              <tr key={s.id}>
                <td>{i + 1}</td>
                <td>{s.statement}</td>
                <td>{reasonText(proof, s.reason)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

export function ProofBox(props: {
  proof: Proof;
  /** The figure the statements are about, if any. */
  figure: Figure | null;
  /** Figures on the page, for the "about" choice. */
  figures: { id: string; label: string }[];
  /** The figure used when the proof names none (the nearest above). */
  defaultFigure: string | null;
  /** Student mode, not Exam mode: checking is available. */
  checking: boolean;
  readOnly: boolean;
  onChange: (p: Proof) => void;
  /** Feedback level 3: show these objects on the figure (null clears). */
  onHighlight: (ids: string[] | null) => void;
}) {
  const { proof: p, figure, figures, defaultFigure, checking, readOnly, onChange, onHighlight } = props;
  const live = checking && p.validation === "live";
  const [checkedFor, setCheckedFor] = useState<string | null>(null);
  const [open, setOpen] = useState<Record<string, number>>({});
  const key = JSON.stringify([p, figure]);
  const result = useMemo(() => (checking && (live || checkedFor === key) ? checkProof(p, figure) : null), [checking, live, checkedFor, key, p, figure]);
  const ids = [...p.given.map((g) => g.id), ...p.steps.map((s) => s.id)];
  const set = (patch: Partial<Proof>) => onChange({ ...p, ...patch });
  const setStep = (i: number, patch: Partial<Step>) => set({ steps: p.steps.map((s, k) => (k === i ? { ...s, ...patch } : s)) });
  const moveStep = (i: number, d: number) => {
    const steps = [...p.steps];
    const [s] = steps.splice(i, 1);
    steps.splice(i + d, 0, s!);
    set({ steps });
  };

  return (
    <div className="proof-box">
      <div className="proof-head">
        <label>
          About{" "}
          <select
            className="proof-diagram"
            value={p.diagram ?? ""}
            disabled={readOnly}
            onChange={(e) => set({ diagram: e.target.value || null })}
          >
            <option value="">{defaultFigure ? `${figures.find((x) => x.id === defaultFigure)?.label ?? "the figure"} (nearest above)` : "no figure"}</option>
            {figures.map((x) => (
              <option key={x.id} value={x.id}>
                {x.label}
              </option>
            ))}
          </select>
        </label>
        <span className="proof-layout" role="group" aria-label="Layout">
          <button className={p.layout === "two-column" ? "on" : ""} aria-pressed={p.layout === "two-column"} disabled={readOnly} onClick={() => set({ layout: "two-column" })}>
            Two-column
          </button>
          <button className={p.layout === "paragraph" ? "on" : ""} aria-pressed={p.layout === "paragraph"} disabled={readOnly} onClick={() => set({ layout: "paragraph" })}>
            Paragraph
          </button>
        </span>
        {checking && !live && (
          <button className="proof-check" onClick={() => setCheckedFor(key)} title="Check each step against the figure and the theorems">
            Check
          </button>
        )}
      </div>

      <div className="proof-given">
        <b>Given</b>
        {p.given.map((g, i) => (
          <div className="proof-row" key={g.id}>
            <span className="proof-num">{i + 1}.</span>
            <input
              className="proof-cell given-cell"
              aria-label={`Given ${i + 1}`}
              value={g.text}
              readOnly={readOnly}
              placeholder="e.g. M is the midpoint of AB"
              onChange={(e) => set({ given: p.given.map((x) => (x.id === g.id ? { ...x, text: typed(e) } : x)) })}
            />
            {!readOnly && (
              <button className="ghost" aria-label={`Remove Given ${i + 1}`} onClick={() => set({ given: p.given.filter((x) => x.id !== g.id) })}>
                ×
              </button>
            )}
          </div>
        ))}
        {!readOnly && (
          <button className="ghost add-given" onClick={() => set({ given: [...p.given, { id: newId("gv", ids), text: "" }] })}>
            + Given
          </button>
        )}
      </div>
      <div className="proof-prove">
        <b>Prove</b>
        <input className="proof-cell prove-cell" aria-label="Prove" value={p.prove} readOnly={readOnly} placeholder="e.g. △AMC ≅ △BMC" onChange={(e) => set({ prove: typed(e) })} />
      </div>

      {p.layout === "paragraph" && <p className="proof-paragraph">{paragraphOf(p, result ?? undefined) || "Add steps in the two-column layout; the paragraph is written from them."}</p>}
      <table className="proof-table" hidden={p.layout === "paragraph"}>
        <thead>
          <tr>
            <th scope="col">#</th>
            <th scope="col">Statement</th>
            <th scope="col">Reason</th>
            {result && <th scope="col">Check</th>}
            {!readOnly && <th scope="col" className="sr-only">Edit</th>}
          </tr>
        </thead>
        <tbody>
          {p.steps.map((s, i) => {
            const c = result?.steps[i];
            const level = open[s.id] ?? 0;
            return (
              <tr key={s.id} className={c ? `step-${c.badge}` : ""}>
                <td className="proof-num">{i + 1}</td>
                <td>
                  <input
                    className="proof-cell step-cell"
                    aria-label={`Statement ${i + 1}`}
                    value={s.statement}
                    readOnly={readOnly}
                    placeholder="AB ≅ CD"
                    onChange={(e) => setStep(i, { statement: typed(e) })}
                  />
                </td>
                <td>
                  <select className="proof-reason" aria-label={`Reason ${i + 1}`} value={reasonValue(s.reason)} disabled={readOnly} onChange={(e) => setStep(i, { reason: reasonFrom(e.target.value, s.reason) })}>
                    <option value="">Choose a reason…</option>
                    {p.given.length > 0 && (
                      <optgroup label="Given">
                        {p.given.map((g, k) => (
                          <option key={g.id} value={`given:${g.id}`}>
                            Given {k + 1}{g.text ? `: ${g.text}` : ""}
                          </option>
                        ))}
                      </optgroup>
                    )}
                    {CATEGORIES.map((cat) => (
                      <optgroup key={cat} label={cat}>
                        {THEOREMS.filter((t) => t.category === cat).map((t) => (
                          <option key={t.id} value={`theorem:${t.id}`} title={t.says}>
                            {t.name}
                          </option>
                        ))}
                      </optgroup>
                    ))}
                    {i > 0 && (
                      <optgroup label="Restate">
                        {p.steps.slice(0, i).map((x, k) => (
                          <option key={x.id} value={`step:${x.id}`}>
                            From step {k + 1}
                          </option>
                        ))}
                      </optgroup>
                    )}
                    <option value="text">In my own words…</option>
                  </select>
                  {s.reason && "text" in s.reason && (
                    <input className="proof-cell reason-text" aria-label={`Reason ${i + 1} in words`} value={s.reason.text} readOnly={readOnly} onChange={(e) => setStep(i, { reason: { text: e.target.value } })} />
                  )}
                </td>
                {result && (
                  <td className="proof-badge-cell">
                    {c && (
                      <>
                        <button
                          className={`proof-badge ${c.badge}`}
                          aria-label={`Step ${i + 1} ${BADGE[c.badge].text}`}
                          title={c.badge === "ok" ? `Uses ${c.uses.join(", ") || "nothing earlier"}` : "Show what's wrong"}
                          onClick={() => setOpen({ ...open, [s.id]: level ? 0 : 1 })}
                        >
                          {BADGE[c.badge].mark}
                        </button>
                        {c.badge === "ok" && c.uses.length > 0 && <span className="proof-uses">uses {c.uses.join(", ")}</span>}
                        {level > 0 && c.badge !== "ok" && (
                          <div className="proof-feedback" role="status">
                            {c.message}
                            {level === 1 && (c.hint || c.objects.length > 0) && (
                              <button className="ghost" onClick={() => setOpen({ ...open, [s.id]: 2 })}>
                                Why?
                              </button>
                            )}
                            {level >= 2 && c.hint && <div className="proof-hint">{c.hint}</div>}
                            {level === 2 && c.objects.length > 0 && (
                              <button
                                className="ghost"
                                onClick={() => {
                                  setOpen({ ...open, [s.id]: 3 });
                                  onHighlight(c.objects);
                                }}
                              >
                                Show me
                              </button>
                            )}
                          </div>
                        )}
                      </>
                    )}
                  </td>
                )}
                {!readOnly && (
                  <td className="proof-edit">
                    <button className="ghost" aria-label={`Move step ${i + 1} up`} disabled={i === 0} onClick={() => moveStep(i, -1)}>
                      ↑
                    </button>
                    <button className="ghost" aria-label={`Move step ${i + 1} down`} disabled={i === p.steps.length - 1} onClick={() => moveStep(i, 1)}>
                      ↓
                    </button>
                    <button
                      className="ghost"
                      aria-label={`Remove step ${i + 1}`}
                      onClick={() => {
                        set({ steps: p.steps.filter((x) => x.id !== s.id) });
                        onHighlight(null);
                      }}
                    >
                      ×
                    </button>
                  </td>
                )}
              </tr>
            );
          })}
        </tbody>
      </table>
      {!readOnly && p.layout === "two-column" && (
        <button className="ghost add-step" onClick={() => set({ steps: [...p.steps, { id: newId("st", ids), statement: "", reason: null }] })}>
          + Step
        </button>
      )}
      {result && result.status && <div className={`proof-status${result.complete ? " complete" : ""}`} role="status">{result.complete ? "✓ " : ""}{result.status}</div>}
      {!figure && <div className="proof-status">Add a figure above (+ Figure) so the steps can be checked against it.</div>}
    </div>
  );
}
