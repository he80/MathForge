export interface Example {
  name: string;
  text: string;
}

export const EXAMPLES: Example[] = [
  {
    name: "Stress in a bar",
    text: `# Stress in a bar under tension
F = 12.5 kN
A = 250 mm²
σ = F / A

# Show it in other units
σ to psi
σ = [N/mm²]`,
  },
  {
    name: "Cantilever deflection",
    text: `# Cantilever beam with a load at the free end
L = 2.5 m
P = 10 kN
E = 200 GPa
I = 8.33e6 mm^4

δ = P·L^3 / (3·E·I)
δ = [mm]

# Change L above and watch δ update`,
  },
  {
    name: "Units & temperatures",
    text: `# Conversions
12 psi to kPa
60 mph to km/h
1 lbf to N
2 hp_mech to kW

# Temperatures: points vs. differences
20 °C to K
68 °F to °C
30 °C − 20 °C

# The engine refuses nonsense
5 m + 3 s
1 gal to L`,
  },
  {
    name: "Functions & math",
    text: `# Your own functions
f(x) = x² + 1
f(3)
g(x) = x²
g(3 m)

# Built-ins
sin(30°)
sqrt(16 m²)
ln(10)
2^10
5!
1/3`,
  },
];
