// MathForge Playground: a page of movable boxes (OneNote-style). Calculation boxes run the real
// engine live, with results inline; text boxes take Markdown. Calculation boxes are read top to
// bottom, then left to right (SPEC-001 §3), so a box can use names defined above or to its left.
// This is a preview of the calculation engine, not the notebook app (BLUEPRINT §3, M1–M3).
import { useCallback, useDeferredValue, useEffect, useMemo, useRef, useState, type PointerEvent, type ReactNode, type SetStateAction } from "react";
import {
  computePlot,
  diagnosticCatalog,
  answerFunctionProbe,
  answerProbe,
  engineVersion,
  evaluateSheet,
  loadEngine,
  plotRange,
  type LineResult,
  type Mode,
  type PlotResult,
  type PlotSpec,
  type PrettyNode,
  type UnitSystem,
} from "./engine";
import { EXAMPLES, type BoxKind, type BoxSeed } from "./examples";
import {
  LU_PER_PX,
  ROW_TOLERANCE_LU,
  freshCarry,
  openLemma,
  saveLemma,
  ulid,
  type Carry,
  type PageBox,
  type PageStyle,
} from "./lemmaFile";
import { Markdown } from "./markdown";
import { InkLayer, type InkMode } from "./InkLayer";
import { HIGHLIGHTER_COLOR, PEN_COLORS, PEN_WIDTHS, type InkStroke } from "./ink";
import { useMenu } from "./menu";
import { CARET, MathEditor, lineWidth, plottable, type WhyRow } from "./MathEditor";
import { InputsPanel } from "./InputsPanel";
import { ReviewPanel, type Draft } from "./ReviewPanel";
import { AnswerDialog, CodeDialog, NoticeDialog, PasswordDialog, type AnswerSpec } from "./TeacherDialogs";
import {
  choiceForm,
  easyToGuess,
  findAnswer,
  findChoice,
  findExpression,
  makeAnswer,
  makeChoiceAnswer,
  makeExpressionAnswer,
  opensLock,
  verdictText,
  type Answer,
  type ExamLock,
  type Found,
  type Probe,
} from "./answers";
import { AnswerStrip } from "./AnswerStrip";
import { guideCode, makeGuide, openGuide, releasedNow, sealedPolicy } from "./guides";
import {
  createTeacher,
  lockFrom,
  sign,
  studentVersion,
  submissionHash,
  unlockTeacher,
  verify,
  type Session,
  type Submission,
  type Teacher,
  type Verification,
} from "./teacher";
import { accepted, connectAi, isDraft, mergeAi, rejected, toBase64, type LinkStatus } from "./aiLink";
import { emptyHistory, firstDifference, nextLabel, record, redo as redoStep, undo as undoStep, type History } from "./history";
import { dependencyMarks, flatten, inputs as findInputs, lineKey, replaceInLine, upstream } from "./whatIf";
import { HOLE, SHELVES, type Item, type Menu } from "./palette";
import { MathView } from "./MathView";
import { PrintView } from "./PrintView";
import { DEFAULT_SPEC, PLOT_HEIGHT, PlotBox, parseSpec, specText } from "./PlotBox";
import { GeometryBox } from "./GeometryBox";
import { ProofBox } from "./ProofBox";
import { emptyFigure, figureText, measureLines, parseFigure } from "./geometry/figure";
import { emptyProof, parseProof, proofText, renameInProof } from "./geometry/proof";

const STORAGE_KEY = "lemma.playground.v3";
// Boxes whose tops are this close count as one row (SPEC-001 §3, same as the CLI).
const ROW_TOLERANCE = ROW_TOLERANCE_LU / LU_PER_PX;

type Box = PageBox;

interface Saved {
  boxes?: Box[];
  units?: UnitSystem;
  mode?: Mode;
  help?: boolean;
  page?: PageStyle;
  title?: string;
  view?: "math" | "text";
  /** Plot a new one-variable function automatically (BLUEPRINT §2.5); on unless turned off. A
   *  notebook setting (`settings.autoPlot`, SPEC-001 §5.6, §10.1): saved in the file. */
  autoPlot?: boolean;
  /** Exam mode locked with a teacher's password (SPEC-011 §8.4). */
  examLock?: ExamLock;
  /** The teacher's keys and signature, and the student's submissions (SPEC-011 §8.4). */
  teacher?: Teacher;
  submissions?: Submission[];
  /** The Inputs panel is open. */
  inputs?: boolean;
  /** Dual units: `auto` (on in Engineer mode), a unit system, or `none`. */
  secondary?: string;
  /** Exam mode: the helps (working, unit chains, step checks) are off. */
  exam?: boolean;
  /** Handwriting on the page (SPEC-001 §2.5). */
  ink?: InkStroke[];
}

/** `x₁`, `x₂` …: subscript digits for new names. */
const subscript = (n: number) => String(n).replace(/\d/g, (d) => "₀₁₂₃₄₅₆₇₈₉"[Number(d)]!);

/** Names defined (`a = …`, `f(x) = …`) in calculation text. */
const definedNames = (text: string) =>
  new Set([...text.matchAll(/^\s*(\p{L}[\p{L}\p{N}_′₀-₉]*)\s*(?:\(|:=|≔|=(?!=))/gmu)].map((m) => m[1]!));

/** `expr` with the plot variable replaced by `name` (`w(x)` → `w(x₁)`). */
const substitute = (expr: string, variable: string, name: string) =>
  expr.replace(new RegExp(`(?<![\\p{L}\\p{N}_])${variable}(?![\\p{L}\\p{N}_′₀-₉])`, "gu"), name);

// File System Access API (Edge/Chrome): real Save / Open dialogs; other browsers download.
interface FileHandle {
  name: string;
  getFile(): Promise<File>;
  createWritable(): Promise<{ write(data: BufferSource): Promise<void>; close(): Promise<void> }>;
}
interface PickerWindow {
  showSaveFilePicker?: (options: unknown) => Promise<FileHandle>;
  showOpenFilePicker?: (options: unknown) => Promise<FileHandle[]>;
}
const picker = window as unknown as PickerWindow;
const FILE_TYPES = [{ description: "MathForge notebook", accept: { "application/vnd.lemma+zip": [".lemma"] } }];

const newId = () => ulid();
const fromSeeds = (seeds: BoxSeed[]): Box[] =>
  seeds.map((s) => ({ id: newId(), kind: s.kind, x: s.x, y: s.y, w: s.w ?? defaultWidth(s.kind), text: s.text }));
const snap = (v: number) => Math.max(0, Math.round(v / 10) * 10);

function loadSaved(): Saved {
  try {
    const v3 = localStorage.getItem(STORAGE_KEY);
    if (v3) return JSON.parse(v3) as Saved;
    // Migrate the single-sheet playground (v2) into one calculation box.
    const v2 = JSON.parse(localStorage.getItem("lemma.playground.v2") ?? "null") as
      | { text?: string; units?: UnitSystem; mode?: Mode }
      | null;
    if (v2?.text) {
      return { ...v2, boxes: fromSeeds([{ kind: "math", x: 40, y: 30, w: 560, text: v2.text }]) };
    }
  } catch {
    /* fall through to defaults */
  }
  return {};
}

/** SPEC-001 §3 reading order: rows by top edge (within a tolerance), left to right in a row. */
function readingRows(boxes: Box[]): Box[][] {
  const sorted = [...boxes].sort((a, b) => a.y - b.y || a.x - b.x);
  const rows: Box[][] = [];
  for (const b of sorted) {
    const row = rows[rows.length - 1];
    if (row && b.y <= row[0]!.y + ROW_TOLERANCE) row.push(b);
    else rows.push([b]);
  }
  return rows.map((r) => r.sort((a, b) => a.x - b.x || a.y - b.y));
}

const readingOrder = (boxes: Box[]): Box[] => readingRows(boxes).flat();

/**
 * The boxes the sheet is made of: calculations, and each figure as the lines of its measures
 * (`AB = 5.25[cm]`, `m∠ABC = 37.5°`, SPEC-011 §2.2), so a calculation below can use them.
 */
function sheetBoxes(bs: Box[]): Box[] {
  return bs.flatMap((b) => {
    if (b.kind === "math") return [b];
    if (b.kind !== "geometry") return [];
    const lines = measureLines(parseFigure(b.text));
    return lines.length ? [{ ...b, text: lines.join("\n") }] : [];
  });
}

const kindLabel = (k: BoxKind) => ({ math: "Calculation", text: "Text", plot: "Plot", geometry: "Figure", proof: "Proof" })[k];

/** Default width of a new box. */
const defaultWidth = (kind: BoxKind) => (kind === "math" ? 480 : kind === "plot" || kind === "geometry" ? 560 : kind === "proof" ? 620 : 320);

function estimateHeight(b: Box): number {
  if (b.kind === "plot") return PLOT_HEIGHT + 80;
  if (b.kind === "geometry") return parseFigure(b.text).height + 110;
  if (b.kind === "proof") {
    const p = parseProof(b.text);
    return 170 + 34 * (p.given.length + p.steps.length);
  }
  const n = b.text.split("\n").length;
  return b.kind === "math" ? n * 34 + 52 : n * 24 + 60;
}

/**
 * Boxes the teacher locked (SPEC-011 §8.1) stay as they were unless a teacher is signed in: their
 * text, kind and answer can't change, and they can't be deleted, whatever tries (typing, the
 * Inputs panel, undo, an AI client). A file edited elsewhere is caught by the signature instead.
 */
function keepLocks(prev: Box[], next: Box[]): Box[] {
  const locked = new Map(prev.filter((b) => b.locked).map((b) => [b.id, b]));
  if (locked.size === 0) return next;
  let changed = false;
  const out = next.map((b) => {
    const was = locked.get(b.id);
    if (was && (b.text !== was.text || b.kind !== was.kind || b.answer !== was.answer || !b.locked)) {
      changed = true;
      return { ...b, text: was.text, kind: was.kind, answer: was.answer, locked: true };
    }
    return b;
  });
  const kept = new Set(next.map((b) => b.id));
  for (const was of locked.values()) {
    if (!kept.has(was.id)) {
      out.push(was);
      changed = true;
    }
  }
  return changed ? out : next;
}

/** Arrow keys as a step on the page grid. */
const ARROWS: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };

function Frame(props: {
  box: Box;
  label: string;
  active: boolean;
  width: string;
  onMove: (x: number, y: number) => void;
  onResize: (w: number) => void;
  onDelete: () => void;
  onActivate: () => void;
  /** Accepts an AI-drafted box (BLUEPRINT §1.6 "Safety"). */
  onAccept: () => void;
  /** Rejects it: removes a box the AI added, or puts back the text it replaced. */
  onReject: () => void;
  /** Makes it an answer box, or changes that (a teacher; absent when Exam mode is locked). */
  onSetAnswer?: () => void;
  /** Locked by the teacher, and no teacher is signed in: it can't be edited or deleted. */
  locked?: boolean;
  /** Calculation and text boxes: draws or removes the frame and background. */
  onToggleFrame?: () => void;
  children: ReactNode;
}) {
  const { box, label, active, width, onMove, onResize, onDelete, onActivate, onAccept, onReject, onSetAnswer, locked, onToggleFrame, children } = props;
  const draft = box.origin?.type === "ai" && box.origin.accepted === false;
  const drag = useRef<{ kind: "move" | "resize"; sx: number; sy: number; x0: number; y0: number; w0: number } | null>(null);
  const start = (kind: "move" | "resize") => (e: PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.stopPropagation();
    onActivate();
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      /* synthetic events (tests) have no active pointer */
    }
    drag.current = { kind, sx: e.clientX, sy: e.clientY, x0: box.x, y0: box.y, w0: box.w };
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d) return;
    const dx = e.clientX - d.sx;
    const dy = e.clientY - d.sy;
    if (d.kind === "move") onMove(snap(d.x0 + dx), snap(d.y0 + dy));
    else onResize(Math.max(200, snap(d.w0 + dx)));
  };
  const end = () => {
    drag.current = null;
  };
  return (
    <div
      className={`frame ${box.kind}${active ? " active" : ""}${draft ? " ai-draft" : ""}${box.locked ? " locked" : ""}${box.framed ? " framed" : ""}`}
      style={{ left: box.x, top: box.y, width }}
      data-box={box.id}
      role="group"
      aria-label={label}
      onMouseDown={onActivate}
    >
      <div className="frame-bar" onPointerDown={start("move")} onPointerMove={move} onPointerUp={end} title="Drag to move">
        <button
          className="grip"
          aria-label={`Move ${label} (arrow keys)`}
          title="Drag to move, or focus and use the arrow keys (Shift: 10× further)"
          onKeyDown={(e) => {
            const d = ARROWS[e.key];
            if (!d) return;
            e.preventDefault();
            const k = e.shiftKey ? 100 : 10;
            onMove(Math.max(0, box.x + d[0] * k), Math.max(0, box.y + d[1] * k));
          }}
        >
          ⠿
        </button>
        <span className="frame-label">{label}</span>
        {box.locked && (
          <span className="lock-badge" title={locked ? "Locked by the teacher: it can't be changed" : "Locked for students (you are signed in as the teacher)"}>
            🔒
          </span>
        )}
        {draft && (
          <>
            <span
              className="ai-badge"
              title={
                typeof box.origin?.previous === "string"
                  ? `Changed by an AI assistant (${box.origin?.client ?? "MCP client"}) and not reviewed yet. Before:\n${box.origin.previous}`
                  : `Written by an AI assistant (${box.origin?.client ?? "MCP client"}) and not reviewed yet`
              }
            >
              AI draft
            </span>
            <button
              className="ai-accept"
              title="Mark as reviewed: you checked this box and keep it"
              onPointerDown={(e) => e.stopPropagation()}
              onClick={onAccept}
            >
              Accept
            </button>
            <button
              className="ai-reject"
              title={typeof box.origin?.previous === "string" ? "Put back the text the AI replaced" : "Remove this box"}
              onPointerDown={(e) => e.stopPropagation()}
              onClick={onReject}
            >
              Reject
            </button>
          </>
        )}
        {onSetAnswer && (active || box.answer) && (
          <button
            className="set-answer"
            title={box.answer ? "Change or remove this box's answer" : "Make this an answer box: the student's value is checked against yours"}
            onPointerDown={(e) => e.stopPropagation()}
            onClick={onSetAnswer}
          >
            {box.answer ? "Answer ✎" : "Answer…"}
          </button>
        )}
        {onToggleFrame && !locked && (
          <button
            className="frame-toggle"
            aria-pressed={!!box.framed}
            aria-label={`Frame and background for ${label}`}
            title={box.framed ? "Remove the frame and background: the math sits on the page" : "Draw a frame with a background around this box"}
            onPointerDown={(e) => e.stopPropagation()}
            onClick={onToggleFrame}
          >
            ▢
          </button>
        )}
        {!locked && (
          <button
            className="frame-close"
            title="Delete box"
            aria-label={`Delete ${label}`}
            onPointerDown={(e) => e.stopPropagation()}
            onClick={onDelete}
          >
            ×
          </button>
        )}
      </div>
      <div className="frame-body">{children}</div>
      <div
        className="frame-resize"
        role="slider"
        tabIndex={0}
        aria-label={`Width of ${label}`}
        aria-valuemin={200}
        aria-valuemax={4000}
        aria-valuenow={box.w}
        aria-valuetext={`${box.w} pixels`}
        title="Drag to resize, or focus and use the left and right arrow keys"
        onPointerDown={start("resize")}
        onPointerMove={move}
        onPointerUp={end}
        onKeyDown={(e) => {
          const d = ARROWS[e.key];
          if (!d || !d[0]) return;
          e.preventDefault();
          onResize(Math.max(200, box.w + d[0] * (e.shiftKey ? 100 : 10)));
        }}
      />
    </div>
  );
}

function TextBox(props: {
  text: string;
  editing: boolean;
  locked?: boolean;
  onEdit: () => void;
  onDone: () => void;
  onChange: (t: string) => void;
}) {
  const { text, editing, onEdit, onDone, onChange } = props;
  if (editing && !props.locked) {
    return (
      <textarea
        className="md-input"
        aria-label="Text (Markdown)"
        autoFocus
        value={text}
        rows={Math.max(3, text.split("\n").length + 1)}
        placeholder="Type text. Markdown: # heading, **bold**, *italic*, - list, `code`"
        onChange={(e) => onChange(e.target.value)}
        onBlur={onDone}
        onKeyDown={(e) => {
          if (e.key === "Escape") onDone();
        }}
      />
    );
  }
  return (
    <div
      className="md-view"
      tabIndex={0}
      onClick={props.locked ? undefined : onEdit}
      onKeyDown={(e) => {
        if (!props.locked && (e.key === "Enter" || e.key === "F2") && e.target === e.currentTarget) {
          e.preventDefault();
          onEdit();
        }
      }}
      title={props.locked ? "Locked by the teacher" : "Click (or press Enter) to edit"}
    >
      {text.trim() ? <Markdown source={text} /> : <span className="md-placeholder">Click to type text…</span>}
    </div>
  );
}

function PaletteMenu({ menu, onInsert }: { menu: Menu; onInsert: (item: Item) => void }) {
  const [open, setOpen] = useState(false);
  const m = useMenu(open, setOpen);
  useEffect(() => {
    if (!open) return;
    const close = () => setOpen(false);
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [open]);
  return (
    <div className="pmenu" onMouseDown={(e) => e.stopPropagation()}>
      <button
        className={open ? "on" : ""}
        onMouseDown={(e) => e.preventDefault()}
        {...m.trigger}
      >
        {menu.label} <span className="caret" aria-hidden="true">▾</span>
      </button>
      {open && (
        <div className="pmenu-pop" aria-label={menu.label} {...m.menu} onMouseDown={(e) => e.preventDefault()}>
          <div className="pmenu-hint" role="none">{menu.hint}</div>
          {menu.sections.map((s, i) => (
            <div className="pmenu-section" role="group" aria-label={s.label || menu.label} key={i}>
              {s.label && <div className="pmenu-label" aria-hidden="true">{s.label}</div>}
              <div className="pmenu-items" role="none">
                {s.items.map((item) => (
                  <button
                    role="menuitem"
                    key={item.label + item.insert}
                    title={item.title}
                    aria-label={item.preview ? item.label : undefined}
                    className={item.preview ? "tmpl" : undefined}
                    onClick={() => {
                      onInsert(item);
                      setOpen(false);
                    }}
                  >
                    {item.preview ? <MathView tree={item.preview} /> : item.label}
                  </button>
                ))}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export function App() {
  const saved = useMemo(loadSaved, []);
  const [boxes, setBoxesRaw] = useState<Box[]>(saved.boxes ?? fromSeeds(EXAMPLES[0]!.boxes));
  // The teacher signed in for this session (SPEC-011 §8.4): never saved.
  const [session, setSession] = useState<Session | null>(null);
  const sessionRef = useRef<Session | null>(null);
  sessionRef.current = session;
  /** Every change of the boxes goes through here: locked boxes stay as they are (`keepLocks`). */
  const setBoxes = useCallback(
    (u: SetStateAction<Box[]>) =>
      setBoxesRaw((prev) => {
        const next = typeof u === "function" ? u(prev) : u;
        return sessionRef.current ? next : keepLocks(prev, next);
      }),
    [],
  );
  const [units, setUnits] = useState<UnitSystem>(saved.units ?? "SI");
  const [mode, setMode] = useState<Mode>(saved.mode ?? "student");
  const [secondary, setSecondary] = useState(saved.secondary ?? "auto");
  const [exam, setExam] = useState(saved.exam ?? false);
  // Teacher tools (SPEC-011 §8): the Exam lock, the answer-box dialog, and what Check said.
  const [examLock, setExamLock] = useState<ExamLock | undefined>(saved.examLock);
  const [lockDialog, setLockDialog] = useState<"unlock" | null>(null);
  const [answerFor, setAnswerFor] = useState<string | null>(null);
  const [answerNotes, setAnswerNotes] = useState<Map<string, string>>(new Map());
  const [checking, setChecking] = useState<string | null>(null);
  const [teacher, setTeacher] = useState<Teacher | undefined>(saved.teacher);
  const [submissions, setSubmissions] = useState<Submission[] | undefined>(saved.submissions);
  // Handwriting (SPEC-001 §2.5): the strokes, their own undo while writing, and the pen in use.
  const [ink, setInkRaw] = useState<InkStroke[]>(saved.ink ?? []);
  const inkPast = useRef<InkStroke[][]>([]);
  const inkFuture = useRef<InkStroke[][]>([]);
  const setInk = (next: InkStroke[]) => {
    inkPast.current = [...inkPast.current.slice(-199), ink];
    inkFuture.current = [];
    setInkRaw(next);
  };
  const undoInk = () => {
    const prev = inkPast.current.pop();
    if (!prev) return setToast({ text: "Nothing to undo" });
    inkFuture.current.push(ink);
    setInkRaw(prev);
  };
  const redoInk = () => {
    const next = inkFuture.current.pop();
    if (!next) return setToast({ text: "Nothing to redo" });
    inkPast.current.push(ink);
    setInkRaw(next);
  };
  const [inkMode, setInkMode] = useState<InkMode | null>(null);
  const [penColor, setPenColor] = useState(PEN_COLORS[0]!.value);
  const [penWidth, setPenWidth] = useState(PEN_WIDTHS[1]!.value);
  /** Asks for the teacher password (or a new one), then does `then` as the teacher. */
  const [passwordAsk, setPasswordAsk] = useState<{ hint: string; then: (s: Session, t: Teacher) => void | Promise<void> } | null>(null);
  const [teacherMenu, setTeacherMenu] = useState(false);
  /** The answer box whose release code a student is typing. */
  const [codeFor, setCodeFor] = useState<string | null>(null);
  const [notice, setNotice] = useState<{ title: string; body: ReactNode } | null>(null);
  /** Guides opened with the teacher's key, by box (memory only). */
  const [guideSteps, setGuideSteps] = useState<Map<string, string[]>>(new Map());
  const [verification, setVerification] = useState<Verification>({ state: "unsigned" });
  const [changedAfterSubmit, setChangedAfterSubmit] = useState(false);
  /** The mode as the engine takes it: `student`, or with exam mode, `student+exam`. */
  const modeParam: Mode | `${Mode}+exam` = exam ? `${mode}+exam` : mode;
  /** Units as the engine takes them: `SI`, or with the dual-units choice, `SI+US`. */
  const unitParam = secondary === "auto" ? units : `${units}+${secondary}`;
  const [help, setHelp] = useState(saved.help ?? false);
  const [page, setPage] = useState<PageStyle>(saved.page ?? "grid");
  const [view, setView] = useState<"math" | "text">(saved.view ?? "math");
  const [autoPlot, setAutoPlot] = useState(saved.autoPlot ?? true);
  const [showInputs, setShowInputs] = useState(saved.inputs ?? false);
  // Attached mode (BLUEPRINT §1.6): the link to `lemma mcp --attach` and the review queue.
  const [showReview, setShowReview] = useState(false);
  const [aiStatus, setAiStatus] = useState<LinkStatus>("closed");
  const aiClose = useRef<(() => void) | null>(null);
  /** The page as the AI client last read it, to apply only what it changed. */
  const aiBase = useRef<Uint8Array | null>(null);
  /** The next change of the page came from the AI client. */
  const aiChange = useRef(false);
  // The link's callbacks run later: they read the page through a ref.
  const latestBytes = useRef(async (): Promise<Uint8Array> => new Uint8Array());
  // The line holding the caret, for dependency highlighting (BLUEPRINT §2.3 R1).
  const [focusLine, setFocusLine] = useState<{ box: string; line: number } | null>(null);
  // Results that just changed because something they depend on did: flashed, and counted.
  const [flash, setFlash] = useState<{ keys: string[]; at: number } | null>(null);
  const [pillAt, setPillAt] = useState(0);
  const [ready, setReady] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [editingText, setEditingText] = useState<string | null>(null);
  /** Where a click on the empty page put the cursor: typing there starts a calculation. */
  const [pageCursor, setPageCursor] = useState<{ x: number; y: number } | null>(null);
  /** The text field (proof cell, text box) written in last, for the palette. */
  const lastField = useRef<HTMLInputElement | HTMLTextAreaElement | null>(null);
  useEffect(() => {
    const onFocus = (e: FocusEvent) => {
      const el = e.target;
      if ((el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) && el.closest(".canvas .frame")) lastField.current = el;
    };
    document.addEventListener("focusin", onFocus);
    return () => document.removeEventListener("focusin", onFocus);
  }, []);
  const [toast, setToast] = useState<{ text: string; action?: { label: string; run: () => void } } | null>(null);
  const [title, setTitle] = useState(saved.title ?? "Untitled");
  const [fileHandle, setFileHandle] = useState<FileHandle | null>(null);
  const [fileMenu, setFileMenu] = useState(false);
  const carry = useRef<Carry>(freshCarry());
  const fileInput = useRef<HTMLInputElement>(null);
  const editors = useRef(new Map<string, HTMLTextAreaElement>());

  // Unsaved-changes tracking: compare with the state at the last save / open / new.
  const snapshot = JSON.stringify({ title, boxes, units, mode, page, secondary, exam, autoPlot, examLock, teacher, submissions, ink });
  const [savedSnapshot, setSavedSnapshot] = useState<string | null>(null);
  const dirty = savedSnapshot !== snapshot;
  // State when the page was last opened, created, loaded or saved: replacing the page asks for
  // confirmation only if it changed since then (and is not empty).
  const [baseSnapshot, setBaseSnapshot] = useState(snapshot);

  useEffect(() => {
    loadEngine().then(
      () => setReady(true),
      (e: unknown) => setFailure(String(e)),
    );
  }, []);

  // A diagnostic code in a result was clicked: open Help at its explanation.
  const [helpCode, setHelpCode] = useState<string | null>(null);
  useEffect(() => {
    const open = (e: Event) => {
      setHelp(true);
      setHelpCode((e as CustomEvent<string>).detail);
    };
    window.addEventListener("mathforge-help", open);
    return () => window.removeEventListener("mathforge-help", open);
  }, []);
  useEffect(() => {
    if (!help || !helpCode) return;
    const row = document.getElementById(`help-${helpCode}`);
    row?.scrollIntoView({ block: "center", behavior: "smooth" });
    const t = setTimeout(() => setHelpCode(null), 2500);
    return () => clearTimeout(t);
  }, [help, helpCode]);

  useEffect(() => {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ boxes, units, mode, help, page, title, view, autoPlot, inputs: showInputs, secondary, exam, examLock, teacher, submissions, ink }));
  }, [boxes, units, mode, help, page, title, view, autoPlot, showInputs, secondary, exam, examLock, teacher, submissions, ink]);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 8000);
    return () => clearTimeout(t);
  }, [toast]);

  const fileM = useMenu(fileMenu, setFileMenu);
  const teacherM = useMenu(teacherMenu, setTeacherMenu);
  useEffect(() => {
    if (!fileMenu) return;
    const close = () => setFileMenu(false);
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [fileMenu]);
  useEffect(() => {
    if (!teacherMenu) return;
    const close = () => setTeacherMenu(false);
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [teacherMenu]);

  // The teacher's signature, checked again whenever the page changes (SPEC-011 §8.4).
  useEffect(() => {
    let live = true;
    const t = window.setTimeout(() => {
      void verify(teacher, boxes, { exam, examLock }).then((v) => live && setVerification(v));
    }, 150);
    return () => {
      live = false;
      window.clearTimeout(t);
    };
  }, [teacher, boxes, exam, examLock]);
  // Changed since the last Submit?
  useEffect(() => {
    const last = submissions?.[submissions.length - 1];
    if (!last) return setChangedAfterSubmit(false);
    let live = true;
    void submissionHash(boxes).then((h) => live && setChangedAfterSubmit(h !== last.hash));
    return () => {
      live = false;
    };
  }, [boxes, submissions]);
  // A teacher signed in sees every guided answer: open the sealed ones with the teacher's key.
  const boxesRef = useRef(boxes);
  boxesRef.current = boxes;
  useEffect(() => {
    if (!session) return setGuideSteps(new Map());
    let live = true;
    void (async () => {
      const opened = new Map<string, string[]>();
      for (const b of boxesRef.current) {
        const g = b.answer?.guide;
        if (g?.sealed && !g.steps) {
          const steps = await openGuide(g, { teacherKey: session.key });
          if (steps) opened.set(b.id, steps);
        }
      }
      if (live) setGuideSteps(opened);
    })();
    return () => {
      live = false;
    };
  }, [session]);

  // ------------------------------------------------------------ files

  const confirmDiscard = () =>
    snapshot === baseSnapshot ||
    boxes.length === 0 ||
    window.confirm("This page has changes that are not saved to a file. Continue anyway?");

  const replacePage = (
    next: { title: string; boxes: Box[]; units?: string; mode?: string; page?: PageStyle; secondary?: string; exam?: boolean; autoPlot?: boolean; examLock?: ExamLock; teacher?: Teacher; submissions?: Submission[]; ink?: InkStroke[] },
    handle: FileHandle | null, c: Carry, markSaved: boolean) => {
    setTitle(next.title);
    pageReplaced.current = true; // a new page starts a new history
    setBoxesRaw(next.boxes); // another page: its own locks
    setSession(null);
    setTeacher(next.teacher);
    setSubmissions(next.submissions);
    setInkRaw(next.ink ?? []);
    inkPast.current = [];
    inkFuture.current = [];
    setInkMode(null);
    const u = (next.units ?? units) as UnitSystem;
    const m = (next.mode ?? mode) as Mode;
    const p = next.page ?? page;
    setUnits(u);
    setMode(m);
    setPage(p);
    setFileHandle(handle);
    carry.current = c;
    setActiveId(null);
    setEditingText(null);
    const sec = next.secondary ?? "auto";
    setSecondary(sec);
    const ex = next.exam ?? false;
    setExam(ex);
    // A notebook setting: a new page or an example starts with it on.
    const ap = next.autoPlot ?? true;
    setAutoPlot(ap);
    setExamLock(next.examLock);
    setAnswerNotes(new Map());
    const base = JSON.stringify({ title: next.title, boxes: next.boxes, units: u, mode: m, page: p, secondary: sec, exam: ex, autoPlot: ap, examLock: next.examLock, teacher: next.teacher, submissions: next.submissions, ink: next.ink ?? [] });
    setBaseSnapshot(base);
    setSavedSnapshot(markSaved ? base : null);
  };

  const newPage = () => {
    if (!confirmDiscard()) return;
    replacePage({ title: "Untitled", boxes: [] }, null, freshCarry(), true);
  };

  const loadFile = async (file: File, handle: FileHandle | null) => {
    try {
      const { state, carry: c, skipped } = await openLemma(new Uint8Array(await file.arrayBuffer()), file.name.replace(/\.lemma$/i, ""));
      replacePage(state as { title: string; boxes: Box[]; units: string; mode: string; page: PageStyle; secondary?: string; exam?: boolean; autoPlot?: boolean; examLock?: ExamLock; teacher?: Teacher; submissions?: Submission[]; ink?: InkStroke[] }, handle, c, true);
      setToast({
        text: skipped
          ? `Opened ${file.name}. ${skipped} item(s) this preview can't show are kept and saved back unchanged.`
          : `Opened ${file.name}`,
      });
    } catch (e) {
      setToast({ text: `Could not open ${file.name}: ${e instanceof Error ? e.message : String(e)}` });
    }
  };

  const openFile = async () => {
    setFileMenu(false);
    if (!confirmDiscard()) return;
    if (picker.showOpenFilePicker) {
      try {
        const [handle] = await picker.showOpenFilePicker({ types: FILE_TYPES });
        if (handle) await loadFile(await handle.getFile(), handle);
        return;
      } catch (e) {
        if (e instanceof DOMException && e.name === "AbortError") return;
      }
    }
    fileInput.current?.click();
  };

  const fileBytes = () => saveLemma({ title, boxes, units, mode, page, secondary, exam, autoPlot, examLock, teacher, submissions, ink }, carry.current, ready ? engineVersion() : "0");
  latestBytes.current = fileBytes;

  const saveFile = async (as: boolean) => {
    setFileMenu(false);
    const bytes = await fileBytes();
    const done = (name: string) => {
      setSavedSnapshot(snapshot);
      setBaseSnapshot(snapshot);
      setToast({ text: `Saved ${name}` });
    };
    if (picker.showSaveFilePicker) {
      try {
        const handle = (!as && fileHandle) || (await picker.showSaveFilePicker({ suggestedName: `${title}.lemma`, types: FILE_TYPES }));
        const w = await handle.createWritable();
        await w.write(bytes as BufferSource);
        await w.close();
        setFileHandle(handle);
        const name = handle.name.replace(/\.lemma$/i, "");
        if (name !== title) setTitle(name);
        const saved = JSON.stringify({ title: name, boxes, units, mode, page, secondary, exam, autoPlot, examLock, teacher, submissions });
        setSavedSnapshot(saved);
        setBaseSnapshot(saved);
        setToast({ text: `Saved ${handle.name}` });
        return;
      } catch (e) {
        if (e instanceof DOMException && e.name === "AbortError") return;
        // Fall back to a download below.
      }
    }
    const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: "application/vnd.lemma+zip" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = `${title}.lemma`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 10_000);
    done(`${title}.lemma (downloaded)`);
  };

  // Esc stops writing by hand.
  useEffect(() => {
    if (!inkMode) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !document.querySelector(".modal")) setInkMode(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [inkMode]);

  // Keyboard shortcuts: Ctrl+S, Ctrl+Shift+S, Ctrl+O; Ctrl+Z, Ctrl+Y / Ctrl+Shift+Z for the page.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      const k = e.key.toLowerCase();
      // One history for the whole page, also in text boxes (their own undo misses what the page
      // changes for them); the notebook title keeps its own.
      const inTitle = (e.target as HTMLElement | null)?.classList?.contains("title");
      if ((k === "z" || k === "y") && !e.altKey && !inTitle) {
        e.preventDefault();
        // While writing by hand, undo takes back strokes.
        if (inkMode) {
          if (k === "y" || e.shiftKey) redoInk();
          else undoInk();
          return;
        }
        if (k === "y" || e.shiftKey) redoPage();
        else undoPage();
        return;
      }
      if (k === "s") {
        e.preventDefault();
        void saveFile(e.shiftKey);
      } else if (k === "o") {
        e.preventDefault();
        void openFile();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

  // Test hooks for the smoke test (scripts/smoke-test.mjs): export/import without file dialogs.
  useEffect(() => {
    const w = window as unknown as Record<string, unknown>;
    w.lemmaPlayground = {
      exportFile: async () => {
        const bytes = await fileBytes();
        let s = "";
        for (const b of bytes) s += String.fromCharCode(b);
        return btoa(s);
      },
      importFile: async (base64: string, name: string) => {
        const bin = atob(base64);
        const bytes = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
        await loadFile(new File([bytes], name), null);
      },
      connectAi: (url: string) => linkAi(url),
      toBase64,
    };
  });

  // Plots see the calculation lines above them in reading order (SPEC-001 §3). They follow a
  // deferred copy of the page, so results repaint first while a plot resamples (BLUEPRINT §2.3:
  // dependents within 100 ms, plots refined after), and a plot whose inputs did not change keeps
  // its curves.
  const plotBoxes = useDeferredValue(boxes);
  const plotCache = useRef(new Map<string, { key: string; result: PlotResult }>());
  const plotSources = useMemo(() => {
    const out = new Map<string, string>();
    const all = readingOrder(plotBoxes);
    all.forEach((b, i) => {
      if (b.kind !== "plot") return;
      const source = sheetBoxes(all.slice(0, i))
        .map((o) => o.text)
        .join("\n");
      out.set(b.id, source);
    });
    return out;
  }, [plotBoxes]);
  const plots = useMemo(() => {
    const out = new Map<string, PlotResult>();
    if (!ready) return out;
    for (const b of plotBoxes) {
      if (b.kind !== "plot") continue;
      const source = plotSources.get(b.id) ?? "";
      const key = `${unitParam}|${mode}|${b.text}|${source}`;
      const cached = plotCache.current.get(b.id);
      const result = cached?.key === key ? cached.result : computePlot(source, unitParam, mode, parseSpec(b.text));
      plotCache.current.set(b.id, { key, result });
      out.set(b.id, result);
    }
    return out;
  }, [ready, plotBoxes, plotSources, unitParam, mode]);
  // One stable function per plot box, so a live preview is recomputed only when its view changes.
  const plotCompute = useMemo(() => {
    const out = new Map<string, (s: PlotSpec) => PlotResult | null>();
    for (const [id, source] of plotSources) out.set(id, (s) => (ready ? computePlot(source, unitParam, mode, s) : null));
    return out;
  }, [ready, plotSources, unitParam, mode]);

  // Evaluate all calculation boxes as one sheet, in reading order, then hand results back.
  const order = useMemo(() => readingOrder(sheetBoxes(boxes)), [boxes]);
  /** "Calculation n" counts calculation boxes only. */
  const calcNumber = (id: string) => order.filter((o) => o.kind === "math").findIndex((o) => o.id === id) + 1;
  // Results first, without substitution lines, so a change repaints fast (BLUEPRINT §2.3)…
  const resultsFast = useMemo(() => {
    const out = new Map<string, LineResult[]>();
    if (!ready) return out;
    const all = evaluateSheet(order.map((b) => b.text).join("\n"), unitParam, modeParam, "off");
    let offset = 0;
    for (const b of order) {
      const n = b.text.split("\n").length;
      out.set(b.id, all.slice(offset, offset + n));
      offset += n;
    }
    return out;
  }, [ready, order, unitParam, modeParam]);
  // …then, when changes pause, the substitution lines of Student mode (BLUEPRINT §2.4), so
  // scrubbing a value or typing never waits for them. A line shows its working only while its
  // text and its result are the ones it was worked out for (never stale numbers).
  type Worked = { text: string; display: string | null; working: PrettyNode | null };
  const [workingRun, setWorkingRun] = useState<Map<string, Worked[]> | null>(null);
  useEffect(() => {
    if (!ready || mode !== "student" || exam) {
      setWorkingRun(null);
      return;
    }
    const timer = window.setTimeout(() => {
      const all = evaluateSheet(order.map((b) => b.text).join("\n"), unitParam, modeParam, "on");
      const out = new Map<string, Worked[]>();
      let offset = 0;
      for (const b of order) {
        const lines = b.text.split("\n");
        out.set(
          b.id,
          lines.map((text, i) => ({ text, display: all[offset + i]?.display ?? null, working: all[offset + i]?.working ?? null })),
        );
        offset += lines.length;
      }
      setWorkingRun(out);
    }, 150);
    return () => window.clearTimeout(timer);
  }, [ready, order, unitParam, mode, exam, modeParam]);
  const resultsByBox = useMemo(() => {
    if (!workingRun) return resultsFast;
    const out = new Map<string, LineResult[]>();
    for (const b of order) {
      const rs = resultsFast.get(b.id) ?? [];
      const ws = workingRun.get(b.id);
      const lines = b.text.split("\n");
      out.set(
        b.id,
        rs.map((r, i) => {
          const w = ws?.[i];
          return w && w.text === lines[i] && w.display === r.display ? { ...r, working: w.working } : r;
        }),
      );
    }
    return out;
  }, [resultsFast, workingRun, order]);

  const update = (id: string, patch: Partial<Box>) =>
    setBoxes((bs) => bs.map((b) => (b.id === id ? { ...b, ...patch } : b)));

  // ---- Figures and proofs (SPEC-011) ----
  const [geoHighlight, setGeoHighlight] = useState<{ figure: string; ids: string[] } | null>(null);
  const figures = useMemo(
    () => readingOrder(boxes.filter((b) => b.kind === "geometry")).map((b, i) => ({ id: b.id, label: `Figure ${i + 1}` })),
    [boxes],
  );
  const figureLabel = (id: string) => figures.find((f) => f.id === id)?.label ?? "Figure";
  /** The figure nearest above a proof in reading order. */
  const nearestFigure = (proof: Box) => {
    const all = readingOrder(boxes);
    return all
      .slice(0, all.findIndex((b) => b.id === proof.id))
      .filter((b) => b.kind === "geometry")
      .at(-1);
  };
  /** The figure a proof is about: the one it names, else the nearest above. */
  const figureOf = (proof: Box) => {
    const named = parseProof(proof.text).diagram;
    return (named && boxes.find((b) => b.id === named && b.kind === "geometry")) || nearestFigure(proof);
  };
  /** A figure label changed: the proofs about that figure follow (SPEC-011 G1). */
  const renameInProofs = (figureId: string, from: string, to: string) => {
    const about = new Set(boxes.filter((b) => b.kind === "proof" && figureOf(b)?.id === figureId).map((b) => b.id));
    if (!about.size) return;
    setBoxes((bs) => bs.map((b) => (about.has(b.id) ? { ...b, text: proofText(renameInProof(parseProof(b.text), from, to)) } : b)));
  };

  // ---- Answer boxes (SPEC-011 §8.2) ----
  /** The calculations of the page up to and including box `id`, in reading order. */
  const sourceUpTo = (id: string) => {
    const math = readingOrder(sheetBoxes(boxes));
    return math
      .slice(0, math.findIndex((b) => b.id === id) + 1)
      .map((b) => b.text)
      .join("\n");
  };
  const probe = (source: string, name: string, sig: number) => answerProbe(source, units, name, sig);
  /** The name the student defines: the box's answer, or the last name its lines define. */
  const answerNameFor = (id: string) => {
    const b = boxes.find((x) => x.id === id);
    if (b?.answer && b.answer.kind !== "choice") return b.answer.name;
    const defined = (resultsByBox.get(id) ?? []).flatMap((r) => r.defines);
    return defined[defined.length - 1] ?? "";
  };
  /** Does `then` as the teacher: at once when signed in, else after asking for the password (or
   *  for a new one, when the page has no teacher yet). */
  const asTeacher = (hint: string, then: (s: Session, t: Teacher) => void | Promise<void>) => {
    if (session && teacher) return void then(session, teacher);
    setPasswordAsk({ hint, then });
  };
  /** The teacher session for a password typed in a dialog, or an error. */
  const teacherWith = async (password: string): Promise<{ s: Session; t: Teacher } | string> => {
    if (session && teacher) return { s: session, t: teacher };
    if (!teacher) {
      const made = await createTeacher(password);
      setTeacher(made.teacher);
      setSession(made.session);
      return { s: made.session, t: made.teacher };
    }
    const s = await unlockTeacher(teacher, password);
    if (!s) return "That is not the teacher password.";
    setSession(s);
    return { s, t: teacher };
  };
  const saveAnswer = async (id: string, spec: AnswerSpec, confirmed: boolean) => {
    let answer: Answer;
    let secret: string;
    if (spec.kind === "value") {
      const source = `${sourceUpTo(id)}\n${spec.name} = ${spec.expected}`;
      const exact = probe(source, spec.name, spec.sig);
      if ("error" in exact) return { error: `The expected value can't be evaluated: ${exact.error}` };
      if (easyToGuess(exact) && !confirmed) {
        return { warning: "A small whole number can be found by trying values, even though it is not stored readably. Consider asking for a quantity with a unit." };
      }
      const rougher = probe(source, spec.name, Math.max(1, spec.sig - 1)) as Probe;
      answer = await makeAnswer(spec.name, spec.sig, exact, rougher, spec.attempts);
      secret = exact.nearest;
    } else if (spec.kind === "expression") {
      const source = `${sourceUpTo(id)}\n${spec.name}(${spec.params}) = ${spec.expected}`;
      const f = answerFunctionProbe(source, units, spec.name, spec.units);
      if ("error" in f) return { error: `The expected formula can't be evaluated: ${f.error}` };
      answer = await makeExpressionAnswer(spec.name, f, spec.units, spec.attempts);
      secret = f.form;
    } else {
      answer = await makeChoiceAnswer(spec.options, spec.correct, spec.attempts);
      secret = choiceForm(spec.correct);
    }
    if (spec.onSubmit) answer.feedback = "on-submit";
    let code: string | undefined;
    if (spec.guide) {
      let key: CryptoKey | undefined;
      if (sealedPolicy(spec.guide.policy)) {
        const who = await teacherWith(spec.password ?? "");
        if (typeof who === "string") return { error: who };
        key = who.s.key;
        const steps = spec.guide.steps;
        setGuideSteps((m) => new Map(m).set(id, steps));
      }
      const made = await makeGuide(spec.guide.steps, spec.guide.policy, { after: spec.guide.after, teacherKey: key, answerSecret: secret });
      answer.guide = made.guide;
      code = made.code;
    }
    update(id, { answer });
    setAnswerNotes((m) => new Map([...m].filter(([k]) => k !== id)));
    setAnswerFor(null);
    if (code) {
      setNotice({
        title: "Release code",
        body: (
          <p className="modal-hint">
            Students type this code under the answer box to open the guided answer. You can read it again from the box (<b>Release code…</b>) when signed in as the
            teacher.
            <code className="release-code-shown">{code}</code>
          </p>
        ),
      });
    }
    const what =
      answer.kind === "value"
        ? `the student defines ${answer.name}, checked to ${answer.sig} significant figures`
        : answer.kind === "expression"
          ? `the student defines the function ${answer.name}`
          : `${answer.options.length} options`;
    setToast({ text: `Answer box: ${what}` });
    return null;
  };
  /** Checks one answer box: the verdict, and the secret that opens an "after correct" guide. */
  const runCheck = async (b: Box): Promise<(Found & { text: string }) | { error: string }> => {
    const a = b.answer!;
    if (a.kind === "choice") {
      if (a.picked === undefined) return { error: "Pick an option first." };
      const f = await findChoice(a, a.picked);
      return { ...f, text: verdictText(f.verdict, a) };
    }
    const source = sourceUpTo(b.id);
    if (a.kind === "expression") {
      const fp = answerFunctionProbe(source, units, a.name, a.units);
      if ("error" in fp) return { error: fp.error };
      const f = await findExpression(a, fp);
      const text =
        fp.params.length !== a.params ? `✗ ${a.name} should have ${a.params === 1 ? "one parameter" : `${a.params} parameters`}` : verdictText(f.verdict, a, fp.quantity);
      return { ...f, text };
    }
    const value = probe(source, a.name, a.sig);
    if ("error" in value) return { error: value.error };
    const f = await findAnswer(a, value, probe(source, a.name, Math.max(1, a.sig - 1)) as Probe);
    return { ...f, text: verdictText(f.verdict, a, value.quantity) };
  };
  const checkBox = async (id: string, submitting = false) => {
    const b = boxes.find((x) => x.id === id);
    const a = b?.answer;
    if (!a || (checking && !submitting)) return;
    if (a.feedback === "on-submit" && !submitting) return;
    if (a.attempts && (a.used ?? 0) >= a.attempts) return;
    const note = (text: string) => setAnswerNotes((m) => new Map(m).set(id, text));
    setChecking(id);
    try {
      const r = await runCheck(b);
      if ("error" in r) return note(r.error);
      note(r.text);
      // A guide released by a correct answer: the answer opens it, and it stays open in this file.
      const g = a.guide;
      const opened = r.secret && g?.policy === "after-correct" && !g.steps ? await openGuide(g, { answerSecret: r.secret }) : null;
      setBoxes((bs) =>
        bs.map((x) =>
          x.id === id && x.answer
            ? {
                ...x,
                answer: {
                  ...x.answer,
                  used: (x.answer.used ?? 0) + 1,
                  last: r.verdict,
                  ...(opened && x.answer.guide ? { guide: { ...x.answer.guide, steps: opened } } : {}),
                },
              }
            : x,
        ),
      );
    } finally {
      setChecking(null);
    }
  };
  const updateAnswer = (id: string, change: (a: Answer) => Answer) =>
    setBoxes((bs) => bs.map((x) => (x.id === id && x.answer ? { ...x, answer: change(x.answer) } : x)));
  const pick = (id: string, i: number) => updateAnswer(id, (a) => (a.kind === "choice" ? { ...a, picked: i } : a));
  const nextHint = (id: string) => updateAnswer(id, (a) => (a.guide ? { ...a, guide: { ...a.guide, revealed: (a.guide.revealed ?? 0) + 1 } } : a));
  /** The guide's steps this reader may see now. */
  const stepsFor = (b: Box): string[] | null => {
    const g = b.answer?.guide;
    if (!g) return null;
    if (session) return g.steps ?? guideSteps.get(b.id) ?? null;
    return releasedNow(g, b.answer!.used ?? 0) ? (g.steps ?? null) : null;
  };
  const showCode = async (id: string) => {
    const g = boxes.find((b) => b.id === id)?.answer?.guide;
    const code = g && session ? await guideCode(g, session.key) : null;
    setNotice({
      title: "Release code",
      body: code ? (
        <p className="modal-hint">
          Students type this code under the answer box to open the guided answer.
          <code className="release-code-shown">{code}</code>
        </p>
      ) : (
        <p className="modal-error">The code can't be read: sign in as the teacher of this page.</p>
      ),
    });
  };
  /** Submit (SPEC-011 §8.4): checks the answers kept for Submit, and records a snapshot. */
  const submit = async () => {
    for (const b of boxes.filter((x) => x.answer?.feedback === "on-submit")) await checkBox(b.id, true);
    const at = new Date().toISOString();
    const hash = await submissionHash(boxes);
    setSubmissions((list) => [...(list ?? []), { at, hash }]);
    setToast({ text: `Submitted at ${new Date(at).toLocaleTimeString()}. Changes after this show as changes after submission. Save the file to hand it in.` });
  };
  /** Sign and lock (SPEC-011 §8.4): every calculation, text box and figure that is not an answer
   *  box is locked (proofs stay open: the student writes them), and the locked content, answer
   *  settings and Exam mode are signed. */
  const signPage = async (s: Session, t: Teacher) => {
    const locked = boxes.map((b) => (b.kind !== "plot" && b.kind !== "proof" && !b.answer ? { ...b, locked: true } : b));
    try {
      const signature = await sign(s, locked, { exam, examLock });
      setBoxesRaw(locked);
      setTeacher({ ...t, signature });
      setNotice({
        title: "Signed and locked",
        body: (
          <p className="modal-hint">
            {locked.filter((b) => b.locked).length} boxes are locked for students, and the page is signed with your key. Changes made outside the app will show as
            <i> changed since the teacher locked it</i>. Sign again after you change anything. <b>Teacher ▾ Export student version…</b> writes the copy to hand out.
          </p>
        ),
      });
    } catch (e) {
      setNotice({ title: "Not signed", body: <p className="modal-error">{e instanceof Error ? e.message : String(e)}</p> });
    }
  };
  /** The student version (SPEC-011 §8.4): commitments and sealed guides stay, teacher-only material goes. */
  const exportStudent = async () => {
    setTeacherMenu(false);
    const sv = studentVersion(boxes, teacher);
    const bytes = await saveLemma(
      { title: `${title} (student)`, boxes: sv.boxes, units, mode, page, secondary, exam, autoPlot, examLock, teacher: sv.teacher, ink },
      carry.current,
      ready ? engineVersion() : "0",
    );
    const name = `${title} (student).lemma`;
    const unsigned = teacher?.signature ? "" : " (not signed: Teacher ▾ Sign and lock the page first, so changes can be detected)";
    if (picker.showSaveFilePicker) {
      try {
        const handle = await picker.showSaveFilePicker({ suggestedName: name, types: FILE_TYPES });
        const w = await handle.createWritable();
        await w.write(bytes as BufferSource);
        await w.close();
        setToast({ text: `Wrote the student version ${handle.name}${unsigned}` });
        return;
      } catch (e) {
        if (e instanceof DOMException && e.name === "AbortError") return;
      }
    }
    const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: "application/vnd.lemma+zip" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 10_000);
    setToast({ text: `Downloaded the student version ${name}${unsigned}` });
  };
  const strip = (b: Box) => (
    <AnswerStrip
      answer={b.answer!}
      note={answerNotes.get(b.id) ?? (b.answer!.last ? verdictText(b.answer!.last, b.answer!) : null)}
      busy={checking === b.id}
      onCheck={() => void checkBox(b.id)}
      onPick={(i) => pick(b.id, i)}
      steps={stepsFor(b)}
      teacher={!!session}
      onNextHint={() => nextHint(b.id)}
      onEnterCode={() => setCodeFor(b.id)}
      onShowCode={() => void showCode(b.id)}
    />
  );
  /** "box:<id>" → "Calculation 2", for the signature banner. */
  const partLabel = (key: string) => {
    if (key === "exam") return "Exam mode";
    const [kind, id] = key.split(":");
    const b = boxes.find((x) => x.id === id);
    const math = readingOrder(boxes.filter((x) => x.kind === "math"));
    const text = b?.text.trim() ?? "";
    const name = !b
      ? "a box that was removed"
      : b.kind === "math"
        ? `Calculation ${math.findIndex((x) => x.id === id) + 1}`
        : b.kind === "plot"
          ? "a plot"
          : b.kind === "geometry"
            ? "a figure"
            : b.kind === "proof"
              ? "a proof"
              : `the text “${text.slice(0, 24)}${text.length > 24 ? "…" : ""}”`;
    return kind === "answer" ? `the answer of ${name}` : name;
  };

  // ---- Attached mode and the review queue (BLUEPRINT §1.6) ----
  const drafts: Draft[] = useMemo(() => {
    const math = readingOrder(boxes.filter((b) => b.kind === "math"));
    return readingOrder(boxes)
      .filter(isDraft)
      .map((b) => ({
        id: b.id,
        label: b.kind === "math" ? `Calculation ${math.findIndex((o) => o.id === b.id) + 1}` : kindLabel(b.kind),
        client: b.origin?.client ?? "an AI client",
        text: b.text,
        ...(typeof b.origin?.previous === "string" ? { previous: b.origin.previous } : {}),
      }));
  }, [boxes]);
  const acceptDraft = (id: string) => setBoxes((bs) => bs.map((b) => (b.id === id && isDraft(b) ? accepted(b) : b)));
  const rejectDraft = (id: string) =>
    setBoxes((bs) =>
      bs.flatMap((b) => {
        if (b.id !== id || !isDraft(b)) return [b];
        const back = rejected(b);
        return back ? [back] : [];
      }),
    );
  const showBox = (id: string) => {
    setActiveId(id);
    const el = document.querySelector<HTMLElement>(`[data-box="${id}"]`);
    el?.scrollIntoView({ block: "center", behavior: "smooth" });
  };
  const linkAi = (url: string): Promise<void> =>
    new Promise((resolve, reject) => {
      aiClose.current?.();
      aiBase.current = null;
      const close = connectAi(
        url,
        {
          get: async () => {
            const bytes = await latestBytes.current();
            aiBase.current = bytes;
            return bytes;
          },
          set: async (bytes) => {
            if (!aiBase.current) throw new Error("the page was not read first");
            const [was, now] = await Promise.all([openLemma(aiBase.current, "page"), openLemma(bytes, "page")]);
            aiBase.current = bytes;
            aiChange.current = true;
            setBoxes((bs) => mergeAi(bs, was.state.boxes as Box[], now.state.boxes as Box[]));
            setShowReview(true);
            setShowInputs(false);
          },
        },
        (status, why) => {
          setAiStatus(status);
          if (status === "connected") {
            setToast({ text: "AI client connected: what it writes appears as drafts to review" });
            resolve();
          } else if (status === "closed") {
            if (aiClose.current === close) aiClose.current = null;
            setToast({ text: `AI client disconnected${why ? `: ${why}` : ""}` });
            reject(new Error(why ?? "closed"));
          }
        },
      );
      aiClose.current = close;
    });
  useEffect(() => () => aiClose.current?.(), []);

  // ---- Undo / redo for the whole page: an op log of transactions (SPEC-001 §9) ----
  const history = useRef<History<Box>>(emptyHistory());
  const [historySize, setHistorySize] = useState<{ past: number; future: number; undo: string | null; redo: string | null }>({
    past: 0,
    future: 0,
    undo: null,
    redo: null,
  });
  const previousBoxes = useRef(boxes);
  const restoring = useRef(false);
  const pageReplaced = useRef(false);
  useEffect(() => {
    const before = previousBoxes.current;
    previousBoxes.current = boxes;
    if (before === boxes) return;
    const h = history.current;
    if (pageReplaced.current) {
      pageReplaced.current = false;
      history.current = emptyHistory();
    } else if (restoring.current) {
      restoring.current = false;
    } else {
      record(h, before, boxes, Date.now(), aiChange.current ? "ai" : undefined);
      aiChange.current = false;
    }
    const { past, future } = history.current;
    setHistorySize({ past: past.length, future: future.length, undo: nextLabel(past), redo: nextLabel(future) });
  }, [boxes]);
  /** After an undo or redo: the caret where the text changed, in the box that changed. */
  const placeCaret = (from: Box[], to: Box[]) => {
    const old = new Map(from.map((b) => [b.id, b]));
    const changed = to.find((b) => b.kind === "math" && old.get(b.id) && old.get(b.id)!.text !== b.text);
    if (!changed) return;
    const at = firstDifference(old.get(changed.id)!.text, changed.text);
    requestAnimationFrame(() => {
      const el = editors.current.get(changed.id);
      if (!el) return;
      el.focus();
      el.setSelectionRange(at, at);
    });
  };
  const undoPage = () => {
    const prev = undoStep(history.current, boxes);
    if (!prev) return setToast({ text: "Nothing to undo" });
    restoring.current = true;
    setBoxes(prev);
    placeCaret(boxes, prev);
  };
  const redoPage = () => {
    const next = redoStep(history.current, boxes);
    if (!next) return setToast({ text: "Nothing to redo" });
    restoring.current = true;
    setBoxes(next);
    placeCaret(boxes, next);
  };

  // ---- What-if editing (BLUEPRINT §2.3 R1) ----
  // A figure's measure lines are not inputs to scrub: the figure sets them.
  const flat = useMemo(() => flatten(order.filter((b) => b.kind === "math"), resultsByBox), [order, resultsByBox]);
  const inputList = useMemo(() => findInputs(flat), [flat]);
  const marksByBox = useMemo(() => {
    const out = new Map<string, Map<number, "up" | "down">>();
    if (!focusLine) return out;
    const index = flat.findIndex((f) => f.box === focusLine.box && f.line === focusLine.line);
    for (const [key, mark] of dependencyMarks(flat, index)) {
      const [box, line] = [key.slice(0, key.lastIndexOf(":")), Number(key.slice(key.lastIndexOf(":") + 1))];
      if (!out.has(box)) out.set(box, new Map());
      out.get(box)!.set(line, mark);
    }
    return out;
  }, [flat, focusLine]);
  const why = (box: string, line: number): WhyRow[] => {
    const index = flat.findIndex((f) => f.box === box && f.line === line);
    if (index < 0) return [];
    return upstream(flat, index).map((k) => {
      const f = flat[k]!;
      const d = f.r.display;
      return { source: f.text, value: d === null ? null : d.startsWith("≈") || f.r.kind === "solve" ? d : `= ${d}` };
    });
  };
  // Compare each recalculation with the last: a line whose text is the same but whose value is
  // not changed because of something above it.
  const lastValues = useRef<Map<string, { text: string; display: string | null }> | null>(null);
  useEffect(() => {
    const now = new Map(flat.map((f) => [lineKey(f.box, f.line), { text: f.text, display: f.r.display }]));
    const before = lastValues.current;
    lastValues.current = now;
    if (!before) return;
    const changed = flat
      .filter((f) => {
        const key = lineKey(f.box, f.line);
        const was = before.get(key);
        const editing = focusLine?.box === f.box && focusLine.line === f.line;
        return was && was.text === f.text && was.display !== f.r.display && f.r.display !== null && !editing;
      })
      .map((f) => lineKey(f.box, f.line));
    if (changed.length === 0) return;
    setFlash({ keys: changed, at: Date.now() });
    setPillAt(0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [flat]);
  useEffect(() => {
    if (!flash) return;
    const t = window.setTimeout(() => setFlash(null), 5000);
    return () => window.clearTimeout(t);
  }, [flash]);
  const flashingByBox = useMemo(() => {
    const out = new Map<string, Set<number>>();
    // The highlight itself fades after a moment (CSS); the pill stays a little longer.
    for (const key of flash?.keys ?? []) {
      const i = key.lastIndexOf(":");
      const box = key.slice(0, i);
      if (!out.has(box)) out.set(box, new Set());
      out.get(box)!.add(Number(key.slice(i + 1)));
    }
    return out;
  }, [flash]);
  /** Scrolls to a line and pulses it. */
  const showLine = (box: string, line: number) => {
    const el = document.querySelector<HTMLElement>(`[data-box="${box}"] [data-line="${line}"]`);
    if (!el) return;
    el.scrollIntoView({ block: "center", behavior: "smooth" });
    el.classList.remove("pulse");
    void el.offsetWidth;
    el.classList.add("pulse");
  };

  const addBox = (kind: BoxKind, at?: { x: number; y: number }, initial?: string) => {
    const bottom = boxes.reduce((m, b) => Math.max(m, b.y + estimateHeight(b)), 0);
    const box: Box = {
      id: newId(),
      kind,
      x: at ? snap(at.x) : 40,
      y: at ? snap(at.y) : snap(bottom + 30),
      w: defaultWidth(kind),
      text: kind === "plot" ? specText(DEFAULT_SPEC) : kind === "geometry" ? figureText(emptyFigure()) : kind === "proof" ? proofText(emptyProof()) : (initial ?? ""),
    };
    setBoxes((bs) => [...bs, box]);
    setActiveId(box.id);
    setPageCursor(null);
    if (kind === "text") setEditingText(box.id);
    else if (kind === "math")
      requestAnimationFrame(() => {
        const el = editors.current.get(box.id);
        el?.focus();
        el?.setSelectionRange(box.text.length, box.text.length);
      });
    return box;
  };

  /**
   * 📈 on a function line: a plot of it right under its box; boxes below move down to make room.
   * `auto`: placed by auto-plot while typing, so the editor keeps the focus. Returns what Undo needs.
   */
  const plotFunction = (boxId: string, name: string, param: string, auto = false) => {
    const box = boxes.find((b) => b.id === boxId);
    if (!box) return null;
    const before = readingOrder(boxes);
    const source = sheetBoxes(before.slice(0, before.indexOf(box) + 1))
      .map((o) => o.text)
      .join("\n");
    const range = (ready && plotRange(source, unitParam, mode, name)) || { var: param, from: "-10", to: "10" };
    const frame = document.querySelector<HTMLElement>(`[data-box="${boxId}"]`);
    const y = snap(box.y + (frame?.offsetHeight ?? estimateHeight(box)) + 20);
    const plot: Box = {
      id: newId(),
      kind: "plot",
      x: box.x,
      y,
      w: Math.max(box.w, 560),
      text: specText({ traces: [`${name}(${range.var})`], var: range.var, from: range.from, to: range.to, xUnit: "", yUnit: "", y2Unit: "", refLines: [], markers: [], xLog: false, yLog: false, view: null }),
    };
    const room = PLOT_HEIGHT + 110;
    const overlaps = (b: Box) => b.x < plot.x + plot.w && plot.x < b.x + b.w;
    const moved = boxes.filter((b) => b.id !== boxId && b.y >= y - 10 && overlaps(b)).map((b) => b.id);
    setBoxes((bs) => [...bs.map((b) => (moved.includes(b.id) ? { ...b, y: b.y + room } : b)), plot]);
    if (!auto) setActiveId(plot.id);
    return { plotId: plot.id, moved, room };
  };

  // Auto-plot (BLUEPRINT §2.5): a one-variable function that appears in the box being edited, and
  // stays for a moment, gets a plot under the box. Functions already on a page that is opened or
  // loaded are known, not plotted; one that already has a plot is left alone.
  const knownFunctions = useRef(new Map<string, Set<string>>());
  useEffect(() => {
    if (!ready) return;
    const fresh: { boxId: string; name: string; param: string }[] = [];
    for (const b of boxes) {
      if (b.kind !== "math") continue;
      const results = resultsByBox.get(b.id) ?? [];
      const found = new Map<string, string>();
      b.text.split("\n").forEach((line, i) => {
        const f = plottable(line, results[i]);
        if (f) found.set(f[0], f[1]);
      });
      const known = knownFunctions.current.get(b.id);
      if (!known) {
        knownFunctions.current.set(b.id, new Set(found.keys()));
        continue;
      }
      for (const [name, param] of found) {
        if (known.has(name)) continue;
        if (autoPlot && b.id === activeId) fresh.push({ boxId: b.id, name, param });
        else known.add(name);
      }
    }
    if (fresh.length === 0) return;
    const timer = window.setTimeout(() => {
      for (const f of fresh) {
        knownFunctions.current.get(f.boxId)?.add(f.name);
        const plotted = boxes.some(
          (b) => b.kind === "plot" && parseSpec(b.text).traces.some((t) => t.replace(/\s/g, "").startsWith(`${f.name}(`)),
        );
        if (plotted) continue;
        const done = plotFunction(f.boxId, f.name, f.param, true);
        if (!done) continue;
        setToast({
          text: `Plotted ${f.name}(${f.param}) under the box (File ▾ Auto-plot turns this off)`,
          action: {
            label: "Undo",
            run: () => {
              setBoxes((bs) =>
                bs.filter((b) => b.id !== done.plotId).map((b) => (done.moved.includes(b.id) ? { ...b, y: b.y - done.room } : b)),
              );
              setToast(null);
            },
          },
        });
      }
    }, 1200);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ready, boxes, resultsByBox, activeId, autoPlot]);

  /**
   * A marker's "define": its position becomes a named value in the calculation above the plot
   * (`x₁ = 1.27[m]`, and `w(x₁) ==` for each curve), and the marker follows that name.
   */
  const defineMarker = (plotId: string, index: number) => {
    const plotBox = boxes.find((b) => b.id === plotId);
    if (!plotBox) return;
    const spec = parseSpec(plotBox.text);
    const mk = spec.markers[index];
    if (!mk?.at.trim()) return;
    const ordered = readingOrder(boxes);
    const target = ordered
      .slice(0, ordered.findIndex((b) => b.id === plotId))
      .filter((b) => b.kind === "math")
      .at(-1);
    if (!target) {
      setToast({ text: "Add a calculation above the plot first: the definition goes there." });
      return;
    }
    const taken = definedNames(sheetBoxes(boxes).map((b) => b.text).join("\n"));
    let k = 1;
    while (taken.has(`${spec.var}${subscript(k)}`)) k++;
    const name = `${spec.var}${subscript(k)}`;
    const lines = [
      `${name} = ${mk.at.trim()}`,
      ...spec.traces.map((t) => t.trim()).filter(Boolean).map((t) => `${substitute(t, spec.var, name)} ==`),
    ];
    const nextSpec = { ...spec, markers: spec.markers.map((m, i) => (i === index ? { ...m, at: name } : m)) };
    setBoxes((bs) =>
      bs.map((b) =>
        b.id === target.id
          ? { ...b, text: `${b.text.replace(/\n+$/, "")}\n${lines.join("\n")}` }
          : b.id === plotId
            ? { ...b, text: specText(nextSpec) }
            : b,
      ),
    );
    setToast({ text: `Defined ${name} in the calculation above the plot` });
  };

  const removeBox = (id: string) => {
    const index = boxes.findIndex((b) => b.id === id);
    if (index < 0) return;
    const box = boxes[index]!;
    setBoxes((bs) => bs.filter((b) => b.id !== id));
    setToast({
      text: "Box deleted",
      action: {
        label: "Undo",
        run: () => {
          setBoxes((bs) => [...bs.slice(0, index), box, ...bs.slice(index)]);
          setToast(null);
        },
      },
    });
  };

  /** Inserts a palette item into the last-used calculation box (or a new one). */
  const insertItem = (item: Item) => {
    // A proof cell or a text box written in last takes the symbol (calculations go on below).
    const field = lastField.current;
    if (field?.isConnected && !field.readOnly && !field.closest(".frame.math")) {
      field.focus();
      document.execCommand("insertText", false, item.insert.replace(CARET, ""));
      return;
    }
    let target = boxes.find((b) => b.id === activeId && b.kind === "math") ?? order.find((b) => b.kind === "math");
    if (!target) target = addBox("math");
    const id = target.id;
    const text = target.text;
    const el = editors.current.get(id);
    const s = el?.selectionStart ?? text.length;
    let e = el?.selectionEnd ?? text.length;
    let insert = item.insert;
    if (item.line) {
      const atLineStart = s === 0 || text[s - 1] === "\n";
      insert = `${atLineStart ? "" : "\n"}${insert}\n`;
      e = s;
    } else if (item.template && e > s) {
      insert = insert.replace(HOLE, text.slice(s, e));
    } else if (insert.includes(CARET) && e > s) {
      insert = insert.replace(CARET, text.slice(s, e));
    }
    const caretAt = insert.includes(CARET) ? insert.indexOf(CARET) : insert.length;
    insert = insert.replace(CARET, "");
    // A template selects its first empty box, so typing fills it.
    const hole = item.template ? insert.indexOf(HOLE) : -1;
    update(id, { text: text.slice(0, s) + insert + text.slice(e) });
    const [from, to] = hole >= 0 ? [s + hole, s + hole + 1] : [s + caretAt, s + caretAt];
    requestAnimationFrame(() => {
      const target = editors.current.get(id);
      target?.focus();
      target?.setSelectionRange(from, to);
    });
  };

  let [inkRight, inkBottom] = [0, 0];
  for (const st of ink) for (const [x, y] of st.pts) [inkRight, inkBottom] = [Math.max(inkRight, x), Math.max(inkBottom, y)];
  const width = Math.max(1100, inkRight + 400, ...boxes.map((b) => b.x + b.w + 400));
  const height = Math.max(900, inkBottom + 500, ...boxes.map((b) => b.y + estimateHeight(b) + 500));

  return (
    <div className="app">
      <header>
        <div className="brand">
          <button className="skip-link" onClick={() => (document.querySelector<HTMLElement>(".canvas .frame textarea, .canvas .frame [tabindex='0']") ?? document.getElementById("page"))?.focus()}>
            Skip to the page
          </button>
          <span className="logo" aria-hidden="true">∑</span>
          <span className="name">MathForge</span>
          <span className="history-buttons">
            <button className="ghost" title={historySize.undo ? `Undo ${historySize.undo} (Ctrl+Z)` : "Undo (Ctrl+Z)"} aria-label="Undo" disabled={historySize.past === 0} onClick={undoPage}>
              ↶
            </button>
            <button className="ghost" title={historySize.redo ? `Redo ${historySize.redo} (Ctrl+Y)` : "Redo (Ctrl+Y)"} aria-label="Redo" disabled={historySize.future === 0} onClick={redoPage}>
              ↷
            </button>
          </span>
          <div className="file" onMouseDown={(e) => e.stopPropagation()}>
            <button className={fileMenu ? "on" : ""} {...fileM.trigger}>
              File <span className="caret" aria-hidden="true">▾</span>
            </button>
            {fileMenu && (
              <div className="file-menu" aria-label="File" {...fileM.menu}>
                <button role="menuitem" onClick={() => { setFileMenu(false); newPage(); }}>New page</button>
                <button role="menuitem" onClick={() => void openFile()}>Open… <kbd>Ctrl+O</kbd></button>
                <button role="menuitem" onClick={() => void saveFile(false)}>Save <kbd>Ctrl+S</kbd></button>
                <button role="menuitem" onClick={() => void saveFile(true)}>Save as… <kbd>Ctrl+Shift+S</kbd></button>
                <button
                  role="menuitemcheckbox"
                  aria-checked={autoPlot}
                  title="Typing a function such as w(x) = … puts a plot of it under the box"
                  onClick={() => {
                    setFileMenu(false);
                    setAutoPlot(!autoPlot);
                  }}
                >
                  {autoPlot ? "✓ " : ""}Auto-plot new functions
                </button>
                {aiStatus === "closed" ? (
                  <button
                    role="menuitem"
                    title="Let an AI assistant work on this page: run lemma mcp --attach and paste the address it prints"
                    onClick={() => {
                      setFileMenu(false);
                      const url = window.prompt("Paste the address that lemma mcp --attach printed (ws://127.0.0.1:…):");
                      if (url) linkAi(url);
                    }}
                  >
                    Connect AI client…
                  </button>
                ) : (
                  <button
                    role="menuitem"
                    onClick={() => {
                      setFileMenu(false);
                      aiClose.current?.();
                    }}
                  >
                    Disconnect AI client
                  </button>
                )}
                <button
                  role="menuitem"
                  onClick={() => {
                    setFileMenu(false);
                    // Let the menu close before the print dialog takes over.
                    requestAnimationFrame(() => window.print());
                  }}
                >
                  Print / Save as PDF… <kbd>Ctrl+P</kbd>
                </button>
              </div>
            )}
          </div>
          <input
            className="title"
            value={title}
            aria-label="Notebook title"
            onChange={(e) => setTitle(e.target.value)}
            spellCheck={false}
          />
          <span className={`dirty${dirty ? " on" : ""}`} title={dirty ? "Unsaved changes" : "Saved"}>
            {dirty ? "● not saved" : fileHandle ? "saved" : ""}
          </span>
          <input
            ref={fileInput}
            type="file"
            accept=".lemma"
            hidden
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) void loadFile(f, null);
              e.target.value = "";
            }}
          />
        </div>
        <div className="controls">
          <div className="add">
            <button onClick={() => addBox("math")} title="Add a calculation box">+ Calculation</button>
            <button onClick={() => addBox("text")} title="Add a text box (Markdown)">+ Text</button>
            <button onClick={() => addBox("plot")} title="Add a plot (graph of a function)">+ Plot</button>
            <button onClick={() => addBox("geometry")} title="Add a geometry figure (points, segments, circles; drag them)">+ Figure</button>
            <button onClick={() => addBox("proof")} title="Add a two-column proof about the figure above">+ Proof</button>
            <button
              className={`write-toggle${inkMode ? " on" : ""}`}
              aria-pressed={!!inkMode}
              onClick={() => setInkMode(inkMode ? null : "pen")}
              title="Write by hand on the page: pen, highlighter, eraser (Esc when done)"
            >
              ✎ Write
            </button>
          </div>
          <label>
            Units
            <select value={units} onChange={(e) => setUnits(e.target.value as UnitSystem)}>
              <option value="SI">SI</option>
              <option value="SI-mm">SI (mm, MPa)</option>
              <option value="US">US customary</option>
            </select>
          </label>
          <div className="segmented" role="group" aria-label="Mode">
            {(["student", "engineer"] as const).map((m) => (
              <button key={m} className={mode === m ? "on" : ""} aria-pressed={mode === m} onClick={() => setMode(m)}>
                {m === "student" ? "Student" : "Engineer"}
              </button>
            ))}
          </div>
          <button
            className={`exam-toggle${exam ? " on" : ""}${examLock ? " locked" : ""}`}
            aria-pressed={exam}
            title={
              examLock
                ? "Exam mode is locked by a teacher: click to unlock it with the password"
                : "Exam mode (for a teacher): turns off the working lines, unit-conversion chains and ✓ / ✗ checks, and is saved with the page"
            }
            onClick={() => (examLock && !session ? setLockDialog("unlock") : examLock ? (setExamLock(undefined), setToast({ text: "Exam mode is unlocked" })) : setExam(!exam))}
          >
            Exam{examLock ? " 🔒" : ""}
          </button>
          {exam && !examLock && (
            <button
              className="ghost lock-exam"
              title="Lock Exam mode with the teacher password, so students can't turn it off or change answer boxes"
              onClick={() =>
                asTeacher("Locking Exam mode uses the teacher password: students can't turn Exam mode off or change answer boxes without it.", (_s, t) => {
                  setExamLock(lockFrom(t));
                  // Handing the device to a student comes next: the teacher is signed out.
                  setSession(null);
                  setToast({ text: "Exam mode is locked: the teacher password is needed to turn it off. You are signed out as the teacher." });
                })
              }
            >
              Lock…
            </button>
          )}
          <div className="file teacher-menu" onMouseDown={(e) => e.stopPropagation()}>
            <button
              className={`ghost${session ? " on" : ""}`}
              title="Teacher tools: sign in, sign and lock the page, export the student version"
              {...teacherM.trigger}
            >
              Teacher{session ? " ✓" : ""} <span className="caret" aria-hidden="true">▾</span>
            </button>
            {teacherMenu && (
              <div className="file-pop" aria-label="Teacher" {...teacherM.menu}>
                {session ? (
                  <button
                    role="menuitem"
                    onClick={() => {
                      setTeacherMenu(false);
                      setSession(null);
                      setToast({ text: "Signed out: answer settings, locked boxes and sealed guides are closed again" });
                    }}
                  >
                    Sign out as teacher
                  </button>
                ) : (
                  <button
                    role="menuitem"
                    onClick={() => {
                      setTeacherMenu(false);
                      asTeacher(
                        teacher
                          ? "Sign in to change answers and locked boxes, read guided answers and sign the page."
                          : "Set the teacher password for this page. It locks Exam mode, seals guided answers and signs the page.",
                        () => setToast({ text: "Signed in as the teacher" }),
                      );
                    }}
                  >
                    {teacher ? "Sign in as teacher…" : "Set a teacher password…"}
                  </button>
                )}
                <button
                  role="menuitem"
                  onClick={() => {
                    setTeacherMenu(false);
                    asTeacher("Signing locks the problem boxes and records what you set, so changes made outside the app show.", signPage);
                  }}
                >
                  Sign and lock the page…
                </button>
                <button role="menuitem" disabled={!boxes.some((b) => b.answer) && !teacher} onClick={() => void exportStudent()}>
                  Export student version…
                </button>
              </div>
            )}
          </div>
          {!session && boxes.some((b) => b.answer) && (
            <button className="ghost submit-answers" title="Hand in: checks the answers kept for Submit, and records when (later changes show)" onClick={() => void submit()}>
              Submit
            </button>
          )}
          {(mode === "engineer" || secondary !== "auto") && (
            <label title="Each result also in a second unit system: 50 MPa (7252 psi)">
              2nd units
              <select value={secondary} onChange={(e) => setSecondary(e.target.value)}>
                <option value="auto">{mode === "engineer" ? (units === "US" ? "auto (SI)" : "auto (US)") : "auto (off)"}</option>
                <option value="US">US customary</option>
                <option value="SI">SI</option>
                <option value="SI-mm">SI (mm, MPa)</option>
                <option value="none">off</option>
              </select>
            </label>
          )}
          <div className="segmented view-toggle" role="group" aria-label="Show calculations as">
            {(["math", "text"] as const).map((v) => (
              <button
                key={v}
                className={view === v ? "on" : ""}
                aria-pressed={view === v}
                title={v === "math" ? "Show calculations as textbook math (the line you edit stays text)" : "Show calculations as typed"}
                onClick={() => setView(v)}
              >
                {v === "math" ? "Math" : "Text"}
              </button>
            ))}
          </div>
          <label>
            Page
            <select value={page} onChange={(e) => setPage(e.target.value as PageStyle)}>
              <option value="grid">Grid</option>
              <option value="lines">Lines</option>
              <option value="blank">Blank</option>
            </select>
          </label>
          <label>
            Example
            <select
              value=""
              onChange={(e) => {
                const ex = EXAMPLES.find((x) => x.name === e.target.value);
                if (ex && confirmDiscard()) replacePage({ title: ex.name, boxes: fromSeeds(ex.boxes) }, null, freshCarry(), false);
              }}
            >
              <option value="" disabled>
                Load…
              </option>
              {EXAMPLES.map((ex) => (
                <option key={ex.name}>{ex.name}</option>
              ))}
            </select>
          </label>
          <button
            className={`ghost${showInputs ? " on" : ""}`}
            title="Every input of the page (L = 2.5 m) as a field with a slider"
            onClick={() => {
              setShowInputs(!showInputs);
              setShowReview(false);
            }}
          >
            Inputs
          </button>
          {(drafts.length > 0 || aiStatus !== "closed") && (
            <button
              className={`ghost review-toggle${showReview ? " on" : ""}${drafts.length > 0 ? " pending" : ""}`}
              title={`Boxes an AI assistant wrote, to accept or reject${aiStatus === "connected" ? " (an AI client is connected)" : ""}`}
              onClick={() => {
                setShowReview(!showReview);
                setShowInputs(false);
              }}
            >
              {aiStatus === "connected" && <span className="ai-dot" aria-label="AI client connected" />}
              Review{drafts.length > 0 ? ` (${drafts.length})` : ""}
            </button>
          )}
          <button className="ghost" onClick={() => setHelp(!help)}>
            {help ? "Hide help" : "Help"}
          </button>
        </div>
      </header>
      {inkMode && (
        <div className="ink-bar" role="toolbar" aria-label="Handwriting">
          <span className="ink-group" role="group" aria-label="Tool">
            {(
              [
                ["pen", "✎ Pen"],
                ["highlighter", "▮ Highlighter"],
                ["eraser", "⌫ Eraser"],
              ] as const
            ).map(([m, name]) => (
              <button key={m} className={`ink-tool${inkMode === m ? " on" : ""}`} aria-pressed={inkMode === m} onClick={() => setInkMode(m)}>
                {name}
              </button>
            ))}
          </span>
          <span className="ink-group" role="group" aria-label="Color">
            {PEN_COLORS.map((c) => (
              <button
                key={c.value}
                className={`ink-swatch${penColor === c.value ? " on" : ""}`}
                aria-pressed={penColor === c.value}
                aria-label={c.name}
                title={c.name}
                style={{ background: c.value }}
                onClick={() => {
                  setPenColor(c.value);
                  if (inkMode !== "pen") setInkMode("pen");
                }}
              />
            ))}
          </span>
          <span className="ink-group" role="group" aria-label="Width">
            {PEN_WIDTHS.map((w) => (
              <button key={w.value} className={`ink-width${penWidth === w.value ? " on" : ""}`} aria-pressed={penWidth === w.value} aria-label={w.name} title={w.name} onClick={() => setPenWidth(w.value)}>
                <span style={{ height: w.value * 2 }} />
              </button>
            ))}
          </span>
          <span className="ink-group">
            <button className="ghost" onClick={undoInk} disabled={!inkPast.current.length} title="Undo the last stroke (Ctrl+Z)">
              Undo stroke
            </button>
            <button
              className="ghost"
              disabled={!ink.length}
              onClick={() => {
                if (window.confirm("Erase all the handwriting on this page?")) setInk([]);
              }}
            >
              Clear all
            </button>
            <button onClick={() => setInkMode(null)} title="Stop writing (Esc)">
              Done
            </button>
          </span>
        </div>
      )}
      {exam && (
        <div className="exam-banner" role="status">
          <b>Exam mode.</b> Working lines, unit-conversion chains and ✓ / ✗ checks are off, and the result of a formula you continue with <code>=</code> or <code>⇔</code> lines stays hidden. Results of calculations still show.
        </div>
      )}

      {verification.state !== "unsigned" && (
        <div className={`sign-banner ${verification.state}`} role="status">
          {verification.state === "ok" && (
            <>
              ✓ Signed by the teacher{verification.mine ? " (your key)" : ""} · key {verification.fingerprint}
            </>
          )}
          {verification.state === "changed" && (
            <>
              ⚠ <b>Changed since the teacher locked it:</b> {verification.changed.map(partLabel).join(", ")}.
              {session && teacher && (
                <button className="sign-again" onClick={() => void signPage(session, teacher)}>
                  Sign again
                </button>
              )}
            </>
          )}
          {verification.state === "invalid" && <>⚠ The teacher's signature does not match: this file was edited outside the app.</>}
        </div>
      )}
      {submissions?.length ? (
        <div className={`submit-banner${changedAfterSubmit ? " changed" : ""}`} role="status">
          Submitted {new Date(submissions[submissions.length - 1]!.at).toLocaleString()}
          {changedAfterSubmit ? " · ⚠ changed after submission" : ""}
        </div>
      ) : null}

      <nav className="palette" aria-label="Insert">
        {SHELVES.map((shelf) => (
          <div className="shelf" key={shelf.label}>
            <span className="shelf-label">{shelf.label}</span>
            {shelf.menus.map((m) => (
              <PaletteMenu key={m.label} menu={m} onInsert={insertItem} />
            ))}
          </div>
        ))}
      </nav>

      {failure && <div className="banner error">Engine failed to load: {failure}</div>}
      {!ready && !failure && <div className="banner">Loading engine…</div>}

      <main className={[help ? "with-help" : "", showInputs || showReview ? "with-inputs" : ""].join(" ").trim()}>
        <div
          className="scroller"
          onDragOver={(e) => {
            if ([...e.dataTransfer.items].some((i) => i.kind === "file")) e.preventDefault();
          }}
          onDrop={(e) => {
            const f = [...e.dataTransfer.files].find((x) => /\.lemma$/i.test(x.name));
            if (!f) return;
            e.preventDefault();
            if (confirmDiscard()) void loadFile(f, null);
          }}
        >
          <div
            id="page"
            tabIndex={-1}
            aria-label="Page"
            className={`canvas page-${page}`}
            style={{ width: `max(100%, ${width}px)`, height }}
            onDoubleClick={(e) => {
              if (e.target !== e.currentTarget) return;
              const rect = e.currentTarget.getBoundingClientRect();
              addBox("math", { x: e.clientX - rect.left - 20, y: e.clientY - rect.top - 14 });
            }}
            onClick={(e) => {
              // Click the page, then type: a calculation starts there (as on paper).
              if (e.target !== e.currentTarget) return;
              const rect = e.currentTarget.getBoundingClientRect();
              setPageCursor({ x: snap(e.clientX - rect.left - 20), y: snap(e.clientY - rect.top - 14) });
              setActiveId(null);
              e.currentTarget.focus({ preventScroll: true });
            }}
            onKeyDown={(e) => {
              if (e.target !== e.currentTarget) return;
              if (e.key === "Escape") setPageCursor(null);
              else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey && e.key !== " ") {
                e.preventDefault();
                addBox("math", pageCursor ?? undefined, e.key);
              }
            }}
            onBlur={(e) => {
              if (e.target === e.currentTarget) setPageCursor(null);
            }}
          >
            <InkLayer
              strokes={ink}
              mode={inkMode}
              color={inkMode === "highlighter" ? HIGHLIGHTER_COLOR : penColor}
              width={penWidth}
              onAdd={(st) => setInk([...ink, { ...st, id: ulid() }])}
              onErase={(ids) => setInk(ink.filter((st) => !ids.includes(st.id)))}
            />
            {pageCursor && <div className="page-cursor" style={{ left: pageCursor.x + 20, top: pageCursor.y + 14 }} aria-hidden="true" />}
            {boxes.length === 0 && (
              <div className="empty-hint">Click anywhere and type to write a calculation, or use + Calculation / + Text.</div>
            )}
            {boxes.map((b) => {
              const isMath = b.kind === "math";
              const results = resultsByBox.get(b.id) ?? [];
              const chars = isMath
                ? Math.max(...b.text.split("\n").map((l, i) => lineWidth(l, results[i])), 20)
                : 0;
              const label = isMath ? `Calculation ${calcNumber(b.id)}` : b.kind === "geometry" ? figureLabel(b.id) : kindLabel(b.kind);
              return (
                <Frame
                  key={b.id}
                  box={b}
                  label={label}
                  active={activeId === b.id}
                  width={isMath ? `max(${b.w}px, calc(${chars}ch + 60px))` : `${b.w}px`}
                  onMove={(x, y) => update(b.id, { x, y })}
                  onResize={(w) => update(b.id, { w })}
                  onDelete={() => removeBox(b.id)}
                  onActivate={() => setActiveId(b.id)}
                  onAccept={() => acceptDraft(b.id)}
                  onReject={() => rejectDraft(b.id)}
                  onSetAnswer={(b.kind === "math" || b.kind === "text") && !examLock && (!teacher || session) ? () => setAnswerFor(b.id) : undefined}
                  locked={!!b.locked && !session}
                  onToggleFrame={b.kind === "math" || b.kind === "text" ? () => update(b.id, { framed: !b.framed }) : undefined}
                >
                  {isMath ? (
                    <>
                    <MathEditor
                      view={view}
                      readOnly={!!b.locked && !session}
                      text={b.text}
                      results={results}
                      onChange={(text) => update(b.id, { text })}
                      onPlot={(name, param) => plotFunction(b.id, name, param)}
                      onFocus={() => setActiveId(b.id)}
                      marks={marksByBox.get(b.id)}
                      flashing={flashingByBox.get(b.id)}
                      onActiveLine={(line) =>
                        setFocusLine((f) => (line === null ? (f?.box === b.id ? null : f) : { box: b.id, line }))
                      }
                      why={(line) => why(b.id, line)}
                      showSteps={mode === "student"}
                      register={(el) => {
                        if (el) editors.current.set(b.id, el);
                        else editors.current.delete(b.id);
                      }}
                    />
                    {b.answer && strip(b)}
                    </>
                  ) : b.kind === "geometry" ? (
                    <GeometryBox
                      figure={parseFigure(b.text)}
                      width={b.w - 2}
                      readOnly={!!b.locked && !session}
                      highlight={geoHighlight?.figure === b.id ? geoHighlight.ids : undefined}
                      onChange={(f) => update(b.id, { text: figureText(f) })}
                      onRename={(from, to) => renameInProofs(b.id, from, to)}
                    />
                  ) : b.kind === "proof" ? (
                    <ProofBox
                      proof={parseProof(b.text)}
                      figure={figureOf(b) ? parseFigure(figureOf(b)!.text) : null}
                      figures={figures}
                      defaultFigure={nearestFigure(b)?.id ?? null}
                      checking={mode === "student" && !exam}
                      readOnly={!!b.locked && !session}
                      onChange={(p) => update(b.id, { text: proofText(p) })}
                      onHighlight={(ids) => setGeoHighlight(ids && figureOf(b) ? { figure: figureOf(b)!.id, ids } : null)}
                    />
                  ) : b.kind === "plot" ? (
                    <PlotBox
                      spec={parseSpec(b.text)}
                      result={plots.get(b.id) ?? null}
                      width={b.w - 2}
                      onChange={(spec) => update(b.id, { text: specText(spec) })}
                      compute={plotCompute.get(b.id)}
                      onDefine={(i) => defineMarker(b.id, i)}
                    />
                  ) : (
                    <>
                      <TextBox
                        text={b.text}
                        editing={editingText === b.id}
                        locked={!!b.locked && !session}
                        onEdit={() => setEditingText(b.id)}
                        onDone={() => setEditingText(null)}
                        onChange={(text) => update(b.id, { text })}
                      />
                      {b.answer && strip(b)}
                    </>
                  )}
                </Frame>
              );
            })}
          </div>
        </div>

        {answerFor && (
          <AnswerDialog
            boxKind={boxes.find((b) => b.id === answerFor)?.kind === "text" ? "text" : "math"}
            name={answerNameFor(answerFor)}
            existing={boxes.find((b) => b.id === answerFor)?.answer}
            guideSteps={(() => {
              const g = boxes.find((b) => b.id === answerFor)?.answer?.guide;
              return g ? (g.steps ?? guideSteps.get(answerFor) ?? null) : null;
            })()}
            teacher={!teacher ? "none" : session ? "open" : "locked"}
            onSave={(spec, confirmed) => saveAnswer(answerFor, spec, confirmed)}
            onRemove={() => {
              update(answerFor, { answer: undefined });
              setAnswerFor(null);
            }}
            onCancel={() => setAnswerFor(null)}
          />
        )}
        {lockDialog && (
          <PasswordDialog
            mode="unlock"
            onCancel={() => setLockDialog(null)}
            onDone={async (pw) => {
              if (!examLock || !(await opensLock(examLock, pw))) return "That is not the password.";
              setExamLock(undefined);
              // The Exam lock and the teacher password are the same: the teacher is signed in too.
              if (teacher) {
                const s = await unlockTeacher(teacher, pw);
                if (s) setSession(s);
              }
              setToast({ text: "Exam mode is unlocked" });
              setLockDialog(null);
              return null;
            }}
          />
        )}
        {passwordAsk && (
          <PasswordDialog
            mode={teacher ? "unlock" : "set"}
            title={teacher ? "Teacher password" : "Set a teacher password"}
            hint={`${passwordAsk.hint}${teacher ? "" : " There is no way to recover it."}`}
            submit={teacher ? "Sign in" : "Set password"}
            onCancel={() => setPasswordAsk(null)}
            onDone={async (pw) => {
              const who = await teacherWith(pw);
              if (typeof who === "string") return who;
              setPasswordAsk(null);
              await passwordAsk.then(who.s, who.t);
              return null;
            }}
          />
        )}
        {codeFor && (
          <CodeDialog
            onCancel={() => setCodeFor(null)}
            onDone={async (code) => {
              const g = boxes.find((b) => b.id === codeFor)?.answer?.guide;
              const steps = g ? await openGuide(g, { code }) : null;
              if (!steps) return "That code does not open this guided answer.";
              updateAnswer(codeFor, (a) => (a.guide ? { ...a, guide: { ...a.guide, steps } } : a));
              setCodeFor(null);
              return null;
            }}
          />
        )}
        {notice && (
          <NoticeDialog title={notice.title} onClose={() => setNotice(null)}>
            {notice.body}
          </NoticeDialog>
        )}
        {showReview && (
          <ReviewPanel
            drafts={drafts}
            linked={aiStatus === "connected"}
            onShow={showBox}
            onAccept={acceptDraft}
            onReject={rejectDraft}
            onAcceptAll={() => setBoxes((bs) => bs.map((b) => (isDraft(b) ? accepted(b) : b)))}
            onClose={() => setShowReview(false)}
          />
        )}
        {showInputs && (
          <InputsPanel
            inputs={inputList}
            onSet={(input, value) => {
              const box = boxes.find((b) => b.id === input.box);
              if (box) update(box.id, { text: replaceInLine(box.text, input.line, input.number.start, input.number.end, value) });
            }}
            onShow={(input) => showLine(input.box, input.line)}
            onClose={() => setShowInputs(false)}
          />
        )}
        {help && (
          <aside className="help" tabIndex={0} aria-label="Help">
            <h2>The page</h2>
            <ul>
              <li><b>Click anywhere on the page and type</b> to write a calculation there (a red + shows where); <b>+ Calculation</b> / <b>+ Text</b> add boxes too. Calculations and text sit on the page with the grid showing through; <b>▢</b> on a box's bar gives it a frame and a background (saved with the page).</li>
              <li>Drag a box by its top bar; drag its right edge to resize; <b>×</b> deletes (with Undo).</li>
              <li>Calculations are read top to bottom, then left to right, so a box can use names from boxes above or to its left.</li>
              <li>Text boxes use Markdown: <code># heading</code>, <code>**bold**</code>, <code>*italic*</code>, <code>- list</code>.</li>
              <li><b>Plots:</b> click <b>📈 plot</b> next to a function such as <code>w(x) = …</code>, or use <b>+ Plot</b>. The range can use names (<code>0</code> to <code>L</code>) and follows them; units are on the axes. Several curves: separate them with <code>;</code>. Point at a curve to read values. <b>+ limit line</b> draws e.g. <code>L/250</code> and tells you where a curve reaches it; <b>+ marker</b> labels the curve at a point, e.g. <code>L</code>; <kbd>Shift</kbd>+click on a plot drops one, and <b>define</b> turns its position into a value such as <code>x₁ = 1.25[m]</code> in the calculation above. A new function you type is plotted under its box after a moment (<b>File ▾ Auto-plot</b> turns this off for the page; it is saved with it).</li>
              <li><b>Figures:</b> <b>+ Figure</b> adds a sketch. Pick a tool: <b>•</b> point (on a line or circle it stays on it; on a crossing it is the intersection), segment, line, ray, circle, polygon (click the first point again to close it), midpoint, parallel, perpendicular, perpendicular bisector, <b>∠</b> angle (arm, vertex, arm), and marks: ticks and arcs for congruent parts (click again for more), the right-angle mark, parallel arrows. With <b>↖</b>, drag a point and what is built on it follows; drag the background to pan. Click a part to rename it or delete it. <b>📏</b> measures a segment, angle, circle or polygon into the calculator as <code>AB</code>, <code>m∠ABC</code> (in degrees), <code>r_O</code> or <code>area_ABC</code>: calculations below the figure use them and follow a drag (<code>m∠ABC == °</code> shows degrees).</li>
              <li><b>Constraints:</b> the second group of figure tools keeps the figure as you want it while you drag. <b>H</b> horizontal and <b>V</b> vertical (click a segment or line), <b>⊥</b> perpendicular and <b>∥</b> parallel (click two), <b>=</b> equal length (click two segments), <b>📌</b> fix a point (click it again to free it). <b>|↔|</b> dimension: click a segment, a circle or an angle, or two points, and type its size (<code>5 cm</code>, <code>25 mm</code>, <code>60°</code>); click the value on the figure to change it. A constraint that can't hold with the others is refused, with the ones it conflicts with. The list under the figure shows them all: click a value to change it, × to remove one.</li>
              <li><b>Handwriting:</b> <b>✎ Write</b> lets you write and draw on the page with a pen, a finger or the mouse. Pick <b>Pen</b>, <b>Highlighter</b> or <b>Eraser</b> (it takes away the strokes it touches), a colour and a width. Ctrl+Z takes back a stroke; <b>Done</b> or Esc stops writing, so clicks reach the page again. With a stylus, a hand resting on the screen is ignored. The ink is saved with the page, printed and exported; it stays ink (it is not turned into math).</li>
              <li><b>Labels and notes:</b> drag a point's label away from a line that hides it (or select the part and press Alt+arrows); <b>label back</b> returns it. Click a segment, angle, circle or polygon and write at it in the box under the figure: <code>50</code> at an angle shows <code>50°</code>, or write <code>x</code>, <code>2x + 5</code>, <code>7 cm</code>. Tick <b>size</b> to write its size on the figure; it follows a drag.</li>
              <li><b>Proofs:</b> <b>+ Proof</b> adds a two-column proof about the figure above it: Given, Prove, and numbered steps, each with a reason (a Given item, a theorem, a restated step, or your own words). While the caret is in a proof cell or a calculation, click a part of the figure to write its name there (<code>AB</code>, <code>∠ABC</code>, <code>△ABC</code>). Symbols: <b>Math ▾ Geometry</b> has △ ∠ m∠ ⊙ ° ≅ ∼ ∥ ⊥, and in a proof cell typing turns <code>~=</code> into ≅, <code>||</code> into ∥, <code>_|_</code> into ⊥, <code>&lt;A</code> or <code>angle A</code> into ∠A, <code>tri A</code> into △A and <code>30 deg</code> into 30°. Write statements like <code>AB ≅ CD</code>, <code>∠ABC ≅ ∠DEF</code>, <code>△ABC ≅ △DEF</code>, <code>AB ∥ CD</code> (or <code>||</code>), <code>AB ⊥ CD</code>, <code>M is the midpoint of AB</code>, <code>∠ABC is a right angle</code>. In Student mode <b>Check</b> marks each step: ✓ checks out, <b>?</b> can't be checked (own words, a name not in the figure, or a figure that only looks right), ✗ certainly wrong; click a mark for a hint, then <b>Why?</b>, then <b>Show me</b> on the figure. Exam mode checks nothing. <b>Paragraph</b> writes the proof as prose.</li>
              <li><b>Keyboard:</b> <b>Skip to the page</b> is the first Tab stop. Menus open with <kbd>Enter</kbd> or <kbd>↓</kbd>; arrows move, <kbd>Escape</kbd> closes. A text box: <kbd>Enter</kbd> edits, <kbd>Escape</kbd> leaves. A box's grip <b>⠿</b>: arrows move it (<kbd>Shift</kbd>: further); its right edge: <kbd>←</kbd> <kbd>→</kbd> resize. A figure: arrows walk its parts and say each one, <kbd>Shift</kbd>+arrows move a point, <kbd>Enter</kbd> writes the part in the line you were writing, <kbd>M</kbd> measures, <kbd>Delete</kbd> deletes. A screen reader hears each line's result when you stop typing.</li>
              <li><b>Undo / redo:</b> <kbd>Ctrl+Z</kbd> and <kbd>Ctrl+Y</kbd> (or ↶ ↷) step through every change of the page, also in text boxes. A burst of typing, a drag or a slider move is one step; hover ↶ to see what it undoes.</li>
              <li><b>AI assistants:</b> run <code>lemma mcp --attach</code> and paste the address it prints into <b>File ▾ Connect AI client…</b>; the assistant then works on this page (it is <code>live.lemma</code> to it). What it writes appears at once as an <b>AI draft</b>, and each change is one step of Undo. <b>Review</b> lists the drafts: <b>Accept</b> keeps one, <b>Reject</b> removes a box it added or puts back the text it replaced.</li>
              <li><b>Exam</b> (for a teacher, next to Student / Engineer): turns off the working lines, unit-conversion chains and ✓ / ✗ checks, and is saved with the page, so a test is the student's own work. Results still show. <b>Lock…</b> sets a password: Exam mode then stays on, and answer boxes can't be changed, until it is given.</li>
              <li><b>Answer boxes</b> (for a teacher): on a calculation box, <b>Answer…</b> sets the name the student defines and the expected value, e.g. <code>12.5 kN</code>, checked to 3 significant figures in any unit of the right kind, with an optional number of tries. The student presses <b>Check</b> under the box. The answer is kept only as a slow hash, so it can't be read from the file. <i>A formula</i>: the student defines a function (<code>f(x) = …</code>) and any equal formula is right, units included. <i>A choice</i> (also on a text box): the student picks an option. <b>Check only when the student presses Submit</b> keeps the verdicts until <b>Submit</b>.</li>
              <li><b>Guided answers</b>: steps written in the answer dialog, which the student opens one at a time, always, after some tries, after a correct answer, or with a release code you give out (then they are sealed in the file and can't be read without the code, the right answer or the teacher password).</li>
              <li><b>Teacher ▾</b>: sign in with the teacher password (or set one); <b>Sign and lock the page</b> makes every box that is not an answer box read-only for students and signs the page, so a change made with another program shows as <i>changed since the teacher locked it</i>; <b>Export student version…</b> writes the copy to hand out, without your keys and hidden guides. Students press <b>Submit</b> to hand in: later changes show.</li>
              <li><b>What if:</b> <b>Inputs</b> lists every typed value (<code>L = 2.5 m</code>) with a field and a slider (↑/↓ and Ctrl+wheel step it); <kbd>Alt</kbd>+drag on a number in a calculation changes it live. Results that change flash, and a pill counts them. With the caret on a line, the lines it depends on are marked blue and the ones that depend on it orange; a result's ▾ menu has <b>Why this value?</b></li>
              <li><b>Solve and integrate:</b> <code>root(w(x) = L/250, x, 0, L)</code> finds where an equation holds (without the range: near the value of <code>x</code> above). A block <code>solve a ≈ 5 m/s², t:</code> followed by indented equations solves several at once. <code>∫_0^L q(x) dx</code>, <code>Σ_{"{k=1}"}^{"{10}"} k²</code> and <code>d/dx(w(x))</code> work with units. A derivative has <b>▸ steps</b> too: the definition of <code>w</code> put in, then the sum, product, quotient, power and chain rules one at a time, each checked against the value.</li>
            </ul>
            <h2>Writing calculations</h2>
            <table>
              <tbody>
                <tr><td><code>F = 12.5[kN]</code></td><td>define; units go in <b>[ ]</b></td></tr>
                <tr><td><code>σ = F / A</code></td><td>define with a formula</td></tr>
                <tr><td><code>F / A ==</code></td><td>show a result</td></tr>
                <tr><td><code>F / A == kPa</code></td><td>in a unit (or use ▾); in Student mode a typed value shown in another unit gets the conversion written out: <code>12 in · 25.4 mm / 1 in</code></td></tr>
                <tr><td><code>F / A == 50 MPa</code></td><td>check an answer</td></tr>
                <tr><td><code>= 12.5 kN / 250 mm²</code></td><td>a step of your own working under a formula: in Student mode it gets ✓ or ✗ (with a hint), and the formula's result stays hidden; names not defined above are variables, so <code>(x + 1)²</code> then <code>= x² + 2x + 1</code> works too</td></tr>
                <tr><td><code>2x + 3 = 7</code></td><td>an equation in one name that is not defined, linear in it, is solved on its line: <code>⇒ x = 2</code>. Units work too (<code>σ·A = F == mm²</code>). <b>▸ steps</b> shows the working, each step checked by the engine (Student mode; in Engineer mode it is in the result's ▾ menu). Exam mode does not solve it; for <code>1/x</code>, <code>x³</code> or <code>sin x</code> use a <code>solve</code> block or <code>root(…)</code></td></tr>
                <tr><td><code>x² − 5x + 6 = 0</code></td><td>a quadratic is solved on its line too: <code>⇒ x = 2 or x = 3</code>. The steps factor it when the roots are whole numbers or fractions, otherwise use the quadratic formula; units work (<code>20 m = v·t − g·t²/2</code>). No real solution is an error that says why</td></tr>
                <tr><td><code>solve x, y:</code><br /><code>&nbsp;&nbsp;2x + 3y = 12</code><br /><code>&nbsp;&nbsp;x − y = 1</code></td><td>two linear equations: <code>x = 3, y = 2</code>, and the steps eliminate one unknown, solve for the other and put it back. Three equations go the same way through two new equations (4) and (5). Equations that say the same thing twice, or contradict each other, are an error instead of an answer. A quadratic in a solve block gives the root its guess leads to, and a note gives a guess for the other (<code>solve x ≈ 3:</code>)</td></tr>
                <tr><td><code>solve A:</code><br /><code>&nbsp;&nbsp;σ = F/A</code></td><td>a formula solved for one of its names: <code>⇒ A = F/σ</code>, one operation undone per step; <code>T = T_0·e^(−t/τ)</code> solved for t takes ln of both sides (<code>log</code>, <code>exp</code> and powers work too). The name must appear once. With the other names defined, the solve block gives the number and the steps lead to it</td></tr>
                <tr><td><code>diff(w(x), x) -&gt;</code></td><td>a symbolic answer: <code>expand(…)</code>, <code>factor(…)</code>, <code>simplify(…)</code>, <code>diff(…, x)</code>, <code>integrate(…, x)</code>, <code>solve(a = b, x)</code>, with units. The app marks the line; the <code>lemma</code> command line, the MCP server and exports answer it with SymPy (Python), and check every answer numerically. Exam mode answers none</td></tr>
                <tr><td><code>2x + 3 = 7</code><br /><code>⇔ 2x = 4</code></td><td>solving an equation step by step: each <code>⇔</code> line (or <code>&lt;=&gt;</code>) must have the same solutions as the line above; a step that loses or adds a solution is marked ✗ with a hint</td></tr>
                <tr><td><code>3 N</code>, <code>287 J/(kg·K)</code></td><td>a unit after a number and a space; it stays a unit even if you defined a name <code>m</code> (<code>r = 50 m</code> is metres). Written against the number, <code>3L</code> is 3·L. <code>2[m]</code> is always the unit</td></tr>
                <tr><td><code>x²</code>, <code>x₁</code></td><td>powers, subscripts</td></tr>
                <tr><td><code>σ_y</code> or <code>σ.y</code></td><td>a name with a subscript (σ<sub>y</sub>); the dot is how SMath writes it. <code>T_h_in</code> is T<sub>h,in</sub>. <b>Math ▾ Templates</b> has a subscript box, a subscript with a power, and common materials and mechanics symbols</td></tr>
                <tr><td><b>Math ▾ Templates</b></td><td>fraction, power, root… with boxes <code>□</code> to fill; <kbd>Tab</kbd> goes to the next box, and after the last one leaves the template</td></tr>
                <tr><td><code>f(x) = x² + 1</code></td><td>your own function</td></tr>
                <tr><td><code># note</code></td><td>a note line</td></tr>
              </tbody>
            </table>
            <h2>Good to know</h2>
            <ul>
              <li>Type <code>[</code> and <code>]</code> appears; select text and type <code>[</code> to wrap it.</li>
              <li>In <b>Math</b> view, the line you are typing shows a live preview underneath; <b>Text</b> view shows plain text everywhere.</li>
              <li>A name you defined wins over a unit: after <code>m = 3[kg]</code>, <code>2 m</code> means 2·m.</li>
              <li><code>gal</code>, <code>ton</code>, <code>BTU</code>, <code>hp</code>, <code>cal</code> need a choice: <code>galUS</code> / <code>galUK</code>, or set Units to US.</li>
              <li>Everything runs in this page; nothing is sent anywhere.</li>
            </ul>
            <h2>Messages</h2>
            <p className="help-lead">
              A result can carry a message, marked ✕ (no value), ! (check it) or i (a note). Click its code to come here. In
              Engineer mode messages are short, with the code; some warnings are errors (the value is withheld until the
              line is written unambiguously) and some notes are warnings. In Student mode each message says what to do.
            </p>
            {ready && (
              <table className="help-codes">
                <tbody>
                  {diagnosticCatalog().map((d) => (
                    <tr key={d.code} id={`help-${d.code}`} className={helpCode === d.code ? "found" : undefined}>
                      <td>
                        <code className={`code ${d.severity}`}>{d.code}</code>
                        {d.engineer !== d.severity && <div className="strict">Engineer: {d.engineer}</div>}
                      </td>
                      <td>{d.text}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            <h2>Files</h2>
            <ul>
              <li><b>File ▾ Save</b> (<kbd>Ctrl+S</kbd>) writes a <code>.lemma</code> file you can keep, copy and share. In Edge or Chrome, Save writes back to the same file.</li>
              <li><b>Open</b> (<kbd>Ctrl+O</kbd>), or drop a <code>.lemma</code> file onto the page.</li>
              <li>The page is also kept in this browser between visits, but files are the safe copy.</li>
              <li>The command line reads the same files: <code>lemma eval page.lemma</code>, <code>lemma check page.lemma</code>, and <code>lemma export page.lemma --to pdf</code> writes a PDF without a browser.</li>
              <li><b>Print / Save as PDF</b> (<kbd>Ctrl+P</kbd>) prints the page as a clean document; choose <i>Save as PDF</i> as the printer for a PDF file.</li>
            </ul>
          </aside>
        )}
      </main>

      {flash && flash.keys.length > 1 && (
        <button
          className="changed-pill"
          title="Show the next value that changed"
          onClick={() => {
            const key = flash.keys[pillAt % flash.keys.length]!;
            const i = key.lastIndexOf(":");
            showLine(key.slice(0, i), Number(key.slice(i + 1)));
            setPillAt(pillAt + 1);
            setFlash({ ...flash, at: Date.now() });
          }}
        >
          {flash.keys.length} values changed ↓
        </button>
      )}

      {/* Always present, so screen readers announce what appears in it. */}
      <div className="toast-region" role="status">
        {toast && (
          <div className="toast">
            {toast.text}
            {toast.action && <button onClick={toast.action.run}>{toast.action.label}</button>}
          </div>
        )}
      </div>

      <footer>
        Preview of the MathForge calculation engine{ready ? ` v${engineVersion()}` : ""} · runs offline
        in your browser · free and open source
      </footer>
      <PrintView
        title={title}
        rows={readingRows(boxes)}
        ink={ink}
        results={resultsByBox}
        plots={plots}
        units={units === "SI-mm" ? "SI (mm, MPa)" : units === "US" ? "US customary" : "SI"}
        mode={modeParam}
        version={ready ? engineVersion() : ""}
      />
    </div>
  );
}
