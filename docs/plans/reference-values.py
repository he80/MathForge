# Reproduce: python docs/plans/reference-values.py (values used in tests/conformance/cases/reference-worksheets.toml)
# Independent reference values for the engineering worksheet suite: plain SI arithmetic
# (no MathForge code), from the textbook formulas named in each case.
import math
import sys
sys.stdout.reconfigure(encoding="utf-8")  # the case ids use Greek letters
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
# stage 21 (tests/conformance/cases/reference-worksheets.toml, the ids below)
lb, ft, inch = 0.45359237, 0.3048, 0.0254
lbf = lb*g
galUS = 231*inch**3
BTU = 1055.05585262
kgf = g
deg = pi/180
from math import sqrt, exp, log, sin, cos, tan, acos, atan
r["HT-07 q"] = 385*pi*0.02**2/4*80/0.5  # W
r["HT-08 R_tot"] = (0.2/0.72+0.05/0.04+0.015/0.22)/10  # K/W
r["HT-08 q"] = 25/((0.2/0.72+0.05/0.04+0.015/0.22)/10)  # W
r["HT-09 r_cr"] = 0.05/10*1e3  # mm
r["HT-10 T"] = 20 + 280*exp(-50*60/(7800*470*0.01/6))  # °C
r["HT-11 E_b"] = 5.670374419e-8*1000**4/1e3  # kW/m²
r["HT-12 λ_max"] = 2.897771955e-3/5800*1e9  # nm
r["HT-13 q"] = 0.5*4186*15/1e3  # kW
r["HT-13 A"] = 0.5*4186*15/(800*20)  # m²
r["HT-14 q"] = 15*pi*0.05*2*60  # W
r["HT-15 q"] = sqrt(25*pi*0.005*205*pi*0.005**2/4)*50  # W
r["HT-16 U"] = 1/(1/1000+0.003/50+1/100)  # W/(m²·K)
r["EL-08 I"] = 12/650*1e3  # mA
r["EL-09 X_L"] = 2*pi*60*0.05  # Ω
r["EL-10 τ"] = 0.5/100*1e3  # ms
r["EL-10 i"] = 24/100*(1-exp(-0.01/0.005))*1e3  # mA
r["EL-11 Z"] = sqrt(50**2+40**2)  # Ω
r["EL-11 φ"] = atan(40/50)/deg  # deg
r["EL-12 C"] = 10e3*(tan(acos(0.7))-tan(acos(0.95)))/(2*pi*50*400**2)*1e6  # μF
r["EL-13 E"] = 0.2*9/2  # J
r["EL-14 C"] = 1/(1/10+1/22)  # μF
r["EL-15 R"] = 1.68e-8*100/(pi*0.0015**2/4)  # Ω
r["EL-16 E"] = 50*3600*12/3.6e6  # kWh
r["EL-16 t_run"] = 50*12/60  # h
r["EL-17 V_2"] = 23  # V
r["EL-17 I_1"] = 1  # A
r["EL-17 V_rms"] = 325/sqrt(2)  # V
r["UC-08 1"] = 250*lbf*inch  # N·m
r["UC-08 2"] = 1/(lbf*ft)  # ft·lbf
r["UC-09 1"] = 100*galUS/60*1e3  # L/s
r["UC-09 2"] = 100*galUS*60  # m³/h
r["UC-10 1"] = BTU/1e3  # kJ
r["UC-10 2"] = 12000*BTU/3600/1e3  # kW
r["UC-11 1"] = kgf/1e-4/1e3  # kPa
r["UC-11 2"] = 1e6/(1000*lbf/inch**2)  # ksi
r["UC-12 1"] = 1.852  # km/h
r["UC-12 2"] = 30.48  # m/s
r["UC-13 1"] = ft**3*1e3  # L
r["UC-13 2"] = 25.4**2  # mm²
r["UC-14 1"] = 1000/(lb/ft**3)  # lb/ft³
r["UC-14 2"] = lb/inch**3/1000  # g/cm³
r["UC-15 1"] = 3000*2*pi/60  # rad/s
r["UC-15 2"] = 360  # deg
r["FL-10 F"] = 1000*g*1.5*6/1e3  # kN
r["FL-10 y_cp"] = 1.5 + (2*27/12)/(1.5*6)  # m
r["FL-11 Δp"] = 12600*g*0.2/1e3  # kPa
r["FL-12 Q"] = pi*0.05**2/4*sqrt(2*20e3/(1000*(1-(0.5**2)**2)))*1e3  # L/s
r["FL-13 F_D"] = 1.2*900*0.3*2.2/2  # N
r["FL-13 P"] = 1.2*900*0.3*2.2/2*30/1e3  # kW
r["FL-14 Δp"] = 128*0.1*10*0.5e-3/(pi*0.025**4)/1e3  # kPa
r["FL-15 Δp"] = 1000*1200*2/1e6  # MPa
r["FL-16 Q_2"] = 20*1750/1450  # L/s
r["FL-16 H_2"] = 30*(1750/1450)**2  # m
r["FL-16 P_2"] = 8*(1750/1450)**3  # kW
r["FL-17 v"] = 1650*g*1e-8/(18*1e-3)*1e3  # mm/s
r["ST-09 R_A"] = 20*3/5  # kN
r["ST-09 M_max"] = 20*2*3/5  # kN·m
r["ST-10 M"] = 500*0.4*0.5  # N·m
r["ST-11 R"] = sqrt(300**2+400**2+2*300*400*0.5)  # N
r["ST-12 y_c"] = (1000*5+900*55)/1900  # mm
r["ST-13 μ_min"] = 1/(2*tan(60*deg))
r["ST-14 T_h"] = 2*1600/16  # kN
r["ST-15 V"] = 11  # kN
r["ST-15 M"] = 15+9  # kN·m
r["MM-11 I"] = (100*150**3-90*140**3)/12/1e4  # cm⁴
r["MM-12 σ"] = 20e3/5e-3/1e6 + 2e3*0.05/(0.05*0.1**3/12)/1e6  # MPa
r["MM-13 τ_max"] = 3*30e3/(2*0.06*0.2)/1e6  # MPa
r["MM-14 σ_vm"] = sqrt(120**2+3*50**2)  # MPa
r["MM-14 n"] = 250/sqrt(120**2+3*50**2)
r["MM-15 G"] = 200/2.6  # GPa
r["MM-16 σ"] = 2*1/(2*0.01)  # MPa
r["MM-17 δ"] = 10e3*64/(48*200e9*2e-5)*1e3  # mm
r["TH-11 η"] = 1-10**(-0.4/1.4)
r["TH-12 p_2"] = 100*5**1.3  # kPa
r["TH-12 W"] = (100e3*5**1.3*0.02-100e3*0.1)/(1-1.3)/1e3  # kJ
r["TH-13 Q"] = 2*334 + 2*4186*20/1e3  # kJ
r["TH-14 ΔS"] = 4186*log(353.15/293.15)  # J/K
r["TH-15 Q"] = 0.5*1005*100/1e3  # kJ
r["TH-15 W"] = 0.5*287*100/1e3  # kJ
r["DY-13 a"] = g*0.5/1.5  # m/s²
r["DY-14 u_1"] = 1  # m/s
r["DY-14 u_2"] = 4  # m/s
r["DY-15 v"] = sqrt(6.67430e-11*5.972e24/6771e3)/1e3  # km/s
r["DY-16 n_2"] = 500  # rpm
r["DY-16 T_2"] = 50*0.95*3  # N·m
r["DY-17 v_max"] = 2*pi*50*0.005  # m/s
r["DY-17 a_max"] = (2*pi*50)**2*0.005  # m/s²
for k, v in r.items():
    print(f"{k} = {v:.10g}")
