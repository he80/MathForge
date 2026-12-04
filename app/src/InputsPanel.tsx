// The Inputs panel (BLUEPRINT §2.3 R1): every plain input of the page (`L = 2.5 m`) as a field
// with a slider, for the what-if questions engineers use spreadsheets for. Changing a value
// edits that line of the calculation, so everything that depends on it updates as usual.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { decimalsOf, formatNumber, sliderRange, type Input } from "./whatIf";

type Range = ReturnType<typeof sliderRange>;

function InputRow(props: { input: Input; range: Range; onSet: (text: string) => void; onShow: () => void }) {
  const { input: i, range: r, onSet, onShow } = props;
  const [editing, setEditing] = useState<string | null>(null);
  const field = useRef<HTMLInputElement>(null);
  const shown = editing ?? formatNumber(i.number.value, i.number.decimals, false, i.number.exp);
  const set = (v: number, decimals: number) => {
    if (Number.isFinite(v)) onSet(formatNumber(v, decimals, false, i.number.exp));
  };
  const step = (dir: number, big: boolean) => {
    const s = r.step * (big ? 10 : 1);
    setEditing(null);
    set(Math.round(i.number.value / s + dir) * s, Math.max(i.number.decimals, decimalsOf(s)));
  };
  const latest = useRef(step);
  latest.current = step;
  // Ctrl+wheel (or a trackpad pinch) over the value scrubs it; a native listener, because the
  // page would zoom otherwise.
  useEffect(() => {
    const el = field.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      latest.current(e.deltaY < 0 ? 1 : -1, false);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);
  return (
    <li data-input={i.name}>
      <button className="input-name" title="Show this line" onClick={onShow}>
        {i.name}
      </button>
      <input
        ref={field}
        className="input-value"
        value={shown}
        inputMode="decimal"
        aria-label={`Value of ${i.name}`}
        title="Type a value; ↑/↓ steps it (Shift: 10 steps), Ctrl+wheel scrubs"
        spellCheck={false}
        onBlur={() => setEditing(null)}
        onChange={(e) => {
          setEditing(e.target.value);
          const v = Number(e.target.value.replace("−", "-"));
          if (e.target.value.trim() !== "" && Number.isFinite(v)) onSet(e.target.value.trim());
        }}
        onKeyDown={(e: KeyboardEvent<HTMLInputElement>) => {
          if (e.key === "ArrowUp" || e.key === "ArrowDown") {
            e.preventDefault();
            step(e.key === "ArrowUp" ? 1 : -1, e.shiftKey);
          }
        }}
      />
      <span className="input-unit">{i.unit}</span>
      <input
        className="input-slider"
        type="range"
        min={r.min}
        max={r.max}
        step={r.step}
        value={i.number.value}
        aria-label={`Slider for ${i.name}`}
        onChange={(e) => {
          setEditing(null);
          set(Number(e.target.value), Math.max(i.number.decimals, decimalsOf(r.step)));
        }}
      />
    </li>
  );
}

export function InputsPanel(props: {
  inputs: Input[];
  onSet: (input: Input, text: string) => void;
  onShow: (input: Input) => void;
  onClose: () => void;
}) {
  const { inputs, onSet, onShow, onClose } = props;
  // A slider keeps the range it had when it was first shown, so dragging it does not move it;
  // a value typed outside the range gives it a new one.
  const ranges = useRef(new Map<string, Range>());
  for (const i of inputs) {
    const r = ranges.current.get(i.name);
    if (!r || i.number.value < r.min || i.number.value > r.max) ranges.current.set(i.name, sliderRange(i.number.value));
  }
  return (
    <aside className="inputs-panel" aria-label="Inputs">
      <div className="inputs-head">
        <b>Inputs</b>
        <span className="inputs-hint">change a value; every result that uses it follows</span>
        <button className="inputs-close" title="Close the panel" onClick={onClose}>
          ×
        </button>
      </div>
      {inputs.length === 0 ? (
        <p className="inputs-empty">
          No inputs yet: a line such as <code>L = 2.5 m</code> is one.
        </p>
      ) : (
        <ul>
          {inputs.map((i) => (
            <InputRow
              key={i.key}
              input={i}
              range={ranges.current.get(i.name)!}
              onSet={(text) => onSet(i, text)}
              onShow={() => onShow(i)}
            />
          ))}
        </ul>
      )}
    </aside>
  );
}
