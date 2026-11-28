// Insertable symbols, units, functions and constants for the palette.
// `insert` may contain "‸" to mark where the caret goes; `line: true` inserts a whole line.

export interface Item {
  label: string;
  insert: string;
  title?: string;
  line?: boolean;
}

export interface Group {
  label?: string;
  items: Item[];
}

export interface Tab {
  name: string;
  hint: string;
  groups: Group[];
}

const units = (label: string, list: string[]): Group => ({
  label,
  items: list.map((u) => ({
    label: u.replace("_IT", "").replace("_mech", "").replace("US", " (US)").replace("UK", " (UK)"),
    insert: `[${u}]`,
    title: `Insert the unit [${u}]`,
  })),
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

export const TABS: Tab[] = [
  {
    name: "Units",
    hint: "Click to insert a unit in brackets, e.g. 3[N] / 1[mm²]",
    groups: [
      units("Length", ["mm", "cm", "m", "km", "μm", "in", "ft", "yd", "mi"]),
      units("Area / volume", ["mm²", "cm²", "m²", "ft²", "mm³", "L", "m³", "galUS", "galUK"]),
      units("Mass", ["g", "kg", "t", "lb"]),
      units("Force", ["N", "kN", "MN", "lbf", "kip", "kgf"]),
      units("Pressure / stress", ["Pa", "kPa", "MPa", "GPa", "N/mm²", "bar", "psi", "ksi", "atm"]),
      units("Moment / energy", ["N·m", "kN·m", "N·mm", "J", "kJ", "kWh", "ft·lbf", "BTU_IT"]),
      units("Power", ["W", "kW", "MW", "hp_mech"]),
      units("Time / frequency", ["ms", "s", "min", "h", "d", "Hz", "rpm"]),
      units("Speed / accel.", ["m/s", "km/h", "mph", "ft/s", "m/s²"]),
      units("Temperature", ["°C", "°F", "K", "Δ°C", "Δ°F"]),
      units("Angle", ["deg", "rad"]),
      units("Electric", ["V", "mV", "kV", "A", "mA", "Ω", "kΩ", "C", "F", "H"]),
      units("Density / other", ["kg/m³", "g/cm³", "Pa·s", "mol", "cd"]),
    ],
  },
  {
    name: "Greek",
    hint: "Greek letters and physics symbols work as names: σ = F / A, ε₀, ħ",
    groups: [
      { label: "Lower case", items: chars("αβγδεζηθικλμνξπρστυφχψω") },
      { label: "Upper case", items: chars("ΓΔΘΛΞΠΣΦΨΩ") },
      { label: "Variants", items: chars("ϑφϕϵħ") },
    ],
  },
  {
    name: "Operators",
    hint: "== shows the result; == kPa shows it in kPa; == 50 MPa checks it",
    groups: [
      {
        label: "Result",
        items: [
          { label: "==", insert: " == ", title: "Show the result here" },
          { label: "== unit", insert: " == [‸]", title: "Show the result in a unit" },
          { label: "=", insert: " = ", title: "Define a name: x = 5 m" },
        ],
      },
      { label: "Arithmetic", items: chars("+−·×÷/^√!%°′") },
      { label: "Grouping", items: [...chars("()"), { label: "[ ]", insert: "[‸]", title: "Unit brackets" }] },
      { label: "Compare", items: chars("<>≤≥≠") },
      { label: "Constants", items: [{ label: "π", insert: "π", title: "pi" }, { label: "e", insert: "e", title: "Euler's number" }] },
    ],
  },
  {
    name: "Powers & indices",
    hint: "x² is x squared; x₁ is a name with a subscript",
    groups: [
      { label: "Superscript (power)", items: chars("⁰¹²³⁴⁵⁶⁷⁸⁹⁻", "Power") },
      { label: "Subscript (in names)", items: chars("₀₁₂₃₄₅₆₇₈₉", "Subscript") },
      {
        label: "Typed form",
        items: [
          { label: "x^n", insert: "^", title: "Power, e.g. L^3" },
          { label: "x_name", insert: "_", title: "Named subscript, e.g. F_net" },
        ],
      },
    ],
  },
  {
    name: "Functions",
    hint: "Click to insert; the cursor goes inside the parentheses",
    groups: [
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
    ],
  },
  {
    name: "Constants",
    hint: "Inserts a definition line you can see and edit (CODATA 2022 / exact SI values)",
    groups: [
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
];
