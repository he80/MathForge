// Example pages. Each is a set of boxes placed on the page (positions in pixels).
// Calculation boxes are read top to bottom, then left to right, so a box can use names
// defined in boxes above it or to its left.

import type { Figure } from "./geometry/figure";
import type { Proof } from "./geometry/proof";

/** Calculation, text, plot, geometry figure (SPEC-011 §2), two-column proof (SPEC-011 §5). */
export type BoxKind = "math" | "text" | "plot" | "geometry" | "proof";

export interface BoxSeed {
  kind: BoxKind;
  x: number;
  y: number;
  w?: number;
  text: string;
}

export interface Example {
  name: string;
  boxes: BoxSeed[];
}

export const EXAMPLES: Example[] = [
  {
    name: "Stress in a bar",
    boxes: [
      {
        kind: "text",
        x: 40,
        y: 30,
        w: 560,
        text: `## Stress in a bar
A bar carries a tensile force **F**. Find the normal stress **σ = F / A**.
Change F or A and every result updates.`,
      },
      {
        kind: "math",
        x: 40,
        y: 160,
        w: 560,
        text: `F = 12.5[kN]
A = 250[mm²]
σ = F / A

σ == psi
3[N] / 1[mm²] == kPa
F / A == 50 MPa`,
      },
      {
        kind: "text",
        x: 660,
        y: 160,
        w: 300,
        text: `### Tips
- \`==\` shows a result
- \`== kPa\` shows it in kPa, or use **▾**
- \`== 50 MPa\` checks an answer
- Drag boxes by their top bar
- Click the page and type for a new calculation`,
      },
    ],
  },
  {
    name: "Cantilever deflection",
    boxes: [
      {
        kind: "text",
        x: 40,
        y: 30,
        w: 820,
        text: `## Cantilever beam with an end load
The box on the right uses the inputs from the box on the left: boxes are read top to bottom, then left to right.`,
      },
      {
        kind: "math",
        x: 40,
        y: 150,
        w: 360,
        text: `# Inputs
L = 2.5[m]
P = 10[kN]
E = 200[GPa]
I = 8.33e6[mm^4]`,
      },
      {
        kind: "math",
        x: 460,
        y: 150,
        w: 420,
        text: `# Results
δ = P·L³ / (3·E·I) == mm
M = P·L == kN·m
δ / L ==`,
      },
      {
        kind: "text",
        x: 460,
        y: 330,
        w: 420,
        text: `> Change **L** in the Inputs box and watch δ, M and the curve update.`,
      },
      {
        kind: "math",
        x: 40,
        y: 440,
        w: 840,
        text: `# Deflection along the beam
w(x) = P·x²·(3L − x) / (6·E·I)`,
      },
      {
        kind: "plot",
        x: 40,
        y: 580,
        w: 840,
        text: JSON.stringify({
          traces: ["w(x)"],
          var: "x",
          from: "0",
          to: "L",
          xUnit: "",
          yUnit: "",
          y2Unit: "",
          refLines: [{ axis: "y", value: "L/250", label: "limit L/250" }],
          markers: [{ at: "L", label: "δ" }],
          xLog: false,
          yLog: false,
          view: null,
        }),
      },
    ],
  },
  {
    name: "RC filter (log axes)",
    boxes: [
      {
        kind: "text",
        x: 40,
        y: 30,
        w: 840,
        text: `## Low-pass filter: a Bode plot
The gain is flat up to the corner frequency, then falls 10× per decade of frequency: a straight line on log–log axes. Change **C** and the corner moves.`,
      },
      {
        kind: "math",
        x: 40,
        y: 150,
        w: 400,
        text: `R = 1 kΩ
C = 100 nF
f_c = 1/(2π·R·C) == Hz`,
      },
      {
        kind: "math",
        x: 480,
        y: 150,
        w: 400,
        text: `# Gain at frequency f
H(f) = 1/sqrt(1 + (f/f_c)²)
H(f_c) ==`,
      },
      {
        kind: "plot",
        x: 40,
        y: 300,
        w: 840,
        text: JSON.stringify({
          traces: ["H(f)"],
          var: "f",
          from: "10 Hz",
          to: "100 kHz",
          xUnit: "",
          yUnit: "",
          y2Unit: "",
          refLines: [
            { axis: "y", value: "1/sqrt(2)", label: "−3 dB" },
            { axis: "x", value: "f_c", label: "f_c" },
          ],
          markers: [],
          xLog: true,
          yLog: true,
          view: null,
        }),
      },
    ],
  },
  {
    name: "Solve & integrate",
    boxes: [
      {
        kind: "text",
        x: 40,
        y: 30,
        w: 980,
        text: `## Equations, roots and integrals — with units
**root** finds where an equation holds; a **solve** block solves several at once (indent its equations, guess with ≈). Without a guess, an unknown gets its unit from the equations.`,
      },
      {
        kind: "math",
        x: 40,
        y: 150,
        w: 520,
        text: `# Braking: distance and time
v₀ = 25 m/s
d = 40 m
solve a ≈ 5 m/s², t ≈ 2 s:
  v₀ = a·t
  d = v₀·t − a·t²/2
a == m/s²`,
      },
      {
        kind: "math",
        x: 600,
        y: 150,
        w: 420,
        text: `# Cantilever: where is w = L/250?
L = 2.5 m
P = 10 kN
EI = 1666 kN·m²
w(x) = P·x²·(3L − x)/(6·EI)
x_lim = root(w(x) = L/250, x, 0, L) == m`,
      },
      {
        kind: "math",
        x: 40,
        y: 480,
        w: 980,
        text: `# Distributed load: resultant and its moment about the support
q(x) = 4 kN/m · (1 − x/L)
R = ∫_0^L q(x) dx == kN
M = integral(q(x)·x, x, 0, L) == kN·m
# Slope at the free end, and a sum
x = L
d/dx(w(x)) ==
Σ_{k=1}^{10} k² ==`,
      },
    ],
  },
  {
    name: "Units & temperatures",
    boxes: [
      {
        kind: "math",
        x: 40,
        y: 30,
        w: 480,
        text: `# Conversions
12 psi == kPa
60 mph == km/h
1[lbf] == N
2[hp_mech] == kW

# Temperatures: points vs. differences
20[°C] == K
68[°F] == °C
30[°C] − 20[°C] ==`,
      },
      {
        kind: "math",
        x: 580,
        y: 30,
        w: 420,
        text: `# The engine refuses nonsense
5[m] + 3[s] ==
1[gal] == L
1[galUS] == L`,
      },
    ],
  },
  {
    name: "Physics constants",
    boxes: [
      {
        kind: "text",
        x: 40,
        y: 30,
        w: 600,
        text: `## Rest energy of an electron
Constants come from **Constants ▾** as visible definitions you can edit.`,
      },
      {
        kind: "math",
        x: 40,
        y: 140,
        w: 600,
        text: `c = 299792458 m/s
m_e = 9.1093837139e-31 kg
E₀ = m_e · c² == MeV
E₀ == J`,
      },
      {
        kind: "math",
        x: 40,
        y: 330,
        w: 600,
        text: `# Weight on Earth
g_n = 9.80665 m/s²
W = 75[kg] · g_n == N`,
      },
    ],
  },
  {
    name: "Functions & math",
    boxes: [
      {
        kind: "math",
        x: 40,
        y: 30,
        w: 420,
        text: `# Your own functions
f(x) = x² + 1
f(3) ==
g(x) = x²
g(3[m]) ==`,
      },
      {
        kind: "math",
        x: 520,
        y: 30,
        w: 420,
        text: `# Built-ins
sin(30°) ==
sqrt(16[m²]) ==
ln(10) ==
2^10 ==
5! ==
1/3 ==`,
      },
    ],
  },
  {
    name: "Triangle proof",
    boxes: [
      {
        kind: "text",
        x: 40,
        y: 30,
        w: 560,
        text: `## An isosceles triangle
**AC = BC** and **M** is the midpoint of **AB**. Drag **A**, **B** or **C**: M stays the midpoint, and the measures below follow. Then finish the proof: pick a step's cell and click a part of the figure to write its name there.`,
      },
      { kind: "geometry", x: 40, y: 140, w: 560, text: JSON.stringify(triangle()) },
      {
        kind: "math",
        x: 40,
        y: 560,
        w: 560,
        text: `# From the figure
h = CM
γ = m∠ACB == °
area = 1/2 · AB · CM`,
      },
      { kind: "proof", x: 40, y: 720, w: 620, text: JSON.stringify(triangleProof()) },
    ],
  },
];

/** The figure of the "Triangle proof" example. */
function triangle(): Figure {
  const pt = (id: string, label: string, x: number, y: number) => ({ id, type: "point" as const, label, def: { free: [x, y] as [number, number] } });
  const seg = (id: string, p: string, q: string) => ({ id, type: "segment" as const, def: { through: [p, q] as [string, string] } });
  return {
    view: { center: [0, 1.4], scale: 1000 },
    units: { length: ["cm"] },
    height: 300,
    objects: [
      pt("a", "A", -3, 0),
      pt("b", "B", 3, 0),
      pt("c", "C", 0, 4),
      { id: "m", type: "point", label: "M", def: { midpoint: ["a", "b"] } },
      seg("am", "a", "m"),
      seg("mb", "m", "b"),
      seg("bc", "b", "c"),
      seg("ca", "c", "a"),
      seg("cm", "c", "m"),
      { id: "ab", type: "segment", def: { through: ["a", "b"] }, hidden: true },
      { id: "acb", type: "angle", def: { vertex: "c", arms: ["a", "b"] } },
    ],
    markup: [
      { id: "k1", type: "ticks", targets: ["bc", "ca"], count: 1 },
      { id: "k2", type: "ticks", targets: ["am", "mb"], count: 2 },
    ],
    measures: [
      { id: "q1", of: "cm", name: "CM" },
      { id: "q2", of: "acb", name: "m∠ACB" },
      { id: "q3", of: "ab", name: "AB" },
    ],
    constraints: [],
  };
}

/** The proof of the "Triangle proof" example: two steps done, the rest for the student. */
function triangleProof(): Proof {
  return {
    diagram: null,
    given: [
      { id: "gv1", text: "M is the midpoint of AB" },
      { id: "gv2", text: "AC ≅ BC" },
    ],
    prove: "△AMC ≅ △BMC",
    steps: [
      { id: "st1", statement: "M is the midpoint of AB", reason: { given: "gv1" } },
      { id: "st2", statement: "AM ≅ MB", reason: { theorem: "def-midpoint" } },
    ],
    layout: "two-column",
    validation: "on-demand",
  };
}
