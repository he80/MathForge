// Teacher tools (SPEC-011 §8.2, §8.4): the dialog that makes a calculation box an answer box,
// and the one that locks or unlocks Exam mode with a password. Each says plainly what the
// protection does and does not do.
import { useState, type FormEvent, type ReactNode } from "react";
import { passwordProblem } from "./answers";

function Modal(props: { title: string; onCancel: () => void; children: ReactNode; onSubmit: () => void }) {
  const submit = (e: FormEvent) => {
    e.preventDefault();
    props.onSubmit();
  };
  return (
    <div className="modal-backdrop" onMouseDown={props.onCancel}>
      <form className="modal" role="dialog" aria-label={props.title} onMouseDown={(e) => e.stopPropagation()} onSubmit={submit} onKeyDown={(e) => e.key === "Escape" && props.onCancel()}>
        <h2>{props.title}</h2>
        {props.children}
      </form>
    </div>
  );
}

export interface AnswerSpec {
  name: string;
  expected: string;
  sig: number;
  attempts?: number;
}

/** Makes a box an answer box. `onSave` returns an error to show, a warning to confirm, or null. */
export function AnswerDialog(props: {
  name: string;
  existing: boolean;
  onSave: (spec: AnswerSpec, confirmed: boolean) => Promise<{ error?: string; warning?: string } | null>;
  onRemove: () => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(props.name);
  const [expected, setExpected] = useState("");
  const [sig, setSig] = useState("3");
  const [attempts, setAttempts] = useState("");
  const [note, setNote] = useState<{ error?: string; warning?: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const save = async () => {
    const n = Number(attempts);
    const spec: AnswerSpec = { name: name.trim(), expected: expected.trim(), sig: Math.min(12, Math.max(1, Math.round(Number(sig) || 3))), ...(attempts.trim() && n > 0 ? { attempts: Math.round(n) } : {}) };
    if (!spec.name || !spec.expected) {
      setNote({ error: "Give the name the student defines and the expected value." });
      return;
    }
    setBusy(true);
    const r = await props.onSave(spec, note?.warning !== undefined);
    setBusy(false);
    setNote(r);
  };
  return (
    <Modal title={props.existing ? "Change the answer" : "Make this an answer box"} onCancel={props.onCancel} onSubmit={() => void save()}>
      <p className="modal-hint">
        The student defines the name in this box and presses <b>Check</b>. Any unit of the right kind is accepted.
        {props.existing ? " The answer saved before can't be shown (it is stored only as a hash): type it again to change it." : ""}
      </p>
      <label>
        Name the student defines
        <input className="answer-name" value={name} onChange={(e) => setName(e.target.value)} spellCheck={false} autoFocus />
      </label>
      <label>
        Expected value (may use names above)
        <input className="answer-expected" value={expected} placeholder="12.5 kN" onChange={(e) => { setExpected(e.target.value); setNote(null); }} spellCheck={false} />
      </label>
      <div className="modal-row">
        <label>
          Significant figures
          <input className="answer-sig" type="number" min={1} max={12} value={sig} onChange={(e) => setSig(e.target.value)} />
        </label>
        <label>
          Tries (empty: no limit)
          <input className="answer-attempts" type="number" min={1} value={attempts} onChange={(e) => setAttempts(e.target.value)} />
        </label>
      </div>
      <p className="modal-limits">
        The answer is not stored in the file, only a slow hash of it, so students can't read it. A script trying values one by one
        could still find it.
      </p>
      {note?.error && <p className="modal-error">{note.error}</p>}
      {note?.warning && <p className="modal-warning">{note.warning}</p>}
      <div className="modal-buttons">
        {props.existing && (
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

/** Sets the Exam-mode lock (`set`) or opens it (`unlock`). `onDone` returns an error, or null. */
export function PasswordDialog(props: { mode: "set" | "unlock"; onDone: (password: string) => Promise<string | null>; onCancel: () => void }) {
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
    <Modal title={props.mode === "set" ? "Lock Exam mode" : "Unlock Exam mode"} onCancel={props.onCancel} onSubmit={() => void done()}>
      <p className="modal-hint">
        {props.mode === "set"
          ? "Students can't turn Exam mode off, or change answer boxes, without this password. There is no way to recover it."
          : "Exam mode was locked by a teacher. The password opens the lock; Exam mode stays on until you turn it off."}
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
          {busy ? "…" : props.mode === "set" ? "Lock" : "Unlock"}
        </button>
      </div>
    </Modal>
  );
}
