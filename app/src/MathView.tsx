// Renders the engine's display tree as textbook math with plain HTML + CSS (no math library):
// fractions with a bar, superscripts, subscripts, root signs, italic variables, upright units.
import type { ReactNode } from "react";
import type { PrettyNode } from "./engine";

function node(p: PrettyNode, key: number): ReactNode {
  if ("k" in p) return <span key={key} className={`m-${p.k}`}>{p.s}</span>;
  if ("row" in p) return <span key={key} className="m-row">{p.row.map(node)}</span>;
  if ("frac" in p) {
    return (
      <span key={key} className="m-frac">
        <span className="m-numer">{node(p.frac[0], 0)}</span>
        <span className="m-denom">{node(p.frac[1], 1)}</span>
      </span>
    );
  }
  if ("sup" in p) {
    return (
      <span key={key} className="m-supwrap">
        {node(p.sup[0], 0)}
        <sup className="m-sup">{node(p.sup[1], 1)}</sup>
      </span>
    );
  }
  if ("sub" in p) {
    return (
      <span key={key} className="m-subwrap">
        {node(p.sub[0], 0)}
        <sub className="m-sub">{node(p.sub[1], 1)}</sub>
      </span>
    );
  }
  if ("sqrt" in p) {
    return (
      <span key={key} className="m-sqrt">
        <span className="m-radical">√</span>
        <span className="m-radicand">{node(p.sqrt, 0)}</span>
      </span>
    );
  }
  if ("paren" in p) {
    return (
      <span key={key} className="m-paren">
        <span className="m-delim">(</span>
        {node(p.paren, 0)}
        <span className="m-delim">)</span>
      </span>
    );
  }
  return (
    <span key={key} className="m-paren">
      <span className="m-delim">|</span>
      {node(p.abs, 0)}
      <span className="m-delim">|</span>
    </span>
  );
}

export function MathView({ tree }: { tree: PrettyNode }) {
  return <span className="m-math">{node(tree, 0)}</span>;
}
