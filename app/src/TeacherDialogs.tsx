// Teacher tools (SPEC-011 §8.2, §8.4): the dialog that makes a calculation box an answer box,
// and the one that locks or unlocks Exam mode with a password. Each says plainly what the
// protection does and does not do.
import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent, type ReactNode } from "react";
import { passwordProblem, type Answer } from "./answers";
import { POLICIES, sealedPolicy, type Policy } from "./guides";

const FOCUSABLE = 'input:not([disabled]), select:not([disabled]), textarea:not([disabled]), button:not([disabled]), [href], [tabindex]:not([tabindex="-1"])';

/** A modal dialog (WAI-ARIA dialog pattern): the first field takes the focus, Tab stays inside,
 *  Escape cancels, and the focus goes back where it was when the dialog closes. */
export function Modal(props: { title: string; onCancel: () => void; children: ReactNode; onSubmit: () => void }) {
  const form = useRef<HTMLFormElement | null>(null);
  // Where the focus was when the dialog opened (read at the first render, before autoFocus).
  const before = useRef(document.activeElement as HTMLElement | null);
  useEffect(() => {
    const el = form.current;
    if (el && !el.contains(document.activeElement)) {
      (el.querySelector<HTMLElement>("input, select, textarea") ?? el.querySelector<HTMLElement>(FOCUSABLE))?.focus();
    }
    const back = before.current;
    return () => back?.focus?.();
  }, []);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    props.onSubmit();
  };
  const keys = (e: KeyboardEvent<HTMLFormElement>) => {
    if (e.key === "Escape") {
      e.stopPropagation();
      props.onCancel();
    } else if (e.key === "Tab") {
      const all = [...e.currentTarget.querySelectorAll<HTMLElement>(FOCUSABLE)];
      const [first, last] = [all[0], all[all.length - 1]];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last?.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first?.focus();
      }
    }
  };
  return (
    <div className="modal-backdrop" onMouseDown={props.onCancel}>
      <form ref={form} className="modal" role="dialog" aria-modal="true" aria-label={props.title} onMouseDown={(e) => e.stopPropagation()} onSubmit={submit} onKeyDown={keys}>
        <h2>{props.title}</h2>
        {props.children}
      </form>
    </div>
  );
}

export interface GuideSpec {
  steps: string[];
  policy: Policy;
  after?: number;
}

interface SpecBase {
  attempts?: number;
  /** Checked only when the student presses Submit. */
  onSubmit: boolean;
  guide?: GuideSpec;
  /** The teacher password typed here (to seal a guide), when no teacher session is open. */
  password?: string;
}

export type AnswerSpec = SpecBase &
  (
    | { kind: "value"; name: string; expected: string; sig: number }
    | { kind: "expression"; name: string; params: string; units: string; expected: string }
    | { kind: "choice"; options: string[]; correct: number }
  );

const KIND_LABEL = { value: "A value", expression: "A formula", choice: "A choice" } as const;
const POLICY_LABEL: Record<Policy, string> = {
  always: "always",
  "after-attempts": "after some tries",
  "after-correct": "after a correct answer",
  "on-code": "with a release code",
  never: "never (teacher copy only)",
};

/** Makes a box an answer box. `onSave` returns an error to show, a warning to confirm, or null. */
export function AnswerDialog(props: {
  /** A text box can only hold a choice. */
  boxKind: "math" | "text";
  name: string;
  existing?: Answer;
  /** The existing guide's steps, when they can be read (in clear, or with the teacher's key). */
  guideSteps: string[] | null;
  /** Whether a teacher password exists, and whether it is unlocked in this session. */
  teacher: "none" | "locked" | "open";
  onSave: (spec: AnswerSpec, confirmed: boolean) => Promise<{ error?: string; warning?: string } | null>;
  onRemove: () => void;
  onCancel: () => void;
}) {
  const ex = props.existing;
  const [kind, setKind] = useState<AnswerSpec["kind"]>(props.boxKind === "text" ? "choice" : (ex?.kind ?? "value"));
  const [name, setName] = useState(ex && ex.kind !== "choice" ? ex.name : props.name);
  const [expected, setExpected] = useState("");
  const [sig, setSig] = useState(ex?.kind === "value" ? String(ex.sig) : "3");
  const [params, setParams] = useState("x");
  const [units, setUnits] = useState(ex?.kind === "expression" ? ex.units : "");
  const [options, setOptions] = useState(ex?.kind === "choice" ? ex.options.join("\n") : "");
  const [correct, setCorrect] = useState("1");
  const [attempts, setAttempts] = useState(ex?.attempts ? String(ex.attempts) : "");
  const [onSubmit, setOnSubmit] = useState(ex?.feedback === "on-submit");
  const [steps, setSteps] = useState((props.guideSteps ?? []).join("\n\n"));
  const [policy, setPolicy] = useState<Policy>(ex?.guide?.policy ?? "after-attempts");
  const [after, setAfter] = useState(String(ex?.guide?.after ?? 2));
  const [pw, setPw] = useState("");
  const [again, setAgain] = useState("");
  const [note, setNote] = useState<{ error?: string; warning?: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const stepList = steps
    .split(/\n\s*\n/)
    .map((x) => x.trim())
    .filter(Boolean);
  const needsPassword = stepList.length > 0 && sealedPolicy(policy) && props.teacher !== "open";
  const optionList = options
    .split("\n")
    .map((o) => o.trim())
    .filter(Boolean);
  const save = async () => {
    const n = Number(attempts);
    const base: SpecBase = {
      ...(attempts.trim() && n > 0 ? { attempts: Math.round(n) } : {}),
      onSubmit,
      ...(stepList.length ? { guide: { steps: stepList, policy, ...(policy === "after-attempts" ? { after: Math.max(1, Math.round(Number(after) || 1)) } : {}) } } : {}),
      ...(needsPassword ? { password: pw } : {}),
    };
    let spec: AnswerSpec;
    if (kind === "choice") {
      const c = Math.round(Number(correct)) - 1;
      if (optionList.length < 2) return setNote({ error: "Give at least two options, one per line." });
      if (!(c >= 0 && c < optionList.length)) return setNote({ error: `The right option is a number from 1 to ${optionList.length}.` });
      spec = { ...base, kind, options: optionList, correct: c };
    } else if (kind === "expression") {
      if (!name.trim() || !expected.trim() || !params.trim()) return setNote({ error: "Give the function's name, its parameters and the expected formula." });
      spec = { ...base, kind, name: name.trim(), params: params.trim(), units: units.trim(), expected: expected.trim() };
    } else {
      if (!name.trim() || !expected.trim()) return setNote({ error: "Give the name the student defines and the expected value." });
      spec = { ...base, kind, name: name.trim(), expected: expected.trim(), sig: Math.min(12, Math.max(1, Math.round(Number(sig) || 3))) };
    }
    if (needsPassword) {
      if (props.teacher === "none") {
        const weak = passwordProblem(pw);
        if (weak) return setNote({ error: `Teacher password: ${weak}` });
        if (pw !== again) return setNote({ error: "The two teacher passwords differ." });
      } else if (!pw) {
        return setNote({ error: "Type the teacher password to seal the guided answer." });
      }
    }
    setBusy(true);
    const r = await props.onSave(spec, note?.warning !== undefined);
    setBusy(false);
    setNote(r);
  };
  return (
    <Modal title={ex ? "Change the answer" : "Make this an answer box"} onCancel={props.onCancel} onSubmit={() => void save()}>
      {props.boxKind === "math" && (
        <div className="segmented answer-kind" role="group" aria-label="Kind of answer">
          {(["value", "expression", "choice"] as const).map((k) => (
            <button key={k} type="button" className={kind === k ? "on" : ""} onClick={() => { setKind(k); setNote(null); }}>
              {KIND_LABEL[k]}
            </button>
          ))}
        </div>
      )}
      <p className="modal-hint">
        {kind === "value" && <>The student defines the name in this box and presses <b>Check</b>. Any unit of the right kind is accepted.</>}
        {kind === "expression" && <>The student defines the function in this box (<code>f(x) = …</code>). Any formula that is equal to yours is accepted: it is compared at sample points, with units.</>}
        {kind === "choice" && <>The student picks one option under the box and presses <b>Check</b>.</>}
        {ex ? " The answer saved before can't be shown (it is stored only as a hash): give it again to change it." : ""}
      </p>
      {kind !== "choice" && (
        <label>
          {kind === "value" ? "Name the student defines" : "Function the student defines"}
          <input className="answer-name" value={name} onChange={(e) => setName(e.target.value)} spellCheck={false} autoFocus />
        </label>
      )}
      {kind === "value" && (
        <>
          <label>
            Expected value (may use names above)
            <input className="answer-expected" value={expected} placeholder="12.5 kN" onChange={(e) => { setExpected(e.target.value); setNote(null); }} spellCheck={false} />
          </label>
          <label>
            Significant figures
            <input className="answer-sig" type="number" min={1} max={12} value={sig} onChange={(e) => setSig(e.target.value)} />
          </label>
        </>
      )}
      {kind === "expression" && (
        <>
          <div className="modal-row">
            <label>
              Parameters
              <input className="answer-params" value={params} placeholder="x" onChange={(e) => setParams(e.target.value)} spellCheck={false} />
            </label>
            <label>
              Their units (empty: plain numbers)
              <input className="answer-units" value={units} placeholder="m" onChange={(e) => setUnits(e.target.value)} spellCheck={false} />
            </label>
          </div>
          <label>
            Expected formula (may use names above)
            <input className="answer-expected" value={expected} placeholder="(x + 1)²" onChange={(e) => { setExpected(e.target.value); setNote(null); }} spellCheck={false} />
          </label>
        </>
      )}
      {kind === "choice" && (
        <>
          <label>
            Options, one per line
            <textarea className="answer-options" rows={4} value={options} placeholder={"3 m\n4 m\n5 m"} onChange={(e) => setOptions(e.target.value)} autoFocus />
          </label>
          <label>
            The right option (its number)
            <input className="answer-correct" type="number" min={1} max={Math.max(1, optionList.length)} value={correct} onChange={(e) => setCorrect(e.target.value)} />
          </label>
        </>
      )}
      <div className="modal-row">
        <label>
          Tries (empty: no limit)
          <input className="answer-attempts" type="number" min={1} value={attempts} onChange={(e) => setAttempts(e.target.value)} />
        </label>
        <label className="check-row">
          <input className="answer-on-submit" type="checkbox" checked={onSubmit} onChange={(e) => setOnSubmit(e.target.checked)} />
          Check only when the student presses <b>Submit</b>
        </label>
      </div>
      <details className="guide-edit" open={stepList.length > 0}>
        <summary>Guided answer (optional)</summary>
        <label>
          Steps, separated by an empty line (Markdown)
          <textarea className="guide-steps" rows={5} value={steps} placeholder={"Draw the free body diagram.\n\nSum the forces: `F = m·a`."} onChange={(e) => setSteps(e.target.value)} />
        </label>
        <div className="modal-row">
          <label>
            The student can open it
            <select className="guide-policy" value={policy} onChange={(e) => setPolicy(e.target.value as Policy)}>
              {POLICIES.map((p) => (
                <option key={p} value={p}>
                  {POLICY_LABEL[p]}
                </option>
              ))}
            </select>
          </label>
          {policy === "after-attempts" && (
            <label>
              After how many tries
              <input className="guide-after" type="number" min={1} value={after} onChange={(e) => setAfter(e.target.value)} />
            </label>
          )}
        </div>
        <p className="modal-limits">
          {sealedPolicy(policy)
            ? `The steps are sealed (encrypted): they can't be read from the file without the teacher password${policy === "on-code" ? " or the release code, shown after saving" : policy === "after-correct" ? " or the right answer" : ""}.`
            : "The steps are in the file in clear: someone who opens the file with another program can read them. For a secret, choose a correct answer, a release code, or never."}
        </p>
      </details>
      {needsPassword && (
        <div className="modal-row">
          <label>
            {props.teacher === "none" ? "Set a teacher password" : "Teacher password"}
            <input className="teacher-password" type="password" value={pw} onChange={(e) => setPw(e.target.value)} />
          </label>
          {props.teacher === "none" && (
            <label>
              Repeat it
              <input className="teacher-again" type="password" value={again} onChange={(e) => setAgain(e.target.value)} />
            </label>
          )}
        </div>
      )}
      <p className="modal-limits">
        {kind === "choice"
          ? "Which option is right is stored only as a slow hash, but with few options a student can find it by trying each: set a limit on tries."
          : "The answer is not stored in the file, only a slow hash of it, so students can't read it. A script trying values one by one could still find it."}
      </p>
      {note?.error && <p className="modal-error">{note.error}</p>}
      {note?.warning && <p className="modal-warning">{note.warning}</p>}
      <div className="modal-buttons">
        {ex && (
          <button type="button" className="danger" onClick={props.onRemove}>
            Remove answer
          </button>
        )}
        <span className="spacer" />
        <button type="button" onClick={props.onCancel}>
          Cancel
        </button>
        <button type="submit" className="primary" disabled={busy}>
          {busy ? "Saving…" : note?.warning ? "Save anyway" : "Save"}
        </button>
      </div>
    </Modal>
  );
}

/** Sets the Exam-mode lock (`set`) or opens it (`unlock`), or (with `title` and `hint`) asks for
 *  the teacher password. `onDone` returns an error, or null. */
export function PasswordDialog(props: {
  mode: "set" | "unlock";
  title?: string;
  hint?: string;
  submit?: string;
  onDone: (password: string) => Promise<string | null>;
  onCancel: () => void;
}) {
  const [pw, setPw] = useState("");
  const [again, setAgain] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const done = async () => {
    if (props.mode === "set") {
      const weak = passwordProblem(pw);
      if (weak) return setError(weak);
      if (pw !== again) return setError("The two passwords differ.");
    }
    setBusy(true);
    const e = await props.onDone(pw);
    setBusy(false);
    setError(e);
  };
  return (
    <Modal title={props.title ?? (props.mode === "set" ? "Lock Exam mode" : "Unlock Exam mode")} onCancel={props.onCancel} onSubmit={() => void done()}>
      <p className="modal-hint">
        {props.hint ?? (props.mode === "set"
          ? "Students can't turn Exam mode off, or change answer boxes, without this password. There is no way to recover it."
          : "Exam mode was locked by a teacher. The password opens the lock; Exam mode stays on until you turn it off.")}
      </p>
      <label>
        Password
        <input className="lock-password" type="password" value={pw} onChange={(e) => setPw(e.target.value)} autoFocus />
      </label>
      {props.mode === "set" && (
        <>
          <label>
            Repeat it
            <input className="lock-again" type="password" value={again} onChange={(e) => setAgain(e.target.value)} />
          </label>
          <p className="modal-limits">
            The lock is part of the file. The app keeps it, but someone who edits the file with another program can take it out:
            changes are not prevented.
          </p>
        </>
      )}
      {error && <p className="modal-error">{error}</p>}
      <div className="modal-buttons">
        <span className="spacer" />
        <button type="button" onClick={props.onCancel}>
          Cancel
        </button>
        <button type="submit" className="primary" disabled={busy}>
          {busy ? "…" : (props.submit ?? (props.mode === "set" ? "Lock" : "Unlock"))}
        </button>
      </div>
    </Modal>
  );
}

/** A student types the release code a teacher gave out. `onDone` returns an error, or null. */
export function CodeDialog(props: { onDone: (code: string) => Promise<string | null>; onCancel: () => void }) {
  const [code, setCode] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const done = async () => {
    setBusy(true);
    setError(await props.onDone(code));
    setBusy(false);
  };
  return (
    <Modal title="Open the guided answer" onCancel={props.onCancel} onSubmit={() => void done()}>
      <p className="modal-hint">Your teacher gives out a code that opens the guided answer. Dashes and spaces don't matter.</p>
      <label>
        Code
        <input className="release-code" value={code} placeholder="K7QD-9M2X-…" onChange={(e) => setCode(e.target.value)} spellCheck={false} autoFocus />
      </label>
      {error && <p className="modal-error">{error}</p>}
      <div className="modal-buttons">
        <span className="spacer" />
        <button type="button" onClick={props.onCancel}>
          Cancel
        </button>
        <button type="submit" className="primary" disabled={busy || !code.trim()}>
          {busy ? "…" : "Open"}
        </button>
      </div>
    </Modal>
  );
}

/** Information with a Close button (a release code, what signing did). */
export function NoticeDialog(props: { title: string; children: ReactNode; onClose: () => void }) {
  return (
    <Modal title={props.title} onCancel={props.onClose} onSubmit={props.onClose}>
      {props.children}
      <div className="modal-buttons">
        <span className="spacer" />
        <button type="submit" className="primary" autoFocus>
          Close
        </button>
      </div>
    </Modal>
  );
}
