// Insertable units, symbols, functions and constants, organized as compact menus.
// `insert` may contain "‸" to mark where the caret goes; `line: true` inserts a whole line.
// Templates contain empty boxes "□": the first box takes the selected text (if any), then the
// next empty box is selected so typing fills it; Tab moves on to the next box.
import type { PrettyNode } from "./engine";

export interface Item {
  label: string;
  insert: string;
  title?: string;
  line?: boolean;
  template?: boolean;
  /** Drawn on the button instead of the label (as textbook math). */
  preview?: PrettyNode;
}

export interface Section {
  label?: string;
  items: Item[];
}

export interface Menu {
  label: string;
  hint: string;
  sections: Section[];
}

export interface Shelf {
  label: string;
  menus: Menu[];
}

const unitLabel = (u: string) =>
  u.replace("_IT", "").replace("_mech", "").replace("galUS", "gal (US)").replace("galUK", "gal (UK)");

const units = (list: string[]): Item[] =>
  list.map((u) => ({ label: unitLabel(u), insert: `[${u}]`, title: `Insert [${u}]` }));

const unitMenu = (label: string, ...sections: [string | undefined, string[]][]): Menu => ({
  label,
  hint: "Inserts the unit in brackets, e.g. 3[N]",
  sections: sections.map(([l, list]) => ({ label: l, items: units(list) })),
});

const chars = (list: string, title = "Insert"): Item[] =>
  Array.from(list).map((c) => ({ label: c, insert: c, title: `${title} ${c}` }));

const fn = (name: string, title: string): Item => ({ label: name, insert: `${name}(‸)`, title });

const constant = (label: string, line: string, title: string): Item => ({
  label,
  insert: line,
  title: `${title}\n${line}`,
  line: true,
});

export const HOLE = "□";
const H: PrettyNode = { k: "hole", s: HOLE };
const num = (s: string): PrettyNode => ({ k: "num", s });

const template = (label: string, insert: string, preview: PrettyNode, title: string): Item => ({
  label,
  insert,
  preview,
  title: `${title}\n${insert}`,
  template: true,
});

const id = (s: string): PrettyNode => ({ k: "id", s });

// An engineering symbol: inserts the name (`σ_y`), drawn as textbook math (σ with subscript y).
const sym = (name: string, meaning: string): Item => {
  const [base = name, sub] = name.split("_");
  return {
    label: name,
    insert: name,
    title: sub ? `${meaning}\n${name} (or type ${base}.${sub})` : `${meaning}\n${name}`,
    preview: sub ? { sub: [id(base), id(sub)] } : id(name),
  };
};

const TEMPLATES: Menu = {
  label: "Templates",
  hint: "Fill the boxes □ — Tab goes to the next box. Select text first to put it in the first box.",
  sections: [
    {
      items: [
        template("fraction", "(□)/(□)", { frac: [H, H] }, "Fraction"),
        template("power", "(□)^(□)", { sup: [H, H] }, "Power"),
        template("square", "(□)²", { sup: [H, num("2")] }, "Square"),
        template("root", "√(□)", { sqrt: H }, "Square root"),
        template("parentheses", "(□)", { paren: H }, "Parentheses"),
        template("absolute value", "abs(□)", { abs: H }, "Absolute value"),
        template(
          "times ten to the",
          "(□)·10^(□)",
          { row: [H, { k: "op", s: "×" }, { sup: [num("10"), H] }] },
          "Scientific notation",
        ),
        template("subscript", "□_□", { sub: [H, H] }, "A name with a subscript: σ_y (or type σ.y)"),
        template(
          "subscript and power",
          "□_□^(□)",
          { sup: [{ sub: [H, H] }, H] },
          "A name with a subscript, to a power: r_o² (or type r.o^2)",
        ),
      ],
    },
    {
      label: "Materials",
      items: [
        sym("σ", "Normal stress (MPa)"),
        sym("τ", "Shear stress (MPa)"),
        sym("ε", "Normal strain"),
        sym("γ", "Shear strain (rad)"),
        sym("E", "Young's modulus, elastic modulus (GPa)"),
        sym("G", "Shear modulus (GPa)"),
        sym("ν", "Poisson's ratio"),
        sym("σ_y", "Yield strength (MPa)"),
        sym("σ_u", "Ultimate tensile strength (MPa)"),
        sym("σ_allow", "Allowable stress (MPa)"),
        sym("ρ", "Density (kg/m³)"),
        sym("α", "Coefficient of thermal expansion (1/K)"),
        sym("K_IC", "Fracture toughness (MPa·√m)"),
        sym("k", "Thermal conductivity (W/(m·K))"),
        sym("c_p", "Specific heat capacity (J/(kg·K))"),
        sym("n", "Factor of safety"),
      ],
    },
    {
      label: "Mechanics",
      items: [
        sym("F", "Force (kN)"),
        sym("P", "Axial load, or power (kN, kW)"),
        sym("V", "Shear force (kN)"),
        sym("M", "Bending moment (kN·m)"),
        sym("T", "Torque (N·m)"),
        sym("w", "Distributed load (kN/m)"),
        sym("A", "Cross-section area (mm²)"),
        sym("I", "Second moment of area (mm⁴)"),
        sym("J", "Polar moment of area (mm⁴)"),
        sym("S", "Elastic section modulus (mm³)"),
        sym("δ", "Deflection, elongation (mm)"),
        sym("θ", "Angle, slope, angle of twist (rad or °)"),
        sym("k_s", "Spring stiffness (N/mm)"),
        sym("μ", "Coefficient of friction"),
        sym("ω", "Angular velocity (rad/s)"),
        sym("ω_n", "Natural frequency (rad/s)"),
        sym("ζ", "Damping ratio"),
        sym("η", "Efficiency"),
        sym("Δ", "Change in a quantity: ΔT, ΔL"),
      ],
    },
  ],
};

export const SHELVES: Shelf[] = [
  {
    label: "Units",
    menus: [
      unitMenu("Length", [undefined, ["mm", "cm", "m", "km", "μm", "in", "ft", "yd", "mi"]]),
      unitMenu(
        "Area / volume",
        ["Area", ["mm²", "cm²", "m²", "ha", "in²", "ft²"]],
        ["Volume", ["mm³", "cm³", "L", "mL", "m³", "in³", "ft³", "galUS", "galUK"]],
      ),
      unitMenu("Mass", [undefined, ["g", "kg", "t", "lb", "oz"]]),
      unitMenu("Force", [undefined, ["N", "kN", "MN", "lbf", "kip", "kgf"]]),
      unitMenu("Pressure / stress", [undefined, ["Pa", "kPa", "MPa", "GPa", "N/mm²", "bar", "psi", "ksi", "atm"]]),
      unitMenu(
        "Moment / energy",
        ["Moment", ["N·m", "kN·m", "N·mm", "ft·lbf"]],
        ["Energy", ["J", "kJ", "MJ", "Wh", "kWh", "BTU_IT", "eV"]],
      ),
      unitMenu("Power", [undefined, ["W", "kW", "MW", "hp_mech"]]),
      unitMenu(
        "Time / frequency",
        ["Time", ["ms", "s", "min", "h", "d"]],
        ["Frequency", ["Hz", "kHz", "rpm", "rad/s"]],
      ),
      unitMenu("Speed / accel.", [undefined, ["m/s", "km/h", "mph", "ft/s", "kn", "m/s²", "ft/s²"]]),
      unitMenu(
        "Temperature",
        ["Temperature", ["°C", "°F", "K"]],
        ["Difference", ["Δ°C", "Δ°F"]],
      ),
      unitMenu("Angle", [undefined, ["deg", "rad", "rev"]]),
      unitMenu(
        "Electric",
        [undefined, ["V", "mV", "kV", "A", "mA", "Ω", "kΩ", "W", "C", "F", "μF", "H", "T"]],
      ),
      unitMenu("Other", [undefined, ["kg/m³", "g/cm³", "Pa·s", "mol", "cd", "lx"]]),
    ],
  },
  {
    label: "Math",
    menus: [
      TEMPLATES,
      {
        label: "Greek",
        hint: "Greek letters work as names: σ = F / A",
        sections: [
          { label: "Lower case", items: chars("αβγδεζηθικλμνξπρστυφχψω") },
          { label: "Upper case", items: chars("ΓΔΘΛΞΠΣΦΨΩ") },
          { label: "Variants", items: chars("ϑϕϵħ") },
        ],
      },
      {
        label: "Operators",
        hint: "== shows a result; == kPa shows it in kPa; == 50 MPa checks it",
        sections: [
          {
            label: "Result",
            items: [
              { label: "==", insert: " == ", title: "Show the result here" },
              { label: "== unit", insert: " == [‸]", title: "Show the result in a unit" },
              { label: "=", insert: " = ", title: "Define a name: x = 5[m]" },
            ],
          },
          { label: "Arithmetic", items: chars("+−·×÷/^√!%°′") },
          {
            label: "Grouping",
            items: [...chars("()"), { label: "[ ]", insert: "[‸]", title: "Unit brackets" }],
          },
          { label: "Compare", items: chars("<>≤≥≠") },
          {
            label: "Your working (Student mode)",
            items: [
              { label: "= step", insert: "= ‸", line: true, title: "A step of your working under a formula: checked ✓ / ✗ against the line above" },
              { label: "⇔ step", insert: "⇔ ‸", line: true, title: "A step of solving an equation (or type <=>): checked for the same solutions as the line above" },
            ],
          },
          {
            label: "Constants",
            items: [
              { label: "π", insert: "π", title: "pi" },
              { label: "e", insert: "e", title: "Euler's number" },
            ],
          },
        ],
      },
      {
        label: "Powers & indices",
        hint: "x² is x squared; x₁ is a name with a subscript",
        sections: [
          { label: "Superscript (power)", items: chars("⁰¹²³⁴⁵⁶⁷⁸⁹⁻", "Power") },
          { label: "Subscript (in names)", items: chars("₀₁₂₃₄₅₆₇₈₉", "Subscript") },
          {
            label: "Typed form",
            items: [
              { label: "x^n", insert: "^", title: "Power, e.g. L^3" },
              { label: "x_name", insert: "_", title: "Named subscript, e.g. F_net (or type F.net, as in SMath)" },
            ],
          },
        ],
      },
      {
        label: "Functions",
        hint: "The cursor goes inside the parentheses",
        sections: [
          {
            label: "Trigonometry",
            items: [
              fn("sin", "Sine (use ° or rad: sin(30°))"),
              fn("cos", "Cosine"),
              fn("tan", "Tangent"),
              fn("asin", "Inverse sine (result in rad)"),
              fn("acos", "Inverse cosine"),
              fn("atan", "Inverse tangent"),
            ],
          },
          {
            label: "Hyperbolic",
            items: [fn("sinh", "Hyperbolic sine"), fn("cosh", "Hyperbolic cosine"), fn("tanh", "Hyperbolic tangent")],
          },
          {
            label: "Other",
            items: [
              fn("sqrt", "Square root (keeps units: sqrt(16 m²) = 4 m)"),
              fn("abs", "Absolute value"),
              fn("ln", "Natural logarithm"),
              fn("log", "Base-10 logarithm"),
              fn("exp", "e to the power"),
            ],
          },
          {
            label: "Solve & calculus",
            items: [
              {
                label: "root",
                insert: "root(‸ = 0, x, 0, 1)",
                title: "Where an equation holds: root(w(x) = L/250, x, 0, L). Without the range it searches near the value of x defined above.",
              },
              {
                label: "solve",
                insert: "solve x, y:\n  ‸ = 0\n  y = 0",
                title: "A solve block: unknowns, then one equation per indented line. Guesses: solve x ≈ 1 m, y:",
                line: true,
              },
              {
                label: "∫",
                insert: "∫_0^{1} ‸ dx",
                title: "Definite integral with units: ∫_0^L q·x dx (or integral(f(x), x, 0, L))",
              },
              { label: "Σ", insert: "Σ_{k=1}^{10} ‸", title: "Sum over k = 1 … 10 (exact)" },
              {
                label: "d/dx",
                insert: "d/dx(‸)",
                title: "Derivative at the value of x defined above, e.g. d/dx(w(x)) for the slope",
              },
            ],
          },
        ],
      },
      {
        label: "Geometry",
        hint: "For proofs and figures. In a proof you can also type ~= || _|_ <A tri A 30 deg",
        sections: [
          {
            label: "Shapes and parts",
            items: [
              { label: "△", insert: "△", title: "triangle: △ABC (type tri A or triangle A in a proof)" },
              { label: "∠", insert: "∠", title: "angle: ∠ABC (type <A or angle A in a proof)" },
              { label: "m∠", insert: "m∠", title: "measure of an angle, a name in calculations: m∠ABC == °" },
              { label: "⊙", insert: "⊙", title: "circle: ⊙O" },
              { label: "°", insert: "°", title: "degrees: 90° (type 90 deg in a proof)" },
              { label: "′", insert: "′", title: "prime: A′" },
            ],
          },
          {
            label: "Relations",
            items: [
              { label: "≅", insert: " ≅ ", title: "congruent (type ~= in a proof)" },
              { label: "∼", insert: " ∼ ", title: "similar" },
              { label: "∥", insert: " ∥ ", title: "parallel (type || in a proof)" },
              { label: "⊥", insert: " ⊥ ", title: "perpendicular (type _|_ in a proof)" },
              { label: "↔", insert: "↔", title: "line through two points" },
            ],
          },
        ],
      },
      {
        label: "Constants",
        hint: "Inserts a visible definition line (CODATA 2022 / exact SI values)",
        sections: [
          {
            label: "Mechanics",
            items: [
              constant("g_n", "g_n = 9.80665 m/s²", "Standard gravity (exact)"),
              constant("G", "G = 6.67430e-11 [m³/(kg·s²)]", "Newtonian constant of gravitation"),
              constant("p_atm", "p_atm = 101325 Pa", "Standard atmosphere (exact)"),
            ],
          },
          {
            label: "Physics",
            items: [
              constant("c", "c = 299792458 m/s", "Speed of light in vacuum (exact)"),
              constant("h_P", "h_P = 6.62607015e-34 [J·s]", "Planck constant (exact)"),
              constant("ħ", "ħ = 1.054571817e-34 [J·s]", "Reduced Planck constant"),
              constant("k_B", "k_B = 1.380649e-23 [J/K]", "Boltzmann constant (exact)"),
              constant("N_A", "N_A = 6.02214076e23 [1/mol]", "Avogadro constant (exact)"),
              constant("R", "R = 8.314462618 [J/(mol·K)]", "Molar gas constant"),
              constant("σ_SB", "σ_SB = 5.670374419e-8 [W/(m²·K⁴)]", "Stefan–Boltzmann constant"),
            ],
          },
          {
            label: "Electromagnetism",
            items: [
              constant("q_e", "q_e = 1.602176634e-19 C", "Elementary charge (exact)"),
              constant("ε₀", "ε₀ = 8.8541878188e-12 [F/m]", "Vacuum electric permittivity"),
              constant("μ₀", "μ₀ = 1.25663706127e-6 [N/A²]", "Vacuum magnetic permeability"),
              constant("m_e", "m_e = 9.1093837139e-31 kg", "Electron mass"),
              constant("m_p", "m_p = 1.67262192595e-27 kg", "Proton mass"),
            ],
          },
        ],
      },
    ],
  },
];
