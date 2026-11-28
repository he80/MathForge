export interface Example {
  name: string;
  text: string;
}

export const EXAMPLES: Example[] = [
  {
    name: "Stress in a bar",
    text: `# Stress in a bar under tension
F = 12.5[kN]
A = 250[mm²]
σ = F / A

# == shows a result; pick its unit with ▾ or type it
σ == psi
3[N] / 1[mm²] == kPa
# == with a value checks the answer
F / A == 50 MPa`,
  },
  {
    name: "Cantilever deflection",
    text: `# Cantilever beam with a load at the free end
L = 2.5[m]
P = 10[kN]
E = 200[GPa]
I = 8.33e6[mm^4]

δ = P·L³ / (3·E·I) == mm

# Change L above and watch δ update`,
  },
  {
    name: "Units & temperatures",
    text: `# Conversions (units can also follow numbers without brackets)
12 psi == kPa
60 mph == km/h
1[lbf] == N
2[hp_mech] == kW

# Temperatures: points vs. differences
20[°C] == K
68[°F] == °C
30[°C] − 20[°C] ==

# The engine refuses nonsense
5[m] + 3[s] ==
1[gal] == L`,
  },
  {
    name: "Physics constants",
    text: `# Constants come from the Constants tab as visible definitions
c = 299792458 m/s
m_e = 9.1093837139e-31 kg

# Rest energy of an electron
E₀ = m_e · c² == MeV
E₀ == J

# Weight on Earth
g_n = 9.80665 m/s²
W = 75[kg] · g_n == N`,
  },
  {
    name: "Functions & math",
    text: `# Your own functions
f(x) = x² + 1
f(3) ==
g(x) = x²
g(3[m]) ==

# Built-ins
sin(30°) ==
sqrt(16[m²]) ==
ln(10) ==
2^10 ==
5! ==
1/3 ==`,
  },
];
