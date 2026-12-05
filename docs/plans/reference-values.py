# Reproduce: python docs/plans/reference-values.py (values used in tests/conformance/cases/reference-worksheets.toml)
# Independent reference values for the engineering worksheet suite: plain SI arithmetic
# (no MathForge code), from the textbook formulas named in each case.
import math
g = 9.80665
pi = math.pi
r = {}
# statics / structures
r['ss_point_M'] = 12e3*6/4 / 1e3                      # kN·m
w, L, E, I = 5e3, 8.0, 200e9, 8000e-8                  # I = 8000 cm^4
r['ss_udl_M'] = w*L**2/8 / 1e3                         # kN·m
r['ss_udl_d'] = 5*w*L**4/(384*E*I) * 1e3               # mm
r['cant_d'] = 10e3*2.5**3/(3*200e9*(8.33e6*1e-12)) * 1e3   # mm
r['truss_F'] = 20e3/(2*math.sin(math.radians(30))) / 1e3   # kN
m, mu, th = 50, 0.3, math.radians(20)
r['incline_F'] = m*g*(math.sin(th)+mu*math.cos(th))    # N
# mechanics of materials
F, d = 150e3, 0.030
A = pi*d**2/4
r['axial_s'] = F/A / 1e6                               # MPa
r['axial_d'] = F*2.0/(A*200e9) * 1e3                   # mm
T, d = 2e3, 0.050
J = pi*d**4/32
r['tors_t'] = T*(d/2)/J / 1e6                          # MPa
r['tors_phi'] = math.degrees(T*1.2/(80e9*J))           # deg
b, h, M = 0.1, 0.2, 30e3
r['bend_s'] = M*(h/2)/(b*h**3/12) / 1e6                # MPa
r['euler_P'] = pi**2*200e9*(2.0e6*1e-12)/(1*3.0)**2 / 1e3  # kN
r['hoop_s'] = 2e6*0.5/0.010 / 1e6                      # MPa
r['therm_s'] = 200e9*12e-6*50 / 1e6                    # MPa
r['spring_k'] = 79e9*0.005**4/(8*0.040**3*10) / 1e3    # N/mm
# thermodynamics
r['gas_m'] = 200e3*0.5/(287*300)                       # kg
r['isen_T2'] = 300*10**((1.4-1)/1.4)                   # K
r['carnot'] = 1 - 300/800
Q = 2*4186*(80-20)
r['water_Q'] = Q/1e3                                   # kJ
r['water_P'] = Q/(10*60)/1e3                           # kW
# fluids
r['hydro_p'] = 1000*g*10/1e3                           # kPa
r['cont_v2'] = 2*(0.100/0.050)**2                      # m/s
r['reynolds'] = 998*1.5*0.050/1.0e-3
r['bern_p2'] = (150e3 + 1000/2*(2**2-8**2))/1e3        # kPa
r['darcy_h'] = 0.02*(100/0.1)*2**2/(2*g)               # m
r['pump_P'] = 1000*g*0.05*30/0.75/1e3                  # kW
r['flow_Q'] = 2*pi*0.05**2/4*1e3                       # L/s (d = 50 mm, v = 2 m/s)
# heat transfer
r['cond_q'] = 0.8*10*20/0.2                            # W
r['conv_q'] = 25*2*30                                  # W
r['rad_q'] = 0.9*5.670374419e-8*1*(500**4-300**4)      # W
R = 0.2/0.8 + 0.05/0.04 + 1/10                         # m²K/W
r['wall_q'] = 30/R                                     # W/m²
r['lmtd'] = (60-20)/math.log(60/20)                    # K
# circuits
r['ohm_I'] = 12/4.7e3*1e3                              # mA
r['ohm_P'] = 12**2/4.7e3*1e3                           # mW
tau = 10e3*47e-6
r['rc_tau'] = tau                                      # s
r['rc_V'] = 5*(1-math.exp(-0.2/tau))                   # V
r['lc_f0'] = 1/(2*pi*math.sqrt(10e-3*100e-9))          # Hz
r['three_phase'] = math.sqrt(3)*400*32*0.85/1e3        # kW
r['xc'] = 1/(2*pi*50*100e-6)                           # ohm
# dynamics
wn = math.sqrt(2000/5)
r['fn'] = wn/(2*pi)                                    # Hz
r['zeta'] = 40/(2*math.sqrt(2000*5))
r['proj_R'] = 20**2*math.sin(math.radians(70))/g       # m
r['ke'] = 0.5*1200*(100/3.6)**2/1e3                    # kJ
# solver
r['spring_W'] = 0.5*2000*0.1**2                        # J
r['RA'] = 10*(6-2)/6                                   # kN
r['RB'] = 10*2/6                                       # kN
# Colebrook, by fixed-point iteration
Re, rel = 1e5, 0.001
f = 0.02
for _ in range(200):
    f = (-2*math.log10(rel/3.7 + 2.51/(Re*math.sqrt(f))))**-2
r['colebrook'] = f
# conversions
r['psi_kPa'] = 12*6894.757293168361/1e3
r['mph_kmh'] = 60*1609.344/1e3
r['hp_W'] = 745.69987158227022
lb, ft, inch = 0.45359237, 0.3048, 0.0254
lbf = lb*g
psi = lbf/inch**2
# stage 18: conversions (NIST SP 811 exact definitions)
r['F_C'] = (100-32)*5/9
r['C_F'] = 20*9/5+32
r['K_C'] = 300-273.15
r['ftlbf_J'] = lbf*ft
r['kWh_MJ'] = 3.6e6/1e6
r['gal_L'] = 231*inch**3*1e3
r['lbf_N'] = lbf
r['kip_kN'] = 1000*lbf/1e3
r['in4_mm4'] = (25.4)**4
r['ksi_MPa'] = 1000*psi/1e6
r['pcf_kgm3'] = 62.4*lb/ft**3
r['atm_kPa'] = 101.325
r['bar_psi'] = 1e5/psi
r['mmHg_Pa'] = 133.322387415
# dynamics
r['fall_t'] = math.sqrt(2*20/g)
r['fall_v'] = math.sqrt(2*g*20)
r['centr_F'] = 1500*20**2/50/1e3
r['pend_T'] = 2*pi*math.sqrt(1/g)
I = 0.5*100*0.5**2
w = 3000*2*pi/60
r['fly_I'] = I
r['fly_E'] = 0.5*I*w**2/1e3
r['brake_s'] = (100/3.6)**2/(2*7)
r['lift_P'] = 500*g*12/20/1e3
r['impulse_F'] = 0.15*(30-(-20))/5e-3
r['motor_T'] = 15e3/(1450*2*pi/60)
# thermodynamics
r['air_rho'] = 101325/(287*293.15)
r['iso_W'] = 100e3*0.1*math.log(0.1/0.02)/1e3
r['otto'] = 1 - 9**(1-1.4)
r['expan'] = 12e-6*30*40*1e3
r['cop'] = 313.15/(313.15-273.15)
r['air_heat'] = 0.5*1.005*30
# mechanics of materials
r['bolt_tau'] = 40e3/(2*pi*0.020**2/4)/1e6
D, d = 0.060, 0.040
J = pi*(D**4-d**4)/32
r['hollow_J'] = J*1e12/1e4      # cm^4
r['hollow_tau'] = 3e3*(D/2)/J/1e6
r['lat_strain'] = -0.3*100e6/200e9
# statics
r['cant_udl'] = 2e3*3**4/(8*70e9*4e6*1e-12)*1e3
r['capstan'] = 500*math.exp(0.3*pi)
# fluids
r['buoy'] = 1025*g*0.2
r['orifice'] = 0.62*pi*0.025**2/4*math.sqrt(2*g*3)*1e3
# heat transfer
r['pipe_q'] = 2*pi*50*1*10/math.log(0.06/0.05)/1e3   # kW
# circuits
r['divider'] = 12*4.7e3/(10e3+4.7e3)
r['parallel'] = 1/(1/220+1/330)
r['cap_E'] = 0.5*470e-6*25**2
for k, v in r.items():
    print(f"{k} = {v:.10g}")
