// Handwriting on the page (SPEC-001 §2.5): the strokes drawn over the page, and, while a pen
// tool is on, the surface that takes them. A stylus's pressure is kept; a hand resting on the
// screen while a stylus writes is ignored.
import { useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { HIGHLIGHTER_OPACITY, drawnWidth, pathOf, strokeNear, type InkStroke, type InkTool } from "./ink";

export type InkMode = InkTool | "eraser";

/** Strokes as SVG paths (the page, print). */
export function InkPaths(props: { strokes: InkStroke[]; fading?: Set<string> }) {
  return (
    <>
      {props.strokes.map((s) => (
        <path
          key={s.id}
          className={`ink-stroke ${s.tool}${props.fading?.has(s.id) ? " erasing" : ""}`}
          d={pathOf(s.pts)}
          stroke={s.color}
          strokeWidth={drawnWidth(s)}
          strokeOpacity={s.tool === "highlighter" ? HIGHLIGHTER_OPACITY : undefined}
        />
      ))}
    </>
  );
}

export function InkLayer(props: {
  strokes: InkStroke[];
  /** The tool in use; null: the ink is only shown, and clicks go to the page. */
  mode: InkMode | null;
  color: string;
  width: number;
  onAdd: (s: Omit<InkStroke, "id">) => void;
  onErase: (ids: string[]) => void;
}) {
  const { strokes, mode, color, width, onAdd, onErase } = props;
  // The stroke being drawn (or the strokes being erased): kept in refs, as pointer events can
  // come faster than renders; the state only draws them.
  const [live, setLiveState] = useState<{ pts: [number, number][]; pressure: number[] } | null>(null);
  const liveRef = useRef<{ pts: [number, number][]; pressure: number[] } | null>(null);
  const setLive = (l: { pts: [number, number][]; pressure: number[] } | null) => {
    liveRef.current = l;
    setLiveState(l);
  };
  const [erasing, setErasingState] = useState<Set<string>>(new Set());
  const erasingRef = useRef<Set<string>>(new Set());
  const setErasing = (e: Set<string>) => {
    erasingRef.current = e;
    setErasingState(e);
  };
  const pointer = useRef<number | null>(null);
  const eraserAt = useRef<[number, number] | null>(null);
  const lastPen = useRef(0);
  const svg = useRef<SVGSVGElement>(null);

  const at = (e: { clientX: number; clientY: number }): [number, number] => {
    const r = svg.current!.getBoundingClientRect();
    return [Math.round((e.clientX - r.left) * 100) / 100, Math.round((e.clientY - r.top) * 100) / 100];
  };
  // Palm rejection: while a stylus is in use, touches are a resting hand.
  const ignored = (e: ReactPointerEvent) => e.pointerType === "touch" && Date.now() - lastPen.current < 1500;

  const down = (e: ReactPointerEvent<SVGSVGElement>) => {
    if (!mode || e.button > 0 || ignored(e) || pointer.current !== null) return;
    if (e.pointerType === "pen") lastPen.current = Date.now();
    e.preventDefault();
    pointer.current = e.pointerId;
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      /* synthetic events have no pointer */
    }
    const p = at(e);
    eraserAt.current = p;
    if (mode === "eraser") setErasing(new Set(strokes.filter((s) => strokeNear(s, p, 6)).map((s) => s.id)));
    else setLive({ pts: [p], pressure: [e.pointerType === "pen" ? e.pressure : 0.5] });
  };

  const move = (e: ReactPointerEvent<SVGSVGElement>) => {
    if (e.pointerId !== pointer.current) return;
    if (e.pointerType === "pen") lastPen.current = Date.now();
    const events = typeof e.nativeEvent.getCoalescedEvents === "function" ? e.nativeEvent.getCoalescedEvents() : [];
    const all = events.length ? events : [e.nativeEvent];
    if (mode === "eraser") {
      // Every few px along the way, so a quick swipe doesn't jump over a stroke.
      const along: [number, number][] = [];
      for (const x of all) {
        const p = at(x);
        const from = eraserAt.current ?? p;
        const n = Math.max(1, Math.ceil(Math.hypot(p[0] - from[0], p[1] - from[1]) / 3));
        for (let i = 1; i <= n; i++) along.push([from[0] + ((p[0] - from[0]) * i) / n, from[1] + ((p[1] - from[1]) * i) / n]);
        eraserAt.current = p;
      }
      const now = erasingRef.current;
      const hit = strokes.filter((s) => !now.has(s.id) && along.some((q) => strokeNear(s, q, 6)));
      if (hit.length) setErasing(new Set([...now, ...hit.map((s) => s.id)]));
      return;
    }
    const l = liveRef.current;
    if (!l) return;
    const pts = [...l.pts];
    const pressure = [...l.pressure];
    for (const x of all) {
      const p = at(x);
      const last = pts[pts.length - 1]!;
      if (Math.hypot(p[0] - last[0], p[1] - last[1]) < 0.75) continue; // the same point again
      pts.push(p);
      pressure.push(x.pointerType === "pen" ? x.pressure : 0.5);
    }
    setLive({ pts, pressure });
  };

  const up = (e: ReactPointerEvent<SVGSVGElement>) => {
    if (e.pointerId !== pointer.current) return;
    pointer.current = null;
    if (mode === "eraser") {
      if (erasingRef.current.size) onErase([...erasingRef.current]);
      setErasing(new Set());
      return;
    }
    const live = liveRef.current;
    if (live && mode) {
      const pen = e.pointerType === "pen" && live.pressure.some((x) => x !== 0.5);
      onAdd({ tool: mode, color, width, pts: live.pts, ...(pen ? { pressure: live.pressure.map((x) => Math.round(x * 1000) / 1000) } : {}) });
    }
    setLive(null);
  };

  const n = strokes.length;
  return (
    <svg
      ref={svg}
      className={`ink-layer${mode ? ` inking ink-${mode}` : ""}`}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={up}
      role={n ? "img" : undefined}
      aria-label={n ? `Handwriting: ${n} stroke${n === 1 ? "" : "s"}` : undefined}
      aria-hidden={n ? undefined : true}
    >
      <InkPaths strokes={strokes} fading={erasing} />
      {live && mode && mode !== "eraser" && (
        <path
          className={`ink-stroke ${mode}`}
          d={pathOf(live.pts)}
          stroke={color}
          strokeWidth={drawnWidth({ id: "", tool: mode, color, width, pts: live.pts })}
          strokeOpacity={mode === "highlighter" ? HIGHLIGHTER_OPACITY : undefined}
        />
      )}
    </svg>
  );
}
