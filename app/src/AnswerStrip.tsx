// Under an answer box (SPEC-011 §8.2, §8.3): what to answer, Check, tries left, the verdict, and
// the guided answer one step at a time when its policy releases it.
import { Markdown } from "./markdown";
import type { Answer } from "./answers";
import { policyText } from "./guides";

export function AnswerStrip(props: {
  answer: Answer;
  note: string | null;
  busy: boolean;
  onCheck: () => void;
  /** A choice: the student picked option `i`. */
  onPick: (i: number) => void;
  /** The guide's steps, when they are open to this reader (null: not released). */
  steps: string[] | null;
  /** The teacher is signed in: all steps show, and the release code can be read. */
  teacher: boolean;
  onNextHint: () => void;
  onEnterCode: () => void;
  onShowCode: () => void;
}) {
  const { answer: a, note, busy, onCheck, onPick, steps, teacher, onNextHint, onEnterCode, onShowCode } = props;
  const left = a.attempts ? Math.max(0, a.attempts - (a.used ?? 0)) : null;
  const tone = note?.startsWith("✓") ? " right" : note?.startsWith("≈") ? " close" : note?.startsWith("✗") ? " wrong" : "";
  const g = a.guide;
  const shown = steps ? (teacher ? steps.length : Math.min(steps.length, g?.revealed ?? 0)) : 0;
  return (
    <div className="answer-strip" data-answer={a.id} data-kind={a.kind}>
      {a.kind === "choice" ? (
        <div className="answer-choices" role="radiogroup" aria-label="Choose one">
          {a.options.map((o, i) => (
            <label key={i} className="answer-choice">
              <input type="radio" name={a.id} checked={a.picked === i} disabled={left === 0} onChange={() => onPick(i)} />
              <span>{o}</span>
            </label>
          ))}
        </div>
      ) : (
        <span className="answer-ask">
          {a.kind === "value" ? (
            <>
              Answer: define <i>{a.name}</i> <span className="answer-sig">({a.sig} significant figures)</span>
            </>
          ) : (
            <>
              Answer: define the function <i>{a.name}</i>
              <span className="answer-sig">
                {" "}
                ({a.params === 1 ? "one parameter" : `${a.params} parameters`}
                {a.units.replace(/[,\s]/g, "") ? `, in ${a.units}` : ""})
              </span>
            </>
          )}
        </span>
      )}
      {a.feedback === "on-submit" ? (
        <span className="answer-later" title="Your teacher chose to check answers when you press Submit">
          checked when you Submit
        </span>
      ) : (
        <button className="answer-check" disabled={busy || left === 0 || (a.kind === "choice" && a.picked === undefined)} onClick={onCheck}>
          {busy ? "Checking…" : "Check"}
        </button>
      )}
      {left !== null && <span className="answer-left">{left === 0 ? "no tries left" : `${left} ${left === 1 ? "try" : "tries"} left`}</span>}
      {note && (
        <span className={`answer-verdict${tone}`} role="status">
          {note}
        </span>
      )}
      {g && (teacher || g.policy !== "never") && (
        <div className="guide">
          <span className="guide-title">
            {policyText(g)}
            {teacher ? " (you see every step)" : ""}
          </span>
          {steps &&
            steps.slice(0, shown).map((s, i) => (
              <div className="guide-step" key={i}>
                <span className="guide-n">{i + 1}</span>
                <Markdown source={s} />
              </div>
            ))}
          {steps && !teacher && shown < steps.length && (
            <button className="guide-next" onClick={onNextHint}>
              {shown === 0 ? "Show the first hint" : "Show the next hint"} ({steps.length - shown} left)
            </button>
          )}
          {!steps && !teacher && g.policy === "on-code" && (
            <button className="guide-code" onClick={onEnterCode}>
              Enter code…
            </button>
          )}
          {teacher && g.policy === "on-code" && (
            <button className="guide-show-code" onClick={onShowCode}>
              Release code…
            </button>
          )}
        </div>
      )}
    </div>
  );
}
