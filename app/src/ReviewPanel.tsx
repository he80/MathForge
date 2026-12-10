// The review queue (BLUEPRINT §1.6): every box an AI client wrote and nobody reviewed yet, in
// reading order, with what it changed. Accept keeps it; Reject removes a box the AI added, or
// puts back the text it replaced.

export interface Draft {
  id: string;
  label: string;
  client: string;
  text: string;
  /** The text before the AI's edit; absent for a box it added. */
  previous?: string;
}

const firstLine = (s: string) => {
  const line = s.split("\n").find((l) => l.trim() !== "") ?? "";
  return line.length > 60 ? `${line.slice(0, 59)}…` : line;
};

export function ReviewPanel(props: {
  drafts: Draft[];
  linked: boolean;
  onShow: (id: string) => void;
  onAccept: (id: string) => void;
  onReject: (id: string) => void;
  onAcceptAll: () => void;
  onClose: () => void;
}) {
  const { drafts, linked, onShow, onAccept, onReject, onAcceptAll, onClose } = props;
  return (
    <aside className="inputs-panel review-panel" aria-label="AI drafts to review">
      <div className="inputs-head">
        <b>Review</b>
        <span className="inputs-hint">what an AI assistant wrote; nothing is final until you accept it</span>
        <button className="inputs-close" title="Close the panel" onClick={onClose}>
          ×
        </button>
      </div>
      {drafts.length === 0 ? (
        <p className="inputs-empty">
          Nothing to review.{" "}
          {linked
            ? "The AI client is connected: what it writes appears here."
            : "Connect an AI client with File ▾ Connect AI client…"}
        </p>
      ) : (
        <>
          <ul>
            {drafts.map((d) => (
              <li key={d.id} className="draft" data-draft={d.id}>
                <button className="draft-label" title="Show this box" onClick={() => onShow(d.id)}>
                  {d.label} <span className="draft-kind">{d.previous === undefined ? "added" : "changed"} by {d.client}</span>
                </button>
                {d.previous !== undefined && <code className="draft-old" title="Before">{firstLine(d.previous) || "(empty)"}</code>}
                <code className="draft-new" title={d.previous === undefined ? "Added" : "After"}>
                  {firstLine(d.text) || "(empty)"}
                </code>
                <span className="draft-actions">
                  <button className="ai-accept" onClick={() => onAccept(d.id)}>
                    Accept
                  </button>
                  <button
                    className="ai-reject"
                    title={d.previous === undefined ? "Remove the box" : "Put back the text it replaced"}
                    onClick={() => onReject(d.id)}
                  >
                    Reject
                  </button>
                </span>
              </li>
            ))}
          </ul>
          {drafts.length > 1 && (
            <button className="accept-all" onClick={onAcceptAll}>
              Accept all {drafts.length}
            </button>
          )}
        </>
      )}
    </aside>
  );
}
